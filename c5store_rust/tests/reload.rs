use std::fs;
use std::sync::mpsc::channel;
use std::time::Duration;

use c5store::providers::C5FileValueProvider;
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreOptions, create_c5store};
use tempfile::TempDir;

const DEBOUNCE_MS: u64 = 20;
const RECV_TIMEOUT: Duration = Duration::from_secs(5);

/// A config naming `routes` as a section read from every `static/*.yaml`.
fn routes_dir(files: &[(&str, &str)]) -> (TempDir, C5StoreOptions) {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "routes:\n  .provider: files\n  paths: [\"static/*.yaml\"]\n  format: yaml\n",
  )
  .unwrap();
  fs::create_dir(dir.path().join("static")).unwrap();
  for (name, body) in files {
    fs::write(dir.path().join("static").join(name), body).unwrap();
  }
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(DEBOUNCE_MS);
  (dir, options)
}

#[test]
fn a_reload_reads_a_changed_file_now() {
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(1)));

  fs::write(dir.path().join("static/a.yaml"), "x: 3\n").unwrap();
  mgr.reload("files");
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(3)));
}

#[test]
fn a_reload_removes_what_a_deleted_file_provided_and_keeps_the_rest() {
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n"), ("b.yaml", "y: 2\nnested:\n  z: 3\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);
  assert!(store.get("routes.y").is_some());

  fs::remove_file(dir.path().join("static/b.yaml")).unwrap();
  mgr.reload("files");
  assert_eq!(store.get("routes.y"), None);
  assert_eq!(store.get("routes.nested.z"), None);
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(1)));
}

#[test]
fn removal_subscribers_hear_the_removed_key_on_it_and_its_ancestors() {
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n"), ("b.yaml", "y: 2\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);
  std::thread::sleep(Duration::from_millis(DEBOUNCE_MS * 10));

  let (tx, rx) = channel();
  store.subscribe_removed(
    "routes",
    Box::new(move |notify_path, removed_key, old_value| {
      tx.send((notify_path.to_string(), removed_key.to_string(), old_value.clone())).unwrap();
    }),
  );
  let (changes_tx, changes_rx) = channel::<String>();
  store.subscribe(
    "routes",
    Box::new(move |_, changed_key, _| {
      changes_tx.send(changed_key.to_string()).unwrap();
    }),
  );

  fs::remove_file(dir.path().join("static/b.yaml")).unwrap();
  mgr.reload("files");

  let heard = rx.recv_timeout(RECV_TIMEOUT).expect("no removal arrived");
  assert_eq!(heard, ("routes".to_string(), "routes.y".to_string(), C5DataValue::UInteger(2)));
  assert!(
    changes_rx.recv_timeout(Duration::from_millis(DEBOUNCE_MS * 10)).is_err(),
    "a removal is not reported to change subscribers as a value"
  );
}

#[test]
fn a_reload_that_cannot_parse_a_file_keeps_what_the_provider_wrote() {
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n"), ("b.yaml", "y: 2\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);

  fs::write(dir.path().join("static/b.yaml"), "y: [unclosed\n").unwrap();
  mgr.reload("files");
  assert_eq!(
    store.get("routes.y"),
    Some(C5DataValue::UInteger(2)),
    "a file caught half-written does not take its keys away"
  );
}

#[test]
fn a_reloader_reads_the_provider_again_from_another_thread() {
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n"), ("b.yaml", "y: 2\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);
  let reloader = mgr.reloader();

  fs::write(dir.path().join("static/a.yaml"), "x: 3\n").unwrap();
  fs::remove_file(dir.path().join("static/b.yaml")).unwrap();
  std::thread::spawn(move || reloader.reload("files")).join().unwrap();
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(3)));
  assert_eq!(store.get("routes.y"), None);
  drop(mgr);
}

#[test]
fn a_section_that_cannot_be_parsed_does_not_stop_another_section_removing_a_deleted_files_keys() {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "routes:\n  .provider: files\n  paths: [\"static/*.yaml\"]\n  format: yaml\nhosts:\n  .provider: files\n  paths: [\"hosts/*.yaml\"]\n  format: yaml\n",
  )
  .unwrap();
  fs::create_dir(dir.path().join("static")).unwrap();
  fs::create_dir(dir.path().join("hosts")).unwrap();
  fs::write(dir.path().join("static/a.yaml"), "x: 1\n").unwrap();
  fs::write(dir.path().join("static/b.yaml"), "y: 2\n").unwrap();
  fs::write(dir.path().join("hosts/h.yaml"), "name: one\n").unwrap();
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(DEBOUNCE_MS);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);

  fs::remove_file(dir.path().join("static/b.yaml")).unwrap();
  fs::write(dir.path().join("hosts/h.yaml"), "name: [unclosed\n").unwrap();
  mgr.reload("files");
  assert_eq!(store.get("routes.y"), None);
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(1)));
  assert_eq!(store.get("hosts.name"), Some(C5DataValue::String("one".to_string())));
}

fn literal_dir(body: &str) -> (TempDir, C5StoreOptions) {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "settings:\n  .provider: files\n  path: settings.yaml\n  format: yaml\n",
  )
  .unwrap();
  fs::write(dir.path().join("settings.yaml"), body).unwrap();
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(DEBOUNCE_MS);
  (dir, options)
}

#[test]
fn a_reload_after_a_named_file_was_deleted_keeps_its_values() {
  let (dir, options) = literal_dir("level: 3\n");
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);

  fs::remove_file(dir.path().join("settings.yaml")).unwrap();
  mgr.reload("files");
  assert_eq!(store.get("settings.level"), Some(C5DataValue::UInteger(3)));
}

#[test]
fn a_reload_of_a_file_that_cannot_be_read_keeps_its_values() {
  use std::os::unix::fs::PermissionsExt;
  let (dir, options) = routes_dir(&[("a.yaml", "x: 1\n")]);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 0);

  let file = dir.path().join("static/a.yaml");
  fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
  mgr.reload("files");
  fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
  assert_eq!(store.get("routes.x"), Some(C5DataValue::UInteger(1)));
}

#[test]
fn a_refresh_timer_keeps_reading_after_a_named_file_went_missing() {
  let (dir, options) = literal_dir("level: 3\n");
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("files", C5FileValueProvider::default(dir.path().to_str().unwrap()), 1);

  fs::remove_file(dir.path().join("settings.yaml")).unwrap();
  std::thread::sleep(Duration::from_millis(1_500));
  assert_eq!(store.get("settings.level"), Some(C5DataValue::UInteger(3)));

  fs::write(dir.path().join("settings.yaml"), "level: 4\n").unwrap();
  std::thread::sleep(Duration::from_millis(2_000));
  assert_eq!(store.get("settings.level"), Some(C5DataValue::UInteger(4)));
}
