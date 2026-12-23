use std::collections::{BTreeMap, BTreeSet, Bound, HashMap};
use std::sync::Arc;

use maplit::hashmap;
use multimap::MultiMap;
use parking_lot::{RwLock, RwLockReadGuard};
#[cfg(feature = "secrets")]
use sha2::{Digest, Sha256};

use crate::config_source::ConfigSource;
use crate::error::ConfigError;
#[cfg(feature = "secrets")]
use crate::secrets::SecretKeyStore;
#[cfg(not(feature = "secrets"))]
use crate::secrets_dummy::SecretKeyStore;
use crate::telemetry::{Logger, StatsRecorder, TagValue};
use crate::value::C5DataValue;
use crate::{ChangeListener, DetailedChangeListener, RemovalListener};
use natlex_sort::NatLexOrderedString;
use xskiplist::SkipMap;

pub struct C5StoreDataValueRef<'a> {
  pub(self) _lock: RwLockReadGuard<'a, SkipMap<NatLexOrderedString, (C5DataValue, ConfigSource)>>,
  pub(self) _natural_key_path: NatLexOrderedString,
}

impl<'a> C5StoreDataValueRef<'a> {
  pub fn value(&'a self) -> Option<&'a C5DataValue> {
    self._lock.get(&self._natural_key_path).map(|(value, _source)| value)
  }

  pub fn source(&'a self) -> Option<&'a ConfigSource> {
    self._lock.get(&self._natural_key_path).map(|(_value, source)| source)
  }
}

#[derive(Clone)]
pub(crate) struct C5DataStore {
  _logger: Arc<dyn Logger>,
  _stats_recorder: Arc<dyn StatsRecorder>,
  _secret_key_path_segment: String,
  _secret_key_store: Arc<SecretKeyStore>,
  /// The hash of each key's last decrypted secret and its plaintext.
  _value_hash_cache: Arc<RwLock<HashMap<String, (Vec<u8>, Vec<u8>)>>>,
  _data: Arc<RwLock<SkipMap<NatLexOrderedString, (C5DataValue, ConfigSource)>>>,
  /// The sources holding each key, oldest write first. The last one is the value in `_data`
  /// and carries `None`; every earlier one carries the value it is hidden behind.
  _held: Arc<RwLock<BTreeMap<String, Vec<(ConfigSource, Option<C5DataValue>)>>>>,
  /// The key path of each secret that could not be opened and became `Null`.
  _unopened_secrets: Arc<RwLock<Vec<String>>>,
}

/// What a key resolves to after a source stopped holding it, when that changed.
pub(crate) enum Withdrawn {
  /// Another source still holds the key, so its value is now the one read.
  FellBack { old_value: C5DataValue, new_value: C5DataValue },
  Removed { old_value: C5DataValue },
}

impl C5DataStore {
  pub fn new(
    logger: Arc<dyn Logger>,
    stats_recorder: Arc<dyn StatsRecorder>,
    secret_key_path_segment: String,
    secret_key_store: Arc<SecretKeyStore>,
  ) -> C5DataStore {
    return C5DataStore {
      _logger: logger,
      _stats_recorder: stats_recorder,
      _secret_key_path_segment: format!(".{}", secret_key_path_segment),
      _secret_key_store: secret_key_store,
      _value_hash_cache: Arc::new(RwLock::new(HashMap::new())),
      _data: Arc::new(RwLock::new(SkipMap::new())),
      _held: Arc::new(RwLock::new(BTreeMap::new())),
      _unopened_secrets: Arc::new(RwLock::new(Vec::new())),
    };
  }

  pub fn get_data(&self, key: &str) -> Option<C5DataValue> {
    self._stats_recorder.record_counter_increment(
      hashmap! {
        "group".to_string() => TagValue::String("c5store".to_string()),
      },
      "get_attempts".to_string(),
    );
    let natural_key_path = NatLexOrderedString::from(key);
    let rwlock = self._data.read();

    return rwlock.get(&natural_key_path).map(|(value, _source)| value.clone());
  }

  // This exists if there are memory use concerns around calling get_data
  pub fn get_data_ref(&self, key: &str) -> Option<C5StoreDataValueRef> {
    self._stats_recorder.record_counter_increment(
      hashmap! {
        "group".to_string() => TagValue::String("c5store".to_string()),
      },
      "get_attempts".to_string(),
    );
    let natural_key_path = NatLexOrderedString::from(key);
    let rwlock = self._data.read();
    let contains_key = rwlock.contains_key(&natural_key_path);

    if contains_key {
      return Some(C5StoreDataValueRef {
        _lock: rwlock,
        _natural_key_path: natural_key_path,
      });
    }

    return None;
  }

  pub(crate) fn unopened_secrets(&self) -> Vec<String> {
    self._unopened_secrets.read().clone()
  }

  pub fn set_data(&self, key: &str, value: C5DataValue) -> Option<C5DataValue> {
    let source = ConfigSource::Provider("UnknownProvider".to_string());
    self._set_data_internal(key, value, source).0
  }

  /// Recursively traverses a `C5DataValue` and decrypts any secrets found in-place.
  /// This is an internal method of the C5DataStore.
  fn _decrypt_value_recursive_in_place(&self, value: &mut C5DataValue, path_for_logging: &str) {
    match value {
      C5DataValue::Map(map) => {
        #[cfg(feature = "secrets")]
        if let Some(secret_val) = map.get(".c5encval") {
          let temp_log_key = format!("{}.<secret>", path_for_logging);

          if let Some(decrypted_bytes) = self._get_secret(&temp_log_key, secret_val) {
            *value = C5DataValue::Bytes(decrypted_bytes);
          } else {
            *value = C5DataValue::Null;
            self._unopened_secrets.write().push(path_for_logging.to_string());
          }
          return;
        }

        for (key, child_value) in map.iter_mut() {
          let child_path = format!("{}.{}", path_for_logging, key);
          self._decrypt_value_recursive_in_place(child_value, &child_path);
        }
      }
      C5DataValue::Array(arr) => {
        for (i, item) in arr.iter_mut().enumerate() {
          let item_path = format!("{}.{}", path_for_logging, i);
          self._decrypt_value_recursive_in_place(item, &item_path);
        }
      }
      _ => (),
    }
  }

  /// Returns the value the key read before and the value it now holds, secrets decrypted.
  pub(crate) fn _set_data_internal(
    &self,
    key: &str,
    mut value: C5DataValue,
    source: ConfigSource,
  ) -> (Option<C5DataValue>, C5DataValue) {
    self._stats_recorder.record_counter_increment(
      hashmap! { "group".to_string() => TagValue::String("c5store".to_string()), },
      "set_attempts".to_string(),
    );

    self._decrypt_value_recursive_in_place(&mut value, key);

    let mut held = self._held.write();
    let holders = held.entry(key.to_string()).or_default();
    holders.retain(|(holder, _)| holder != &source);

    let old_value = self
      ._data
      .write()
      .insert(NatLexOrderedString::from(key), (value.clone(), source.clone()))
      .map(|(old_value, _old_source)| old_value);
    if let Some((_, hidden @ None)) = holders.last_mut() {
      *hidden = old_value.clone();
    }
    holders.push((source, None));
    (old_value, value)
  }

  /// The keys `source` holds at `key_path` or below.
  pub(crate) fn keys_held_by(&self, source: &ConfigSource, key_path: &str) -> Vec<String> {
    let below = format!("{}.", key_path);
    self
      ._held
      .read()
      .range(key_path.to_string()..)
      .take_while(|(key, _)| key.as_str() == key_path || key.starts_with(&below))
      .filter(|(_, holders)| holders.iter().any(|(holder, _)| holder == source))
      .map(|(key, _)| key.clone())
      .collect()
  }

  /// Drops `source`'s value for `key`. The key then reads as the most recent value another
  /// source still holds. With none, the key is gone.
  pub(crate) fn withdraw(&self, key: &str, source: &ConfigSource) -> Option<Withdrawn> {
    let mut held = self._held.write();
    let holders = held.get_mut(key)?;
    let position = holders.iter().position(|(holder, _)| holder == source)?;
    let was_winner = position == holders.len() - 1;
    holders.remove(position);
    let next = match holders.last_mut() {
      Some((next_source, hidden)) if was_winner => Some((next_source.clone(), hidden.take()?)),
      _ => None,
    };
    if holders.is_empty() {
      held.remove(key);
    }
    if !was_winner {
      return None;
    }

    let natural_key = NatLexOrderedString::from(key);
    let mut data = self._data.write();
    let (old_value, _) = data.remove(&natural_key)?;
    match next {
      Some((next_source, new_value)) => {
        data.insert(natural_key, (new_value.clone(), next_source));
        Some(Withdrawn::FellBack { old_value, new_value })
      }
      None => Some(Withdrawn::Removed { old_value }),
    }
  }

  pub fn get_source_info(&self, key: &str) -> Option<ConfigSource> {
    let natural_key_path = NatLexOrderedString::from(key);
    let rwlock = self._data.read();
    rwlock.get(&natural_key_path).map(|(_value, source)| source.clone())
  }

  #[cfg(feature = "secrets")]
  fn _get_secret(&self, key_path: &str, value: &C5DataValue) -> Option<Vec<u8>> {
    let data_result = value.clone().try_into();
    if data_result.is_err() {
      self
        ._logger
        .warn(format!("Key Path `{}` data is invalid", key_path).as_str());
      return None;
    }

    let data: Vec<C5DataValue> = data_result.unwrap();

    if data.len() != 3 {
      self
        ._logger
        .warn(format!("Key path `{}` does not have the required number of arguments", key_path).as_str());
      return None;
    }

    let algo_value = data[0].clone().try_into();
    if algo_value.is_err() {
      self
        ._logger
        .warn(format!("Key Path `{}` algo is invalid", key_path).as_str());
      return None;
    }

    let secret_key_name_value = data[1].clone().try_into();
    if secret_key_name_value.is_err() {
      self
        ._logger
        .warn(format!("Key Path `{}` secret key name is invalid", key_path).as_str());
      return None;
    }

    let encoded_data_value = data[2].clone().try_into();
    if encoded_data_value.is_err() {
      self
        ._logger
        .warn(format!("Key Path `{}` encoded data is invalid", key_path).as_str());
      return None;
    }

    let algo: String = algo_value.unwrap();
    let secret_key_name: String = secret_key_name_value.unwrap();
    let encoded_data: String = encoded_data_value.unwrap();

    let hash_value = _calc_hash_value(&algo, &secret_key_name, &encoded_data)?;

    if let Some((cached_hash, plaintext)) = self._value_hash_cache.read().get(key_path) {
      if cached_hash == &hash_value {
        return Some(plaintext.clone());
      }
    }

    self._stats_recorder.record_counter_increment(
      hashmap! {
        "group".to_string() => TagValue::String("c5store".to_string()),
      },
      "set_secret_attempts".to_string(),
    );

    let decryptor_opt = self._secret_key_store.get_decryptor(&algo);
    let key_opt = self._secret_key_store.get_key(&secret_key_name);

    if decryptor_opt.is_none() || key_opt.is_none() {
      self
        ._logger
        .warn(format!("Key Path `{}` decryptor or key is not loaded", key_path).as_str());
      return None;
    }

    let decryptor = decryptor_opt.unwrap();
    let key = key_opt.unwrap();

    let encoded_data_bytes = encoded_data.as_bytes().to_vec();
    let decrypted_val_result = decryptor.decrypt(&encoded_data_bytes, &key);

    if decrypted_val_result.is_err() {
      self._logger.warn(
        format!(
          "Key Path `{}` could not decrypt due to error {:?}",
          key_path,
          decrypted_val_result.unwrap_err()
        )
        .as_str(),
      );
      return None;
    }

    let plaintext = decrypted_val_result.unwrap();
    self
      ._value_hash_cache
      .write()
      .insert(key_path.to_string(), (hash_value, plaintext.clone()));
    return Some(plaintext);
  }

  /// Check if the exact key exists
  pub fn exists(&self, key: &str) -> bool {
    self._stats_recorder.record_counter_increment(
      hashmap! {
        "group".to_string() => TagValue::String("c5store".to_string()),
      },
      "exists_attempts".to_string(),
    );

    return self._data.read().contains_key(&NatLexOrderedString::from(key));
  }

  /// Checks if the key's prefix exist
  pub fn prefix_key_exists(&self, key: &str) -> bool {
    self._stats_recorder.record_counter_increment(
      hashmap! {
        "group".to_string() => TagValue::String("c5store".to_string()),
      },
      "prefix_key_exists_attempts".to_string(),
    );

    if self.exists(key) {
      return true;
    }

    let natural_key_path = NatLexOrderedString::from(key);
    let rwlock = self._data.read();

    // Use range scan for efficiency with SkipMap
    let prefix_dot = key.to_string() + ".";
    let mut range = rwlock.range((Bound::Included(&natural_key_path), Bound::Unbounded));

    // Check the first element greater than or equal to the key itself
    if let Some((found_key, _)) = range.next() {
      if found_key.0.starts_with(key) {
        if found_key.0 != key && found_key.0.starts_with(&prefix_dot) {
          return true;
        }
        // If found_key == key, it's an exact match, handled by self.exists earlier.
        // If it starts with key but not key + ".", like "abc" matching "abcdef", we don't count it as prefix for *path* exists.
      }
    }

    return false;
  }

  pub fn keys_with_prefix(&self, key_path_option: Option<&str>) -> Vec<String> {
    return match key_path_option {
      None => self._data.read().iter().map(|entry| (entry.0).0.clone()).collect(),
      Some(key_path) => {
        let mut result = vec![];

        let prefix_key = key_path.to_string() + ".";
        let natural_key_path = NatLexOrderedString::from(key_path);
        let rwlock = self._data.read();
        let range = rwlock.range((Bound::Included(&natural_key_path), Bound::Unbounded));

        for entry in range {
          if !(entry.0).0.starts_with(&*prefix_key) {
            break;
          }

          result.push((entry.0).0.clone());
        }

        result
      }
    };
  }

  /// Fetches all configuration entries under a given prefix and reconstructs
  /// them into a hierarchical `serde_json::Value`.
  ///
  /// Treats numeric path segments (e.g., "0", "1") as array indices where possible,
  /// otherwise treats segments as object keys.
  ///
  /// # Arguments
  /// * `prefix` - The key path prefix. If empty, fetches all entries.
  ///
  /// # Returns
  /// A `Result` containing the reconstructed `serde_json::Value` or a `ConfigError`.
  /// Returns `Ok(JsonValue::Null)` if the prefix exists but has no children,
  /// or if the prefix itself doesn't exist.
  /// Main entry point for reconstruction. Fetches flattened keys and delegates to the recursive builder.
  pub(crate) fn fetch_children_as_c5_value(&self, prefix: &str) -> Result<C5DataValue, ConfigError> {
    let data_lock = self._data.read();

    let prefix_dot = if prefix.is_empty() {
      String::new()
    } else {
      format!("{}.", prefix)
    };

    let start_bound = if prefix.is_empty() {
      Bound::Unbounded
    } else {
      Bound::Included(NatLexOrderedString::from(prefix_dot.as_str()))
    };

    let mut child_paths = BTreeMap::new();
    for (key_nat_lex, (c5_value, _source)) in data_lock.range((start_bound.as_ref(), Bound::Unbounded)) {
      let full_key = &key_nat_lex.0;

      if !prefix.is_empty() && !full_key.starts_with(&prefix_dot) {
        // Also need to handle the case where the key is the prefix itself
        if full_key != prefix {
          break;
        }
      }

      let relative_path = if prefix.is_empty() {
        full_key.as_str()
      } else {
        full_key.strip_prefix(&prefix_dot).unwrap_or("")
      };

      if !relative_path.is_empty() {
        let path_parts: Vec<String> = split_and_unescape_path(relative_path);
        child_paths.insert(path_parts, c5_value.clone());
      }
    }

    // Handle the case where the prefix itself is a key to a non-map value.
    if child_paths.is_empty() {
      if let Some(value) = self.get_data(prefix) {
        return Ok(value);
      }
    }

    if child_paths.is_empty() {
      return Ok(C5DataValue::Null);
    }

    Ok(build_nested_value(child_paths))
  }
}

#[derive(Clone)]
pub(crate) struct C5StoreSubscriptions {
  _simple_listeners: Arc<RwLock<MultiMap<String, Box<ChangeListener>>>>,
  _detailed_listeners: Arc<RwLock<MultiMap<String, Box<DetailedChangeListener>>>>,
  _removal_listeners: Arc<RwLock<MultiMap<String, Box<RemovalListener>>>>,
}

impl C5StoreSubscriptions {
  pub fn new() -> C5StoreSubscriptions {
    return C5StoreSubscriptions {
      _simple_listeners: Arc::new(RwLock::new(MultiMap::new())),
      _detailed_listeners: Arc::new(RwLock::new(MultiMap::new())),
      _removal_listeners: Arc::new(RwLock::new(MultiMap::new())),
    };
  }
}

impl C5StoreSubscriptions {
  pub fn add(&self, key_path: &str, listener: Box<ChangeListener>) {
    self._simple_listeners.write().insert(key_path.to_string(), listener);
  }

  pub fn add_detailed(&self, key_path: &str, listener: Box<DetailedChangeListener>) {
    self._detailed_listeners.write().insert(key_path.to_string(), listener);
  }

  pub fn add_removed(&self, key_path: &str, listener: Box<RemovalListener>) {
    self._removal_listeners.write().insert(key_path.to_string(), listener);
  }

  pub fn notify_removed(&self, notify_key_path: &str, removed_key_path: &str, old_value: &C5DataValue) {
    if let Some(listeners) = self._removal_listeners.read().get_vec(notify_key_path) {
      for listener in listeners {
        listener(notify_key_path, removed_key_path, old_value);
      }
    }
  }

  pub fn notify_value_change(
    &self,
    notify_key_path: &str,
    changed_key_path: &str,
    new_value: &C5DataValue,
    old_value: Option<&C5DataValue>,
  ) {
    // Notify simple listeners (ignore old_value)
    let simple_lock = self._simple_listeners.read();
    if let Some(simple_listeners) = simple_lock.get_vec(notify_key_path) {
      for listener in simple_listeners {
        listener(notify_key_path, changed_key_path, new_value);
      }
    }
    drop(simple_lock);

    let detailed_lock = self._detailed_listeners.read();
    if let Some(detailed_listeners) = detailed_lock.get_vec(notify_key_path) {
      for listener in detailed_listeners {
        listener(notify_key_path, changed_key_path, new_value, old_value);
      }
    }
  }
}

#[cfg(feature = "secrets")]
fn _calc_hash_value(algo: &String, secret_key_name: &String, encoded_data: &String) -> Option<Vec<u8>> {
  let mut hasher = Sha256::new();
  hasher.update(algo.as_bytes());
  hasher.update(secret_key_name.as_bytes());
  hasher.update(encoded_data.as_bytes());

  return Some(hasher.finalize().to_vec());
}

/// The main entry point for building a nested C5DataValue from paths.
fn build_nested_value(paths: BTreeMap<Vec<String>, C5DataValue>) -> C5DataValue {
  build_nested_value_recursive(paths, false)
}

/// The recursive engine for building the nested C5DataValue.
/// The `force_map` parameter is used to override the array detection heuristic.
fn build_nested_value_recursive(paths: BTreeMap<Vec<String>, C5DataValue>, force_map: bool) -> C5DataValue {
  // Base case: If there's one entry and its path is empty, it's a terminal value.
  if paths.len() == 1 {
    if let Some((path, value)) = paths.first_key_value() {
      if path.is_empty() {
        return value.clone();
      }
    }
  }

  let mut groups: BTreeMap<String, BTreeMap<Vec<String>, C5DataValue>> = BTreeMap::new();
  for (path, value) in paths {
    if !path.is_empty() {
      let group_key = path[0].clone();
      let remaining_path = path[1..].to_vec();
      groups.entry(group_key).or_default().insert(remaining_path, value);
    }
  }

  let child_keys: BTreeSet<String> = groups.keys().cloned().collect();

  if !force_map && is_array_heuristic(&child_keys) {
    let mut array = Vec::new();
    for i in 0..child_keys.len() {
      let key_str = i.to_string();
      if let Some(sub_paths) = groups.get(key_str.as_str()) {
        // When building array elements, the next level is never forced to be a map.
        array.push(build_nested_value_recursive(sub_paths.clone(), false));
      }
    }
    C5DataValue::Array(array)
  } else {
    let mut map = HashMap::new();
    for (key, sub_paths) in groups {
      // Check if this key signals that its children must be a map.
      let force_map_for_next_level = key.ends_with("#map");
      let final_key = key.strip_suffix("#map").unwrap_or(&key);
      map.insert(
        final_key.to_string(),
        build_nested_value_recursive(sub_paths, force_map_for_next_level),
      );
    }
    C5DataValue::Map(map)
  }
}

/// Implements the strict array detection rule.
fn is_array_heuristic(keys: &BTreeSet<String>) -> bool { 
  if keys.is_empty() {
    return false;
  }

  for (i, key) in keys.iter().enumerate() {
    if let Ok(num_key) = key.parse::<usize>() {
      if num_key != i {
        return false;
      }
    } else {
      return false;
    }
  }
  true
}

/// Splits a flattened path by unescaped dots and un-escapes each resulting segment.
fn split_and_unescape_path(path: &str) -> Vec<String> {
  let mut parts = Vec::new();
  let mut current_part = String::new();
  let mut chars = path.chars();
  let mut is_escaped = false;

  while let Some(c) = chars.next() {
    if is_escaped {
      current_part.push(c);
      is_escaped = false;
    } else if c == '\\' {
      is_escaped = true;
    } else if c == '.' {
      parts.push(current_part);
      current_part = String::new();
    } else {
      current_part.push(c);
    }
  }

  parts.push(current_part);
  parts
}
