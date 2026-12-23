#![cfg(feature = "secrets")]

use crate::{SecretOptions, error::ConfigError, secrets::SecretKeyStore};

use serde::{Deserialize, Serialize};
#[cfg(feature = "secrets_systemd")]
use std::{env, fs, path::PathBuf};

#[cfg(feature = "secrets_systemd")]
use ecies_25519::parse_private_key;

/// Defines the expected format of a key provided by a Systemd credential.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum KeyFormat {
  /// The credential is raw binary data and should be used as-is. This is the default.
  Raw,
  /// The credential is a PEM-encoded X25519 private key that requires parsing.
  PemX25519,
  /// The credential is a PEM-encoded X25519, X-Wing or ML-KEM private key that requires parsing.
  Pem,
}

impl Default for KeyFormat {
  fn default() -> Self {
    KeyFormat::Raw
  }
}

/// Holds the configuration for loading a single credential managed by systemd.
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SystemdCredential {
  /// The name of the credential file as configured in `LoadCredential=`.
  /// Example: "c5store.private.key"
  pub credential_name: String,

  /// The logical name this key will be known by within c5store.
  /// This is the name you will reference as the 'key_name' in your YAML files.
  /// Example: "my_master_key"
  pub ref_key_name: String,

  /// The format of the key material in the credential file. Defaults to `Raw`.
  #[serde(default)]
  pub format: KeyFormat,
}

#[cfg(feature = "secrets_systemd")]
pub(crate) fn load_systemd_credentials(
  options: &SecretOptions,
  secret_key_store: &mut SecretKeyStore,
) -> Result<(), ConfigError> {
  let required = &options.load_credentials_from_systemd;
  let optional = &options.load_optional_credentials_from_systemd;
  if required.is_empty() && optional.is_empty() {
    return Ok(());
  }

  let Ok(cred_dir) = env::var("CREDENTIALS_DIRECTORY") else {
    if !required.is_empty() {
      log::warn!(
        "Configuration requests systemd credentials, but CREDENTIALS_DIRECTORY is not set. Ensure the service unit uses the LoadCredential= directive. Skipping."
      );
    }
    return Ok(());
  };
  let base_cred_path = PathBuf::from(cred_dir);

  for cred_config in required {
    let credential_path = base_cred_path.join(&cred_config.credential_name);
    let key_bytes = fs::read(&credential_path).map_err(|e| ConfigError::IoError {
      path: credential_path.clone(),
      source: e,
    })?;
    load_credential(cred_config, &credential_path, key_bytes, secret_key_store)?;
  }

  for cred_config in optional {
    let credential_path = base_cred_path.join(&cred_config.credential_name);
    match fs::read(&credential_path) {
      Ok(key_bytes) => load_credential(cred_config, &credential_path, key_bytes, secret_key_store)?,
      Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
        log::debug!(
          "[Secrets] Optional systemd credential '{}' is not there. Skipping.",
          cred_config.credential_name
        );
      }
      Err(e) => {
        return Err(ConfigError::IoError {
          path: credential_path,
          source: e,
        });
      }
    }
  }

  Ok(())
}

#[cfg(feature = "secrets_systemd")]
fn load_credential(
  cred_config: &SystemdCredential,
  credential_path: &std::path::Path,
  mut key_bytes: Vec<u8>,
  secret_key_store: &mut SecretKeyStore,
) -> Result<(), ConfigError> {
  match &cred_config.format {
    KeyFormat::Raw => {}
    KeyFormat::Pem => {
      key_bytes = super::parse_key_file(&key_bytes).map_err(|e| {
        ConfigError::Message(format!(
          "Failed to parse PEM credential '{}' from systemd path {:?}: {}",
          cred_config.credential_name, credential_path, e
        ))
      })?;
    }
    KeyFormat::PemX25519 => match parse_private_key(&key_bytes) {
      Ok(parsed_key) => {
        key_bytes = parsed_key.to_bytes().to_vec();
      }
      Err(e) => {
        return Err(ConfigError::Message(format!(
          "Failed to parse PEM credential '{}' from systemd path {:?}: {}",
          cred_config.credential_name, credential_path, e
        )));
      }
    },
  }

  log::info!(
    "[Secrets] Loaded systemd credential '{}' as key '{}' (format: {:?})",
    cred_config.credential_name,
    cred_config.ref_key_name,
    cred_config.format
  );
  secret_key_store.set_key(&cred_config.ref_key_name, key_bytes);
  Ok(())
}

// This function does nothing but ensures the code in `lib.rs` always compiles.
#[cfg(not(feature = "secrets_systemd"))]
pub(crate) fn load_systemd_credentials(
  _options: &SecretOptions,
  _secret_key_store: &mut SecretKeyStore,
) -> Result<(), ConfigError> {
  Ok(())
}
