#![cfg(feature = "secrets")]

use std::fs;
use std::path::{Path, PathBuf};

use c5store::secrets::{SecretDecryptor, SecretDescryptorError, SecretKeyStore};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreOptions, SecretOptions, create_c5store};
use tempfile::TempDir;

const SECRET_CONFIG: &str = "a_secret:\n  .c5encval: [\"echo_key\", \"my_key\", \"YWJjZA==\"]\n";

const X25519_SECRET: &str = "488c5d63330dfef1a00e8b5dc22cbf187ec616b9113b1f6ae2df75c1d343c37e";
const ED25519_SECRET: &str = "55e0e1ef8b7771b58974f5db05b610a4eedef673a6da15b22f74e272b065739f";

const FIXTURES: [(&str, &str); 4] = [
  ("x25519.pem", X25519_SECRET),
  ("x25519.der", X25519_SECRET),
  ("ed25519.pem", ED25519_SECRET),
  ("ed25519.der", ED25519_SECRET),
];

struct EchoKeyDecryptor;

impl SecretDecryptor for EchoKeyDecryptor {
  fn decrypt(&self, _encrypted_value: &Vec<u8>, key: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {
    Ok(key.clone())
  }
}

fn fixture(name: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/keys").join(name)
}

fn hex(bytes: &[u8]) -> String {
  bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn base_options() -> C5StoreOptions {
  let mut options = C5StoreOptions::default();
  options.secret_opts = SecretOptions {
    secret_key_store_configure_fn: Some(Box::new(|store: &mut SecretKeyStore| {
      store.set_decryptor("echo_key", Box::from(EchoKeyDecryptor));
    })),
    ..Default::default()
  };
  options
}

fn loaded_key(config: PathBuf, options: C5StoreOptions) -> String {
  let (store, _mgr) = create_c5store(vec![config], Some(options)).unwrap();
  match store.get("a_secret") {
    Some(C5DataValue::Bytes(bytes)) => hex(&bytes),
    other => panic!("expected key bytes, got {other:?}"),
  }
}

#[test]
fn a_pem_file_in_the_keys_directory_loads_its_x25519_secret() {
  for (name, expected) in FIXTURES {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("config.yaml");
    fs::write(&config, SECRET_CONFIG).unwrap();

    let keys = dir.path().join("keys");
    fs::create_dir(&keys).unwrap();
    fs::copy(fixture(name), keys.join("my_key.pem")).unwrap();

    let mut options = base_options();
    options.secret_opts.secret_keys_path = Some(keys);

    assert_eq!(loaded_key(config, options), expected, "fixture {name}");
  }
}

#[cfg(feature = "secrets_systemd")]
#[test]
#[serial_test::serial]
fn a_pem_x25519_systemd_credential_loads_its_x25519_secret() {
  use c5store::secrets::systemd::{KeyFormat, SystemdCredential};
  use std::env;

  for (name, expected) in FIXTURES {
    let dir = TempDir::new().unwrap();
    let config = dir.path().join("config.yaml");
    fs::write(&config, SECRET_CONFIG).unwrap();

    let creds = dir.path().join("creds");
    fs::create_dir(&creds).unwrap();
    fs::copy(fixture(name), creds.join("myapp.private.key")).unwrap();

    let mut options = base_options();
    options.secret_opts.load_credentials_from_systemd = vec![SystemdCredential {
      credential_name: "myapp.private.key".to_string(),
      ref_key_name: "my_key".to_string(),
      format: KeyFormat::PemX25519,
    }];

    unsafe {
      env::set_var("CREDENTIALS_DIRECTORY", &creds);
    }
    let (store, _mgr) = create_c5store(vec![config], Some(options)).unwrap();
    unsafe {
      env::remove_var("CREDENTIALS_DIRECTORY");
    }

    match store.get("a_secret") {
      Some(C5DataValue::Bytes(bytes)) => assert_eq!(hex(&bytes), expected, "fixture {name}"),
      other => panic!("fixture {name}: expected key bytes, got {other:?}"),
    }
  }
}
