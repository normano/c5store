# Changelog
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Rolling a release turns what has accumulated under `[Unreleased]` into a version. Insert a `## [x.y.z] - YYYY-MM-DD` heading directly below `[Unreleased]`, move the sections that have entries down under that heading, and leave the empty section headings behind. `[Unreleased]` therefore always stays at the top with its full set of sections, ready for the next change, and version headings run newest first with every released version keeping an entry.

Between rolls, an entry goes under `[Unreleased]` in the section matching its change type: `Added` for new features, `Changed` for changes to existing behaviour, `Deprecated` for features about to go, `Removed` for features now gone, `Fixed` for bug fixes and `Security` for vulnerabilities. A section with no entries is left empty rather than deleted.

## [Unreleased]

### Added

### Changed

### Deprecated

### Removed

### Fixed

### Security

## [0.9.0] - 2026-12-29

### Added
- `SecretOptions::fail_on_unopened_secret`: `create_c5store` fails when a secret in the configuration files cannot be opened and names each one. Off by default.
- `SecretOptions::load_optional_credentials_from_systemd`: systemd credentials loaded as the required ones are, except that one whose file is not there is skipped. An app can list a key it will only have later.

## [0.8.0] - 2026-12-22

### Added
- `XWingSecretDecryptor`, `MlKem768SecretDecryptor` and `MlKem1024SecretDecryptor` open the `xwing`, `mlkem768` and `mlkem1024` secrets c5cli writes.
- A `.pem` file in `secret_keys_path` can hold an X-Wing or ML-KEM private key.
- `KeyFormat::Pem` loads a systemd credential holding an X25519, X-Wing or ML-KEM private key. A credential that is none of them fails the load.

### Changed
- `KeyFormat` is `#[non_exhaustive]`. A `match` on it needs a `_` arm.

### Fixed
- `EciesX25519SecretDecryptor` answers `BadKeyPubPriv` for a key that is not 32 bytes. It panicked before.

## [0.7.0] - 2026-12-13

### Added
- `C5FileValueProvider` reads glob entries in `paths` (`"static/*.yaml"`), every match in sorted order. A glob that is absolute or holds `..` is refused with `ProviderSchemaError::GlobOutsideBase`.
- `format: auto` picks each file's format from its extension.
- `C5FileValueProvider::default` registers the `toml` deserializer with the `toml` feature.
- `C5StoreMgr::reload(name)` reads a provider again now.
- `C5StoreMgr::reloader()` returns a `C5StoreReloader`, a cloneable handle that reloads a provider from any thread.
- The store keeps each source's value for a key. A key reads as its most recent write from any source.
- `HydrateContext::keys` lists the keys a provider holds and `HydrateContext::remove` drops one. A removed key reads as the most recent value another source still holds. With none, the key is gone. `C5StoreRoot::subscribe_removed` hears a key that is gone (`RemovalListener`).
- `C5FileValueProvider` removes the keys it holds in a section when every file of the section read and parsed and the keys were not written, such as those of a deleted file.
- `PathEntry::new`.

### Changed
- `HydrateContext` has a private field. Build it with `HydrateContext::new(logger)` in place of a struct literal.
- `PathEntry` and `ProviderSchemaError` are `#[non_exhaustive]`. Build a `PathEntry` with `PathEntry::new`. A `match` on `ProviderSchemaError` needs a `_` arm.

### Fixed
- A provider in the middle of a read held up every other provider's refresh and reload until it finished. Different providers now read at the same time. Two reads of one provider take turns.
- A file a section names that was gone or could not be read on a refresh panicked the refresh thread, which then never read again. After registration such a file is logged at error and its section keeps its values. At registration it still panics.
- A secret written again with the same ciphertext, such as on a provider refresh, read as `Null`. It now decrypts to the same value and notifies nothing.
- A changed secret notified its encrypted map. It now notifies the decrypted value.

### Security
- An environment variable under `secret_key_env_prefix`, `C5_SECRETKEY_<NAME>` by default, is no longer also read as configuration. Its key was stored as the value of `secretkey_<name>`, where anything reading the store could see it.

## [0.6.0] - 2026-11-28

### Added
- `EciesX25519SecretDecryptor::default()`.

### Changed
- `ecies_25519` 0.3 and `toml` 1.
- PEM keys are parsed by `ecies_25519`.

### Removed
- The LGPL `curve25519-parser` dependency due to concerns around publishing desktop apps with it.

## [0.5.2] - 2026-11-07

### Changed
- YAML is parsed with `yaml_serde` 0.10 instead of `serde_yaml` 0.9. `ConfigError::YamlParseError`, `SerializationError::Yaml` and `serde_yaml_val_to_c5_value` now carry `yaml_serde` types.
- The `bootstrapper` feature uses `reqwest` 0.13 with rustls as its only feature. `BootstrapError` carries a 0.13 `reqwest::Error`.
- `parking_lot` 0.13, `base64` 0.23 and `sha2` 0.11.

### Removed
- The unused `num-traits` and `paste` dependencies.

## [0.5.1] - 2026-11-07

### Changed
- The store's ordered map is `xskiplist` 0.9 instead of `skiplist` 0.6.

## [0.5.0] - 2026-09-09

### Added
- `paths` on a `C5FileValueProvider` section: files read in order, a later file's keys winning.
- A `paths` entry may name `${release_env}`, `${env}` or `${region}`, resolved by `C5FileValueProvider::with_vars`. Literal entries are required, interpolated ones optional. A substituted value must be a single path segment.
- `LadderVars`, `PathEntry` and `ProviderSchemaError`.

### Changed
- `path` and `paths` are mutually exclusive; a section naming both is refused.
- `C5FileValueProviderSchema::path: String` is now `paths: Vec<PathEntry>`.
- `C5ValueProviderSchema::from_map` answers `ProviderSchemaError` rather than `()`; an absent loader key no longer panics.
- An unreadable provider section is logged and left unregistered, not dropped silently.
- A missing provider path panics whether relative or absolute. The absolute case stored `Null` and abandoned the remaining entries and sections.
- Provider path panics name the section and the path.

## [0.4.14] - 2026-09-06

### Added
- serialization::toml::deserialize_toml, so a C5FileValueProvider section can declare format = "toml" once the caller registers it.

### Changed
- C5FileValueProvider::register_deserializer is public, so a caller can add a format the crate does not ship.
- serialization::toml_value_to_c5_value moved to serialization::toml::toml_value_to_c5_value.

### Fixed
- C5StoreBranch::key_paths_with_prefix returns key paths relative to the branch, and None lists the branch's own keys rather than every key in the store.
- The crate builds and tests without the secrets feature again. --no-default-features and every combination lacking secrets failed to compile.
- get_source reports Provider(name) for a value written by a value provider, where it previously reported SetProgrammatically.

## [0.4.13] - 2026-09-06

### Changed
- ConfigBootstrapper::run now errors with TargetIsDir when a target path is a directory, instead of skipping it as an existing file.

### Removed
- BootstrapError::GitUnsupportedHostForAutomaticUrl, which was never constructed.

## [0.4.12] - 2025-10-13

### Added
- Support for escaping dots in keys so they are treated as one string

## [0.4.10] - 2025-10-06

### Added
- Environment Variable Case Selection in C5Options

### Fixed
- A bug where numbered map keys regardeless of sequential order were deserialized as arrays instead of numbered key map. Use "#map" suffix to force map if really need to start at 0. Keys starting with 0 with a sequence of numbers will be deserialized as an array.

## [0.4.9] - 2025-10-06

### Fixed
- Map key deserialization to support more data types

## [0.4.8] - 2025-09-24

### Added
- Updated skiplist dep to briong in rand-09

## [0.4.7] - 2025-09-10

### Added
- Support for secrets decryption in arrays.

## [0.4.6] - 2025-09-10

### Changed
- get_into() now supports automatic bytes to string conversion

## [0.4.5] - 2025-09-09

### Changed
- Added KeyFormat to SystemdCredential

## [0.4.4] - 2025-09-09

### Changed
- undefined CREDENTIALS_DIRECTORY for systemd feature is now non fatal

## [0.4.3] - 2025-09-02

### Added
- Transparent deserialization of decrypted secrets when using get_into_struct

## [0.4.2] - 2025-09-01

### Added
- Support to provide secret keys via SystemD

## [0.4.0] - 2025-05-11

### Added
- Introduced ConfigBootstrapper to ensure config files exist, sourcing from local paths, HTTP URLs, or Git repos.

## [0.3.1] - 2025-04-26

### Changed
*   Enhanced `C5Store::get_into_struct<T>()` to support deserialization from configurations where values are provided as flattened keys (e.g., `database.host`, `database.port`) in addition to nested map structures. This allows structs to be populated correctly from environment variables or flattened config files.

## [0.3.0] - 2025-04-23

### Added

*   **Environment Variable Overrides:** Configuration values can now be overridden by setting environment variables (e.g., `C5_DATABASE__HOST=localhost` overrides `database.host`). Env vars have higher priority than files.
*   **Struct Deserialization:** Added `C5Store::get_into_struct<T>(key_path)` method to deserialize a configuration branch directly into a Rust struct using `serde`.
*   **Configuration Source Tracking:**
    *   Added `ConfigSource` enum to represent the origin of a value (File, Environment Variable, Provider, etc.).
    *   Added `C5Store::get_source(key_path)` method to retrieve the source of a configuration value.
    *   Internal storage now tracks the source alongside the value.
*   **Directory Loading:** `create_c5store` now accepts directory paths in `config_paths`. It will load and merge all supported files (`.yaml`, `.yml`, `.toml`) found within, processed alphabetically.
*   **TOML Configuration Files:** Added support for loading configuration from `.toml` files alongside `.yaml` (requires `toml` feature, enabled by default via `full` feature or explicitly).
*   **Optional Feature Flags:**
    *   `dotenv`: Enables loading environment variables from a `.env` file at startup using `C5StoreOptions::dotenv_path`.
    *   `toml`: Enables parsing of `.toml` configuration files.
    *   `secrets`: Enables all secrets management functionality (enabled by default). Can be disabled via `default-features = false` for smaller builds if secrets are not needed.
    *   `full`: Convenience feature to enable `dotenv`, `toml`, and `secrets`.
*   **Secrets Key Loading from Environment:** Added `SecretOptions::load_secret_keys_from_env` and `secret_key_env_prefix` to load base64-encoded secret keys from environment variables (requires `secrets` feature).
*   **Detailed Change Notifications:**
    *   Added `DetailedChangeListener` type alias.
    *   Added `C5Store::subscribe_detailed(key_path, listener)` method. Listeners receive both the new value and the previous value (`Option<&C5DataValue>`).
*   **Natural/Lexicographical Sorting:** Added internal utilities and `NatLexOrderedString` for improved key sorting within the store, prioritizing lexicographical sorting for same-length keys (like ULIDs) and natural sorting otherwise.

### Changed

*   **BREAKING:** `C5Store::get_into<T>(key_path)` now returns `Result<T, ConfigError>` instead of `Option<T>` for better error handling. Callers must update to handle `Result`.
*   **BREAKING:** `create_c5store` now returns `Result<(impl C5Store, C5StoreMgr), ConfigError>` to propagate errors during loading (IO, parsing, secrets, etc.). Callers must update to handle `Result`.
*   **Error Handling:** Introduced `ConfigError` enum for specific error reporting across the library (KeyNotFound, TypeMismatch, IO errors, Parse errors, Deserialization errors, Secrets errors, etc.).
*   **Internal:** `C5DataStore` now stores configuration values internally as `(C5DataValue, ConfigSource)`.
*   **Internal:** `read_config_data` now encapsulates all loading (files, dirs, env vars), merging, provider separation, and initial application of values to the store.
*   **Dependencies:** Added `thiserror`. Made `toml`, `dotenvy`, `ecies_25519`, `curve25519-parser`, `sha2` optional based on features.

### Fixed

*   Resolved potential `RefCell` double-borrow panic within `ChangeNotifier`'s debouncing logic.

## [0.2.7]

### Changed
- Added multiple C5DataValue TryInto and From data type support for (i|u)8-64. Using macros to generate this code.
- Added C5DataValue ref TryInto and From for all types
- C5DataValue::*Integer TryInto can now support conversion from base int or uint when appropriate. No more having to use i64 as the base type to convert to another one. Ideally i64 is used for negative numbers while u64 is used for 0 to u64::max.

### Fixed
- Fix notify_value_change so that it notifies all subscribers on a key.

## [0.2.3]

### Changed
- create_c5store returns C5StoreRoot struct rather than impl trait

## [0.2.2]

### Added
- build_flat_map function and is public for any value providers to use to smash down objects into dot notation
- HydrateContext.push_value_to_data_store is public so value providers can send their deserialized objects to the data store for merging

### Changed
- File Value Provider now merges objects into the data store. Functionality before this was that an object would be put into the data store which get would return an C5Value::Map.

## [0.2.1]

### Changed
- Set SecretOptions fields to public

## [0.2.0]

### Added
- Secrets decryption with ECIES 25519 library.

### Changed
- Tags are now <string, TagValue> instead of <string, string> to reflect the idea that tags can be different datatypes.