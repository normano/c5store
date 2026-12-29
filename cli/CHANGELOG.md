# Changelog
All notable changes to `c5_core` and `c5cli` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/x.y.z/).

Rolling a release turns what has accumulated under `[Unreleased]` into a version. Insert a `## [x.y.z] - YYYY-MM-DD` heading directly below `[Unreleased]`, move the sections that have entries down under that heading, and leave the empty section headings behind. `[Unreleased]` therefore always stays at the top with its full set of sections, ready for the next change, and version headings run newest first with every released version keeping an entry.

Between rolls, an entry goes under `[Unreleased]` in the section matching its change type: `Added` for new features, `Changed` for changes to existing behaviour, `Deprecated` for features about to go, `Removed` for features now gone, `Fixed` for bug fixes and `Security` for vulnerabilities. A section with no entries is left empty rather than deleted.

The two crates version independently, so a version heading names each crate and its version.

## [Unreleased]

### Added

### Changed

### Deprecated

### Removed

### Fixed

### Security

## [c5cli 1.4.0] - 2026-12-29

### Added
- c5cli: a committed `encrypt --reencrypt` ends with a note that the old ciphertext stays in git history and how to remove it.

### Fixed
- c5cli: `gen kp` writes the private key as `PREFIX.c5.pem`. It wrote `PREFIX.c5.key.pem`, which a c5store key folder files under `PREFIX.c5.key`, while `encrypt` records `PREFIX.c5`, so a secret made with a generated pair did not find its key.

## [c5_core 3.0.0 / c5cli 1.3.0] - 2026-12-22

### Added
- c5_core, c5cli: the `xwing` (X25519 beside ML-KEM-768), `mlkem768` and `mlkem1024` algorithms, from `ecies_pqc`.
- c5cli: `encrypt --reencrypt` moves a secret from one algorithm to another. `--old-algo` names the old one and `--algo` the new one. Both are optional.
- c5_core: `C5PublicKey`, `C5PrivateKey`, `load_public_key` and `load_private_key` for a key of any algorithm, `CryptoAlgorithm::name`, `from_name` and `ALL`.

### Changed
- c5cli: `gen kp` makes an `xwing` key pair by default. `--algo ecies_x25519` makes the previous kind.
- c5cli: `encrypt` takes the algorithm from the public key. `--algo` is checked against it.
- c5_core: `encrypt_data` and `decrypt_data` take a `C5PublicKey` and a `C5PrivateKey`. A key for another algorithm fails with `C5CoreError::AlgorithmMismatch`.
- c5_core: new variants on `CryptoAlgorithm` and `C5CoreError`.
- c5_core: `generate_c5_keypair` and `encrypt_data` take a rand_core 0.10 RNG (`impl Rng + CryptoRng`). This breaks callers passing a rand 0.9 RNG.
- c5_core: depends on rand 0.10, ecies_25519 0.3, base64 0.23 and sshkeys 0.4.
- c5cli: depends on c5_core 3 and rand 0.10.

### Fixed
- c5cli: `decrypt --algo` no longer warns of a mismatch when the algorithm is the one the secret records.

## [c5_core 2.0.0 / c5cli 1.2.0] - 2026-09-06

### Added
- c5cli reads and writes TOML and JSON as well as YAML, chosen by the file's extension.
- c5_core::Document, a configuration document edited in place: a write replaces one value and leaves comments, blank lines, key order and indentation as they were.
- c5_core::Value and Format, and parse_path moved here from c5cli.

### Changed
- c5cli no longer re-emits the document it writes to, which stripped every comment and reflowed the file.
- format_c5_secret_array returns Value and parse_c5_secret_array takes one, in place of yaml_rust2::Yaml.
- A YAML value written in flow style is refused by name rather than reflowed around.
- A path that names nothing says which segment it stopped at.
- A new key is quoted only where the format requires it.

### Removed
- c5_core::yaml_utils, which Document answers.
- serde_yaml and serde_yaml2, only ever used to re-emit a document.
