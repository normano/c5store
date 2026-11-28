#![cfg(feature = "secrets")]

use std::path::{Path, PathBuf};

use c5store::secrets::{EciesX25519SecretDecryptor, SecretKeyStore};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreOptions, SecretOptions, create_c5store};

fn manifest_path(relative: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

#[test]
fn a_default_ecies_decryptor_decrypts_without_naming_an_ecies_type() {
  let mut options = C5StoreOptions::default();
  options.secret_opts = SecretOptions {
    secret_keys_path: Some(manifest_path("configs/secret_test/secret_keys")),
    secret_key_store_configure_fn: Some(Box::new(|store: &mut SecretKeyStore| {
      store.set_decryptor("ecies_x25519", Box::new(EciesX25519SecretDecryptor::default()));
    })),
    ..Default::default()
  };

  let (store, _mgr) = create_c5store(
    vec![manifest_path("configs/secret_test/secret_config.yaml")],
    Some(options),
  )
  .unwrap();

  assert_eq!(
    store.get("hello_secret"),
    Some(C5DataValue::Bytes("Hello World".as_bytes().to_vec()))
  );
}
