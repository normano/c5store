# c5cli - Command Line Interface for c5store Secret Management

`c5cli` is a command-line tool for managing secrets within YAML, TOML and JSON configuration files, designed to work with the [c5store](https://github.com/normano/c5store) configuration library's secret format. It allows you to encrypt, decrypt, and generate cryptographic keys for securing sensitive data.

This tool leverages the `c5_core` library for its underlying cryptographic and document editing capabilities. A file is edited in place: comments, blank lines, key order and the file's own indentation all survive.

## Features

*   **Encrypt:**
    *   Encrypt string values or the content of files.
    *   Store encrypted secrets as `.c5encval` arrays, in YAML, TOML or JSON.
    *   Re-encrypt existing secrets with new keys, including keys for another algorithm.
    *   Dry-run mode to preview changes.
*   **Decrypt:**
    *   Decrypt secrets stored in the c5store format, from any of those files.
    *   Output decrypted content to a file or stdout.
*   **Generate Keys:**
    *   Generate X-Wing, ML-KEM and ECIES X25519 key pairs (PEM format) for use with c5store secrets.
    *   Generate Ed25519 SSH key pairs (private key in PKCS#8 PEM, public key in OpenSSH format).

## Installation

### Prerequisites

*   Rust programming language and Cargo (Rust's package manager). Install from [rustup.rs](https://rustup.rs/).

### Building from Source

1.  Clone this repository (or the parent repository containing `c5cli`):
    ```bash
    git clone <repository_url>
    cd <repository_name>/cli
    ```
2.  Build the `c5cli` tool:
    ```bash
    cargo build --release -p c5cli
    ```
3.  The executable will be located at `target/release/c5cli`. You can copy this to a directory in your `PATH`, e.g., `/usr/local/bin`.

    ```bash
    # Example:
    # cp target/release/c5cli /usr/local/bin/
    ```

## Usage

`c5cli` provides several subcommands: `encrypt`, `decrypt`, and `gen`.

```
c5cli <COMMAND> --help
```

### General Options

*   `--config-root-dir <PATH>`: Root directory for configuration files (default: `config`).
*   `--public-key-dir <PATH>`: Directory for public keys (for `encrypt`, default: `config/public_keys`).
*   `--private-key-dir <PATH>`: Directory for private keys (for `decrypt`, default: `config/private_keys`).
*   `--secret-segment <SEGMENT>`: The key the secret array is stored under (default: `.c5encval`).

### 1. Generating Key Pairs (`gen`)

#### Generate c5store Key Pair

Used for encrypting and decrypting c5store secrets.

```bash
c5cli gen kp [OPTIONS] [OUTPUT_NAME_PREFIX]
```

*   `[OUTPUT_NAME_PREFIX]`: Prefix for the output key files (default: `c5key`).
    *   Public key: `<prefix>.c5.pub.pem`
    *   Private key: `<prefix>.c5.pem`
    *   A c5store key folder files the private key under `<prefix>.c5`, the key name `encrypt` records from the public key's file name. Keep the file's name when you put it there.
*   `--algo <ALGORITHM>`: Cryptographic algorithm (default: `xwing`).
    *   `xwing`: post-quantum hybrid, X25519 beside ML-KEM-768.
    *   `mlkem768`, `mlkem1024`: ML-KEM alone, for a policy that requires it.
    *   `ecies_x25519`: X25519 alone. The only one a c5store without the `xwing` decryptor opens.
*   `-d, --output-dir <PATH>`: Directory to save the keys (default: current directory).
*   `-y, --force`: Overwrite existing key files.

**Example:**

```bash
# Generate keys in the current directory with default prefix "c5key"
c5cli gen kp

# Generate keys for "my_service" in the "keys/" directory
mkdir -p keys
c5cli gen kp my_service --output-dir keys
```

#### Generate SSH Ed25519 Key Pair

```bash
c5cli gen ssh [OPTIONS] [OUTPUT_NAME_PREFIX]
```

*   `[OUTPUT_NAME_PREFIX]`: Prefix for the output key files (default: `id_ed25519`).
    *   Private key: `<prefix>`
    *   Public key: `<prefix>.pub`
*   `--algo <ALGORITHM>`: SSH key algorithm (default: `ed25519`).
*   `-d, --output-dir <PATH>`: Directory to save the keys (default: current directory).
*   `-C, --comment <COMMENT>`: Add a comment to the public key.
*   `--no-save-private-key`: Print public key to stdout and do not save the private key.
*   `-y, --force`: Overwrite existing key files.

**Example:**

```bash
# Generate SSH keys in "./ssh_keys" with a comment
mkdir -p ssh_keys
c5cli gen ssh my_ssh_key --output-dir ssh_keys -C "user@example.com"
```

### 2. Encrypting Secrets (`encrypt`)

Encrypts a value or file content and prepares it for inclusion in a configuration file. By default, it performs a dry run. Use `--commit` to write changes.

```bash
c5cli encrypt [OPTIONS] <CONFIG_FILE_NAME> <PUBLIC_KEY_FILE_NAME> <KEY_PATH>
```

*   `<CONFIG_FILE_NAME>`: Name of the config file (e.g., `app.yaml`, `app.toml`, `app.json`). The format is chosen by the extension, and anything else is read as YAML. Searched in `--config-root-dir`.
*   `<PUBLIC_KEY_FILE_NAME>`: Name of the public key PEM file (e.g., `service_a.c5.pub.pem`). Searched in `--public-key-dir`.
*   `<KEY_PATH>`: Dot-separated path within the document where the secret should be stored (e.g., `database.password`).

**Input Options (choose one):**

*   `-v, --value <PLAINTEXT_VALUE>`: The string value to encrypt.
*   `-f, --file <INPUT_FILE_PATH>`: Path to a file whose content will be encrypted.
    *   `--encoding <ENCODING>`: Encoding of the input file if it's text (default: `utf8`). For binary files, encoding is usually ignored.
*   `--reencrypt`: Re-encrypt an existing secret at `<KEY_PATH>`. Requires `--old-private-key-file`.
    *   `--old-private-key-file <OLD_PRIVATE_KEY_FILE>`: Path to the old private key needed to decrypt the existing secret.
    *   `--old-algo <ALGO>`: Algorithm of the existing secret. Taken from the secret when left out.
*   `--algo <ALGO>`: Algorithm to encrypt with. Taken from the public key when left out. A key for another algorithm is refused.

**Output Options:**

*   `--commit`: Actually write the changes to the `<CONFIG_FILE_NAME>` or `--output-file`.
*   `--output-file <OUTPUT_FILE_PATH>`: (Requires `--commit`) Write the modified document to a different file instead of in-place.

**Example: Encrypting a password (dry run)**

```bash
# Assuming config/app.yaml and config/public_keys/my_service.c5.pub.pem exist
c5cli encrypt app.yaml my_service.c5.pub.pem api.credentials.token -v "s3cr3tV@lu3"
```

**Example: Encrypting a file and committing to a new output file**

```bash
echo "sensitive file content" > /tmp/secret.txt
c5cli encrypt base_config.yaml service_key.c5.pub.pem certs.private_content \
    -f /tmp/secret.txt \
    --commit \
    --output-file config/production.yaml
```

**Example: Moving a secret from X25519 to X-Wing**

```bash
c5cli gen kp my_service_v2 --output-dir config/public_keys
c5cli encrypt app.yaml my_service_v2.c5.pub.pem api.credentials.token \
    --reencrypt \
    --old-private-key-file config/private_keys/my_service.c5.pem \
    --commit
```

A committed re-encrypt ends with a note: the old ciphertext stays in the file's git history, where the old key still opens it. Rewrite that history, expire the reflog, run `git gc --prune=now` in every copy you control and force-push. A copy made before that still holds it, so change the secret's value if it has to outlast the old key.

Add `--old-algo ecies_x25519 --algo xwing` to have both algorithms checked. The value encrypted with the old key stays readable in the file's history to anyone who breaks that key, so change the secret itself when that matters.

### 3. Decrypting Secrets (`decrypt`)

Decrypts a secret from a configuration file.

```bash
c5cli decrypt [OPTIONS] <CONFIG_FILE_NAME> <KEY_PATH> <PRIVATE_KEY_FILE_NAME> [OUTPUT_FILE_PATH]
```

*   `<CONFIG_FILE_NAME>`: Name of the config file.
*   `<KEY_PATH>`: Dot-separated path within the document where the secret is stored.
*   `<PRIVATE_KEY_FILE_NAME>`: Name of the private key PEM file.
*   `[OUTPUT_FILE_PATH]`: Path to save the decrypted content. Required unless `--to-stdout` is used.

**Output Options:**

*   `--to-stdout`: Print decrypted content to standard output instead of a file.
*   `-y, --force`: (Requires `OUTPUT_FILE_PATH`) Overwrite the output file if it exists.
*   `--output-encoding <ENCODING>`: When using `--to-stdout`, attempt to interpret decrypted bytes using this encoding (default: `utf8`). If not valid UTF-8, raw bytes may be hinted.

**Example: Decrypting a token to stdout**

```bash
# Assuming config/app.yaml and config/private_keys/my_service.c5.pem exist
c5cli decrypt app.yaml api.credentials.token my_service.c5.pem --to-stdout
```

**Example: Decrypting a secret to a file**

```bash
c5cli decrypt app.yaml certs.private_content service_key.c5.pem /tmp/decrypted_cert.txt -y
```

## Configuration Secret Format

`c5cli` (and `c5store`) expect a secret to be an array of three strings under a key of its own (default `.c5encval`): the algorithm, the key name derived from the public key's filename, and the base64 ciphertext.

```yaml
some_service:
  api_key:
    ".c5encval":
      - ecies_x25519
      - my_key_name
      - Base64EncodedCiphertextGoesHere=
```

```toml
[some_service]
api_key = { ".c5encval" = ["ecies_x25519", "my_key_name", "Base64EncodedCiphertextGoesHere="] }
```

```json
{
  "some_service": {
    "api_key": {
      ".c5encval": ["ecies_x25519", "my_key_name", "Base64EncodedCiphertextGoesHere="]
    }
  }
}
```

## What a write will refuse

*   A YAML value written in flow style, `key: {a: 1}`, has no lines of its own to replace. `c5cli` names it and stops rather than reflowing the file; rewrite it as a block first.
*   A query matching more than one object, since a write has to know which object it is changing.
*   An index or a query naming something the file does not already hold, since neither can be created.

## Development

(Instructions for developers contributing to `c5cli`)

1.  Ensure Rust is installed.
2.  Navigate to the `cli` directory within the project.
3.  Run tests:
    ```bash
    cargo test -p c5cli
    cargo test -p c5_core
    ```
4.  Build debug version:
    ```bash
    cargo build -p c5cli
    ```
    Executable: `target/debug/c5cli`

## License

This project is licensed under the Mozilla Public License Version 2.0 (MPL-2.0).