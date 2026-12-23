#![cfg(feature = "secrets")]

use std::fs;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use c5store::secrets::{
  EciesX25519SecretDecryptor, MlKem768SecretDecryptor, MlKem1024SecretDecryptor, SEALED_CONTEXT, SecretDecryptor,
  SecretDescryptorError, SecretKeyStore, XWingSecretDecryptor,
};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreOptions, SecretOptions, create_c5store};
use ecies_pqc::{Ecies, MlKem768, MlKem1024, SecretKey, Suite, XWing};
use tempfile::TempDir;

struct Sealed {
  pem: String,
  seed: Vec<u8>,
  value: String,
}

fn seal<S: Suite>(plaintext: &[u8], context: &[u8]) -> Sealed {
  let secret = SecretKey::<S>::generate().unwrap();
  let ciphertext = Ecies::<S>::new().encrypt(secret.public_key(), plaintext, context).unwrap();
  Sealed {
    pem: secret.to_pem().to_string(),
    seed: secret.as_bytes().to_vec(),
    value: STANDARD.encode(ciphertext),
  }
}

fn cases() -> Vec<(&'static str, Box<dyn SecretDecryptor>, Sealed)> {
  vec![
    ("xwing", Box::new(XWingSecretDecryptor), seal::<XWing>(b"s3cret", SEALED_CONTEXT)),
    ("mlkem768", Box::new(MlKem768SecretDecryptor), seal::<MlKem768>(b"s3cret", SEALED_CONTEXT)),
    ("mlkem1024", Box::new(MlKem1024SecretDecryptor), seal::<MlKem1024>(b"s3cret", SEALED_CONTEXT)),
  ]
}

fn options() -> C5StoreOptions {
  let mut options = C5StoreOptions::default();
  options.secret_opts = SecretOptions {
    secret_key_store_configure_fn: Some(Box::new(|store: &mut SecretKeyStore| {
      store.set_decryptor("ecies_x25519", Box::new(EciesX25519SecretDecryptor::default()));
      store.set_decryptor("xwing", Box::new(XWingSecretDecryptor));
      store.set_decryptor("mlkem768", Box::new(MlKem768SecretDecryptor));
      store.set_decryptor("mlkem1024", Box::new(MlKem1024SecretDecryptor));
    })),
    ..Default::default()
  };
  options
}

fn config(dir: &TempDir, algo: &str, value: &str) -> PathBuf {
  let path = dir.path().join("config.yaml");
  fs::write(&path, format!("a_secret:\n  .c5encval: [\"{algo}\", \"my_key\", \"{value}\"]\n")).unwrap();
  path
}

#[test]
fn a_secret_opens_with_a_pem_key_from_the_keys_directory() {
  for (algo, _, sealed) in cases() {
    let dir = TempDir::new().unwrap();
    let keys = dir.path().join("keys");
    fs::create_dir(&keys).unwrap();
    fs::write(keys.join("my_key.pem"), &sealed.pem).unwrap();
    let mut options = options();
    options.secret_opts.secret_keys_path = Some(keys);

    let (store, _mgr) = create_c5store(vec![config(&dir, algo, &sealed.value)], Some(options)).unwrap();

    assert_eq!(store.get("a_secret"), Some(C5DataValue::Bytes(b"s3cret".to_vec())), "{algo}");
  }
}

#[test]
fn a_decryptor_takes_the_key_as_seed_bytes_or_pem_text() {
  for (algo, decryptor, sealed) in cases() {
    let value = sealed.value.into_bytes();
    assert_eq!(decryptor.decrypt(&value, &sealed.seed).unwrap(), b"s3cret", "{algo}");
    assert_eq!(decryptor.decrypt(&value, &sealed.pem.into_bytes()).unwrap(), b"s3cret", "{algo}");
  }
}

#[test]
fn a_value_sealed_under_another_context_does_not_open() {
  let sealed = seal::<XWing>(b"s3cret", b"");
  assert!(matches!(
    XWingSecretDecryptor.decrypt(&sealed.value.into_bytes(), &sealed.seed),
    Err(SecretDescryptorError::DecryptionFailed)
  ));
}

#[test]
fn a_key_of_the_wrong_length_is_a_bad_key_for_every_decryptor() {
  let decryptors: Vec<(&str, Box<dyn SecretDecryptor>)> = vec![
    ("ecies_x25519", Box::new(EciesX25519SecretDecryptor::default())),
    ("xwing", Box::new(XWingSecretDecryptor)),
    ("mlkem768", Box::new(MlKem768SecretDecryptor)),
    ("mlkem1024", Box::new(MlKem1024SecretDecryptor)),
  ];
  let value = STANDARD.encode([0u8; 2000]).into_bytes();
  for (algo, decryptor) in decryptors {
    assert!(
      matches!(decryptor.decrypt(&value, &vec![7u8; 48]), Err(SecretDescryptorError::BadKeyPubPriv)),
      "{algo}"
    );
  }
}

#[test]
fn old_and_new_secrets_load_from_one_config() {
  let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
  let dir = TempDir::new().unwrap();
  let keys = dir.path().join("keys");
  fs::create_dir(&keys).unwrap();
  fs::copy(
    manifest.join("configs/secret_test/secret_keys/test_local.pem"),
    keys.join("test_local.pem"),
  )
  .unwrap();
  let sealed = seal::<XWing>(b"s3cret", SEALED_CONTEXT);
  fs::write(keys.join("my_key.pem"), &sealed.pem).unwrap();
  let mut options = options();
  options.secret_opts.secret_keys_path = Some(keys);

  let (store, _mgr) = create_c5store(
    vec![
      manifest.join("configs/secret_test/secret_config.yaml"),
      config(&dir, "xwing", &sealed.value),
    ],
    Some(options),
  )
  .unwrap();

  assert_eq!(store.get("hello_secret"), Some(C5DataValue::Bytes(b"Hello World".to_vec())));
  assert_eq!(store.get("a_secret"), Some(C5DataValue::Bytes(b"s3cret".to_vec())));
}

#[test]
fn secrets_written_by_c5cli_open_for_every_algorithm() {
  let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/c5cli");
  let mut options = options();
  options.secret_opts.secret_keys_path = Some(fixtures.join("keys"));

  let (store, _mgr) = create_c5store(vec![fixtures.join("secrets.yaml")], Some(options)).unwrap();

  for algo in ["ecies_x25519", "xwing", "mlkem768", "mlkem1024"] {
    assert_eq!(store.get(algo), Some(C5DataValue::Bytes(b"made by c5cli".to_vec())), "{algo}");
  }
}

#[cfg(feature = "secrets_systemd")]
mod systemd {
  use super::*;
  use c5store::secrets::systemd::{KeyFormat, SystemdCredential};
  use c5store::{C5StoreMgr, C5StoreRoot, error::ConfigError};
  use serial_test::serial;

  fn load(
    credential: &str,
    format: KeyFormat,
    algo: &str,
    value: &str,
  ) -> Result<(C5StoreRoot, C5StoreMgr), ConfigError> {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("myapp.private.key"), credential).unwrap();
    let mut options = options();
    options.secret_opts.load_credentials_from_systemd = vec![SystemdCredential {
      credential_name: "myapp.private.key".to_string(),
      ref_key_name: "my_key".to_string(),
      format,
    }];

    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", dir.path()) };
    let loaded = create_c5store(vec![config(&dir, algo, value)], Some(options));
    unsafe { std::env::remove_var("CREDENTIALS_DIRECTORY") };
    loaded
  }

  #[test]
  #[serial]
  fn a_pem_key_in_a_raw_credential_opens_its_secret() {
    for (algo, _, sealed) in cases() {
      let (store, _mgr) = load(&sealed.pem, KeyFormat::Raw, algo, &sealed.value).unwrap();
      assert_eq!(store.get("a_secret"), Some(C5DataValue::Bytes(b"s3cret".to_vec())), "{algo}");
    }
  }

  #[test]
  #[serial]
  fn a_pem_credential_opens_the_secret_of_every_algorithm() {
    for (algo, _, sealed) in cases() {
      let (store, _mgr) = load(&sealed.pem, KeyFormat::Pem, algo, &sealed.value).unwrap();
      assert_eq!(store.get("a_secret"), Some(C5DataValue::Bytes(b"s3cret".to_vec())), "{algo}");
    }

    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/c5cli");
    let pem = fs::read_to_string(fixtures.join("keys/ecies_x25519.c5.pem")).unwrap();
    let secrets = fs::read_to_string(fixtures.join("secrets.yaml")).unwrap();
    let value = secrets.lines().nth(4).unwrap().trim().trim_start_matches("- ");
    let (store, _mgr) = load(&pem, KeyFormat::Pem, "ecies_x25519", value).unwrap();
    assert_eq!(store.get("a_secret"), Some(C5DataValue::Bytes(b"made by c5cli".to_vec())));
  }

  #[test]
  #[serial]
  fn a_pem_credential_that_is_no_key_fails_the_load() {
    let sealed = seal::<XWing>(b"s3cret", SEALED_CONTEXT);
    let truncated = &sealed.pem[..sealed.pem.len() / 2];
    for broken in ["not a key", truncated] {
      let error = load(broken, KeyFormat::Pem, "xwing", &sealed.value).err().expect("the load fails");
      assert!(error.to_string().contains("myapp.private.key"), "{error}");
    }
  }

  #[test]
  fn the_pem_format_is_written_pem_in_config() {
    let credential: SystemdCredential =
      serde_json::from_str(r#"{"credential_name": "a", "ref_key_name": "b", "format": "pem"}"#).unwrap();
    assert_eq!(credential.format, KeyFormat::Pem);
  }
}
