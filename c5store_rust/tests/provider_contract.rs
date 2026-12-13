use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use std::time::Duration;

use c5store::providers::{C5ValueProvider, C5ValueProviderSchema};
use c5store::value::C5DataValue;
use c5store::{C5Store, C5StoreMgr, C5StoreOptions, C5StoreRoot, HydrateContext, SetDataFn, create_c5store};
use parking_lot::Mutex;
use tempfile::TempDir;

/// What a section's next read does.
#[derive(Clone)]
enum Read {
  Writes(Vec<(&'static str, C5DataValue)>),
  /// Logs a warning and writes nothing, the way providers written before 0.7.0 handle a failed fetch.
  FailsQuietly,
}

type Script = Arc<Mutex<HashMap<String, Read>>>;

/// A provider written against the 0.6.0 contract: it writes what it reads and never removes a key.
struct ScriptedProvider {
  sections: Vec<String>,
  script: Script,
}

impl C5ValueProvider for ScriptedProvider {
  fn register(&mut self, data: &C5DataValue) {
    if let C5DataValue::Map(map) = data {
      self.sections.push(C5ValueProviderSchema::from_map(map).unwrap().value_key_path);
    }
  }

  fn unregister(&mut self, key: &str) {
    self.sections.retain(|section| section != key);
  }

  fn hydrate(&self, set_data_fn: &SetDataFn, _force: bool, context: &HydrateContext) {
    let script = self.script.lock();
    for section in &self.sections {
      match script.get(section) {
        Some(Read::Writes(values)) => {
          for (key, value) in values {
            set_data_fn(&format!("{}.{}", section, key), value.clone());
          }
        }
        Some(Read::FailsQuietly) | None => context.logger.warn(&format!("{} could not be read", section)),
      }
    }
  }
}

fn store_with(
  sections: &[&str],
  refresh_period_sec: u64,
) -> (TempDir, Script, C5StoreRoot, C5StoreMgr) {
  let dir = TempDir::new().unwrap();
  let config: String = sections
    .iter()
    .map(|section| format!("{}:\n  .provider: scripted\n", section))
    .collect();
  fs::write(dir.path().join("config.yaml"), config).unwrap();

  let script: Script = Arc::new(Mutex::new(HashMap::new()));
  for section in sections {
    script
      .lock()
      .insert(section.to_string(), Read::Writes(vec![("level", C5DataValue::UInteger(3))]));
  }

  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(20);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider(
    "scripted",
    ScriptedProvider {
      sections: Vec::new(),
      script: script.clone(),
    },
    refresh_period_sec,
  );
  (dir, script, store, mgr)
}

#[test]
fn a_provider_that_writes_every_value_again_keeps_them() {
  let (_dir, _script, store, mut mgr) = store_with(&["alpha"], 0);
  mgr.reload("scripted");
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(3)));
}

#[test]
fn a_provider_that_writes_nothing_on_a_failed_reload_keeps_its_values() {
  let (_dir, script, store, mut mgr) = store_with(&["alpha"], 0);
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(3)));

  script.lock().insert("alpha".to_string(), Read::FailsQuietly);
  mgr.reload("scripted");
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(3)));
}

#[test]
fn a_provider_that_skips_one_failed_section_keeps_that_sections_values() {
  let (_dir, script, store, mut mgr) = store_with(&["alpha", "beta"], 0);
  script
    .lock()
    .insert("alpha".to_string(), Read::Writes(vec![("level", C5DataValue::UInteger(4))]));
  script.lock().insert("beta".to_string(), Read::FailsQuietly);
  mgr.reload("scripted");
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(4)));
  assert_eq!(store.get("beta.level"), Some(C5DataValue::UInteger(3)));
}

#[test]
fn a_provider_that_writes_nothing_on_a_failed_refresh_keeps_its_values() {
  let (_dir, script, store, _mgr) = store_with(&["alpha"], 1);
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(3)));

  script.lock().insert("alpha".to_string(), Read::FailsQuietly);
  std::thread::sleep(Duration::from_millis(2_500));
  assert_eq!(store.get("alpha.level"), Some(C5DataValue::UInteger(3)));
}

/// Writes `plain.*` keys from its script and removes the ones it holds that the script no longer has.
struct OverlayProvider {
  script: Arc<Mutex<Vec<(&'static str, C5DataValue)>>>,
}

impl C5ValueProvider for OverlayProvider {
  fn register(&mut self, _data: &C5DataValue) {}

  fn unregister(&mut self, _key: &str) {}

  fn hydrate(&self, set_data_fn: &SetDataFn, _force: bool, context: &HydrateContext) {
    let script = self.script.lock();
    for (key, value) in script.iter() {
      set_data_fn(key, value.clone());
    }
    for held in context.keys("plain") {
      if !script.iter().any(|(key, _)| *key == held) {
        context.remove(&held);
      }
    }
  }
}

fn store_with_overlay(
  writes: Vec<(&'static str, C5DataValue)>,
) -> (TempDir, Arc<Mutex<Vec<(&'static str, C5DataValue)>>>, C5StoreRoot, C5StoreMgr) {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "plain:\n  level: 1\noverlay:\n  .provider: overlay\n",
  )
  .unwrap();
  let script = Arc::new(Mutex::new(writes));
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(20);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("overlay", OverlayProvider { script: script.clone() }, 0);
  (dir, script, store, mgr)
}

#[test]
fn a_key_a_provider_removes_reads_as_the_value_the_config_file_holds() {
  let (_dir, script, store, mut mgr) = store_with_overlay(vec![("plain.level", C5DataValue::UInteger(9))]);
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(9)));

  script.lock().clear();
  mgr.reload("overlay");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(1)));
  assert!(store.get_source("plain.level").unwrap().to_string().starts_with("File("));
}

#[test]
fn a_key_no_other_source_holds_is_gone_after_its_provider_removes_it() {
  let (_dir, script, store, mut mgr) = store_with_overlay(vec![("plain.extra", C5DataValue::UInteger(5))]);
  assert_eq!(store.get("plain.extra"), Some(C5DataValue::UInteger(5)));

  script.lock().clear();
  mgr.reload("overlay");
  assert_eq!(store.get("plain.extra"), None);
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(1)));
}

#[test]
fn a_change_subscriber_hears_the_value_a_removed_key_falls_back_to() {
  let (_dir, script, store, mut mgr) = store_with_overlay(vec![("plain.level", C5DataValue::UInteger(9))]);
  std::thread::sleep(Duration::from_millis(200));
  let (tx, rx) = std::sync::mpsc::channel();
  store.subscribe_detailed(
    "plain.level",
    Box::new(move |_, key, new_value, old_value| {
      tx.send((key.to_string(), new_value.clone(), old_value.cloned())).unwrap();
    }),
  );

  script.lock().clear();
  mgr.reload("overlay");
  assert_eq!(
    rx.recv_timeout(Duration::from_secs(5)).unwrap(),
    (
      "plain.level".to_string(),
      C5DataValue::UInteger(1),
      Some(C5DataValue::UInteger(9))
    )
  );
}

fn store_with_two_overlays() -> (
  TempDir,
  Arc<Mutex<Vec<(&'static str, C5DataValue)>>>,
  Arc<Mutex<Vec<(&'static str, C5DataValue)>>>,
  C5StoreRoot,
  C5StoreMgr,
) {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "plain:\n  level: 1\nfirst:\n  .provider: first\nsecond:\n  .provider: second\n",
  )
  .unwrap();
  let first = Arc::new(Mutex::new(vec![("plain.level", C5DataValue::UInteger(2))]));
  let second = Arc::new(Mutex::new(vec![("plain.level", C5DataValue::UInteger(3))]));
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(20);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  mgr.set_value_provider("first", OverlayProvider { script: first.clone() }, 0);
  mgr.set_value_provider("second", OverlayProvider { script: second.clone() }, 0);
  (dir, first, second, store, mgr)
}

#[test]
fn removals_fall_back_through_every_source_in_write_order() {
  let (_dir, first, second, store, mut mgr) = store_with_two_overlays();
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(3)));

  second.lock().clear();
  mgr.reload("second");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(2)));

  first.lock().clear();
  mgr.reload("first");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(1)));
}

#[test]
fn a_hidden_value_its_source_removes_is_not_fallen_back_to() {
  let (_dir, first, second, store, mut mgr) = store_with_two_overlays();

  first.lock().clear();
  mgr.reload("first");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(3)));

  second.lock().clear();
  mgr.reload("second");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(1)));
}

/// Blocks every read after the first until `release` is sent.
struct StuckProvider {
  reads: Mutex<u32>,
  entered: std::sync::mpsc::SyncSender<()>,
  release: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl C5ValueProvider for StuckProvider {
  fn register(&mut self, _data: &C5DataValue) {}

  fn unregister(&mut self, _key: &str) {}

  fn hydrate(&self, _set_data_fn: &SetDataFn, _force: bool, _context: &HydrateContext) {
    let mut reads = self.reads.lock();
    *reads += 1;
    if *reads > 1 {
      self.entered.send(()).unwrap();
      self.release.lock().recv().unwrap();
    }
  }
}

#[test]
fn a_provider_stuck_mid_read_does_not_hold_up_another_providers_reload() {
  let dir = TempDir::new().unwrap();
  fs::write(
    dir.path().join("config.yaml"),
    "plain:\n  level: 1\nstuck:\n  .provider: stuck\noverlay:\n  .provider: overlay\n",
  )
  .unwrap();
  let mut options = C5StoreOptions::default();
  options.change_delay_period = Some(20);
  let (store, mut mgr) = create_c5store(vec![dir.path().join("config.yaml")], Some(options)).unwrap();
  let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
  let (release_tx, release_rx) = std::sync::mpsc::channel();
  mgr.set_value_provider(
    "stuck",
    StuckProvider {
      reads: Mutex::new(0),
      entered: entered_tx,
      release: Mutex::new(release_rx),
    },
    0,
  );
  let script = Arc::new(Mutex::new(vec![("plain.level", C5DataValue::UInteger(2))]));
  mgr.set_value_provider("overlay", OverlayProvider { script: script.clone() }, 0);

  let stuck_reloader = mgr.reloader();
  let stuck = std::thread::spawn(move || stuck_reloader.reload("stuck"));
  entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();

  *script.lock() = vec![("plain.level", C5DataValue::UInteger(5))];
  let overlay_reloader = mgr.reloader();
  let (done_tx, done_rx) = std::sync::mpsc::channel();
  std::thread::spawn(move || {
    overlay_reloader.reload("overlay");
    done_tx.send(()).unwrap();
  });
  let finished = done_rx.recv_timeout(Duration::from_secs(2));
  release_tx.send(()).unwrap();
  stuck.join().unwrap();

  assert!(finished.is_ok(), "the overlay reload waited for the stuck provider");
  assert_eq!(store.get("plain.level"), Some(C5DataValue::UInteger(5)));
}
