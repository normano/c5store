//! What `create_c5store` does with a secret it cannot open.
#![cfg(feature = "secrets")]

use std::fs;

use c5store::error::ConfigError;
use c5store::secrets::{Base64SecretDecryptor, SecretKeyStore};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreOptions, C5StoreRoot, create_c5store};
use tempfile::TempDir;

const CONFIG: &str = "database:\n  password:\n    .c5encval: [\"base64\", \"my_key\", \"YWJjZA==\"]\n  token:\n    .c5encval: [\"base64\", \"missing_key\", \"ZWZnaA==\"]\nplain: value\n";
const OPENABLE_CONFIG: &str = "database:\n  password:\n    .c5encval: [\"base64\", \"my_key\", \"YWJjZA==\"]\nplain: value\n";

/// Loads `config` with the key `my_key` in a key folder and the `base64` decryptor registered.
fn load(config: &str, fail_on_unopened_secret: bool) -> Result<C5StoreRoot, ConfigError> {
  let dir = TempDir::new().unwrap();
  let config_path = dir.path().join("config.yaml");
  fs::write(&config_path, config).unwrap();
  let keys = dir.path().join("keys");
  fs::create_dir(&keys).unwrap();
  fs::write(keys.join("my_key.key"), b"dummy").unwrap();

  let mut options = C5StoreOptions::default();
  options.secret_opts.secret_keys_path = Some(keys);
  options.secret_opts.fail_on_unopened_secret = fail_on_unopened_secret;
  options.secret_opts.secret_key_store_configure_fn = Some(Box::new(|store: &mut SecretKeyStore| {
    store.set_decryptor("base64", Box::from(Base64SecretDecryptor {}));
  }));
  create_c5store(vec![config_path], Some(options)).map(|(store, _mgr)| store)
}

#[test]
fn a_secret_that_cannot_be_opened_is_null_by_default() {
  let store = load(CONFIG, false).unwrap();

  assert_eq!(store.get("database.password"), Some(C5DataValue::Bytes(b"abcd".to_vec())));
  assert_eq!(store.get("database.token"), Some(C5DataValue::Null));
}

#[test]
fn a_secret_that_cannot_be_opened_fails_the_load_when_asked_to() {
  let failed = load(CONFIG, true).err().expect("the load fails");

  let message = failed.to_string();
  assert!(message.contains("database.token"), "{message}");
  assert!(!message.contains("database.password"), "{message}");
}

#[test]
fn a_load_whose_secrets_all_open_succeeds_when_asked_to_fail_on_one_that_does_not() {
  let store = load(OPENABLE_CONFIG, true).unwrap();

  assert_eq!(store.get("database.password"), Some(C5DataValue::Bytes(b"abcd".to_vec())));
  assert_eq!(store.get("plain"), Some(C5DataValue::String("value".to_string())));
}
