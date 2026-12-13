#![cfg(feature = "secrets")]

use std::fs;
use std::path::Path;
use std::sync::mpsc::channel;
use std::time::Duration;

use c5store::providers::C5FileValueProvider;
use c5store::secrets::{Base64SecretDecryptor, SecretKeyStore};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreMgr, C5StoreOptions, C5StoreRoot, SecretOptions, create_c5store};
use tempfile::TempDir;

const ABCD: &str = "token:\n  .c5encval: [\"base64\", \"key1\", \"YWJjZA==\"]\n";
const EFGH: &str = "token:\n  .c5encval: [\"base64\", \"key1\", \"ZWZnaA==\"]\n";

fn vault(body: &str) -> (TempDir, C5StoreRoot, C5StoreMgr) {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "vault:\n  .provider: files\n  path: vault.yaml\n  format: yaml\n",
  )
  .unwrap();
  fs::write(dir.path().join("vault.yaml"), body).unwrap();
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(20);
  options.secret_opts = SecretOptions {
    secret_keys_path: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("configs/secret_test/secret_keys")),
    secret_key_store_configure_fn: Some(Box::new(|store: &mut SecretKeyStore| {
      store.set_decryptor("base64", Box::new(Base64SecretDecryptor {}));
    })),
    ..Default::default()
  };
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);
  (dir, store, mgr)
}

#[test]
fn a_secret_read_again_unchanged_still_decrypts() {
  let (_dir, store, mut mgr) = vault(ABCD);
  assert_eq!(store.get("vault.token"), Some(C5DataValue::Bytes(b"abcd".to_vec())));

  mgr.reload("files");
  assert_eq!(store.get("vault.token"), Some(C5DataValue::Bytes(b"abcd".to_vec())));
}

#[test]
fn a_secret_changed_and_changed_back_decrypts_each_time() {
  let (dir, store, mut mgr) = vault(ABCD);
  fs::write(dir.path().join("vault.yaml"), EFGH).unwrap();
  mgr.reload("files");
  assert_eq!(store.get("vault.token"), Some(C5DataValue::Bytes(b"efgh".to_vec())));

  fs::write(dir.path().join("vault.yaml"), ABCD).unwrap();
  mgr.reload("files");
  assert_eq!(store.get("vault.token"), Some(C5DataValue::Bytes(b"abcd".to_vec())));
}

#[test]
fn a_secret_read_again_unchanged_notifies_nothing() {
  let (_dir, store, mut mgr) = vault(ABCD);
  std::thread::sleep(Duration::from_millis(200));
  let (tx, rx) = channel();
  store.subscribe(
    "vault.token",
    Box::new(move |_, _, value| {
      tx.send(value.clone()).unwrap();
    }),
  );

  mgr.reload("files");
  assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
}

#[test]
fn a_changed_secret_notifies_its_decrypted_value() {
  let (dir, store, mut mgr) = vault(ABCD);
  std::thread::sleep(Duration::from_millis(200));
  let (tx, rx) = channel();
  store.subscribe(
    "vault.token",
    Box::new(move |_, _, value| {
      tx.send(value.clone()).unwrap();
    }),
  );

  fs::write(dir.path().join("vault.yaml"), EFGH).unwrap();
  mgr.reload("files");
  assert_eq!(
    rx.recv_timeout(Duration::from_secs(5)).unwrap(),
    C5DataValue::Bytes(b"efgh".to_vec())
  );
}
