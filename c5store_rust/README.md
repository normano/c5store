# C5Store: configuration and secrets in one store for Rust

[![License: MPL-2.0](https://img.shields.io/badge/License-MPL%202.0-brightgreen.svg)](https://opensource.org/licenses/MPL-2.0)
[![Crates.io](https://img.shields.io/crates/v/c5store.svg)](https://crates.io/crates/c5store)

C5Store loads an application's configuration and secrets into one store. It reads YAML and TOML files, applies environment variable overrides, decrypts secrets written inline in the config and hands values back as Rust types or deserialized structs. Every value is reached by a dot-separated key path such as `database.host`.

This crate is the reference implementation of C5Store. There are also [JavaScript](https://github.com/normano/c5store/tree/main/c5store_js) and [Java](https://github.com/normano/c5store/tree/main/c5store_java) implementations of the same config format. They do not have every feature of this crate yet.

## Status

Version 0.6.0, Rust edition 2024. It needs Rust 1.88 or newer. The API is in use and still pre-1.0, so a release can still change it. [CHANGELOG.md](CHANGELOG.md) lists what each release changed.

## Motivation

An application usually takes configuration from several places: a shared file, a file per environment, variables set by the deployment and secrets that must not sit in plain text. Each source tends to bring its own loading code and its own way of reaching a value.

c5store merges all of them into one store. Code reads every value the same way, whatever its source. The store also records where each value came from.

## Key Features

- **Layered files.** YAML files, TOML files and whole directories are read in the order given. A later file's keys win.
- **Environment overrides.** `C5_DATABASE__HOST=db.example.com` overrides `database.host`. Values are parsed as booleans and numbers where they fit.
- **Inline secrets.** A value written as `.c5encval: [algorithm, key name, ciphertext]` is decrypted while the store loads. `xwing` (post-quantum hybrid), `mlkem768`, `mlkem1024` and `ecies_x25519` are bundled. Keys can come from a directory, environment variables or systemd credentials.
- **Typed reads.** `get_into::<T>` reads one value as a Rust type. `get_into_struct::<T>` deserializes a whole section with serde.
- **Value providers.** A section can be filled from another source at load time and refreshed on a timer. `C5FileValueProvider` is built in and can layer its files per environment.
- **Change subscriptions.** A listener fires when a value at or under a key path changes.
- **Branches.** A branch is a view rooted at one key path, so code that owns one section reads it with relative paths.
- **Source tracking.** `get_source` tells you which file, environment variable or provider set a value.
- **Bootstrapping.** With the `bootstrapper` feature, missing config files are fetched from a local path, an HTTP URL or a Git repository before the store loads.

## Install

```toml
[dependencies]
c5store = "0"
serde = { version = "1", features = ["derive"] }
```

| Feature | Default | Enables |
|---|---|---|
| `secrets` | yes | Inline `.c5encval` decryption, `SecretOptions`, `SecretKeyStore`, the bundled `base64`, `ecies_x25519`, `xwing`, `mlkem768` and `mlkem1024` decryptors |
| `secrets_systemd` | no | Reading decryption keys from the `systemd` credential store (Linux) |
| `toml` | no | Parsing `.toml` config files |
| `dotenv` | no | Loading a `.env` file before process environment variables are read |
| `bootstrapper` | no | `ConfigBootstrapper`, which fetches missing config files from a path, URL or Git repository |
| `full` | no | `dotenv`, `toml`, `secrets` and `bootstrapper` together |

`secrets_systemd` is not part of `full` and is not on by default on any target, so enable it explicitly:

```toml
c5store = { version = "0", features = ["secrets_systemd"] }
```

## Getting Started

```yaml
# config/common.yaml
database:
  host: localhost
  pool_size: 10
```

```rust
use c5store::{create_c5store, C5Store};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let paths = vec![
    PathBuf::from("config/common.yaml"),
    PathBuf::from("config/local.yaml"),
  ];

  let (store, _store_mgr) = create_c5store(paths, None)?;

  let host: String = store.get_into("database.host")?;
  let pool_size: u64 = store.get_into("database.pool_size")?;

  println!("{host} with {pool_size} connections");
  Ok(())
}
```

Running it with `C5_DATABASE__HOST=db.example.com` set prints `db.example.com` instead of `localhost`.

`_store_mgr` runs provider refreshes. Keep it alive for as long as you register providers.

## Common Tasks

| What you want to do | What to reach for |
|---|---|
| Read one value as a Rust type | `get_into::<T>(path)` |
| Fill a struct from a config section | `get_into_struct::<T>(path)` |
| Read a value and its origin without cloning | `get_ref(path)` |
| Override any value from the environment | `C5_SECTION__KEY=value` |
| Choose how env var names map to key case | `C5StoreOptions::env_case` |
| Decrypt a secret stored in the config file | `.c5encval` plus `SecretOptions` |
| Hand a decryption key in from `systemd` | `SecretOptions::load_credentials_from_systemd` |
| Load a section from an external file | `.provider` plus `C5FileValueProvider` |
| Layer that file per environment | `paths: [app.toml, "${release_env}.toml"]` plus `with_vars` |
| Refresh a provider's data on a timer | `C5StoreMgr::set_value_provider(.., secs)` |
| React when a value changes | `subscribe` or `subscribe_detailed` |
| Scope every read to one subtree | `branch(path)` |
| Find out where a value came from | `get_source(path)` |
| Keep a numeric-keyed section a map, not an array | the `#map` key suffix |
| Enumerate what is loaded | `key_paths_with_prefix(prefix)` |
| Fetch config files that are not on disk yet | the `bootstrapper` feature |

## Known Limitations

- Environment variable names become camelCase key paths by default, so `C5_DATABASE__POOL_SIZE` sets `database.poolSize`. Keys read from files are used as written. Set `C5StoreOptions::env_case` to `Case::Snake` to match snake_case files.
- A secret whose decryptor or key name is not registered loads as `Null` with an error logged. The load does not fail.
- YAML tagged values are read as `Null`.
- The bootstrapper fetches HTTP URLs with a plain GET. It has no settings for authentication, headers, timeouts or redirects.

## Documentation

- [Usage guide](README.USAGE.md): each task with code, from loading files to secrets, providers and subscriptions.
- [API reference](API_REFERENCE.md): every public type and function with its signature and constraints.
- [Changelog](CHANGELOG.md): what each release changed.

## License

Licensed under the Mozilla Public License 2.0. Issues and pull requests are welcome on the [project repository](https://github.com/normano/c5store).
