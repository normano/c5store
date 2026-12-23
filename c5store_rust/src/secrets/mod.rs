#[cfg(feature = "secrets")]
use std::collections::HashMap;
use base64::{engine::GeneralPurpose, Engine};
use ecies_25519::{EciesX25519, StaticSecret};
use ecies_pqc::{Ecies, MlKem768, MlKem1024, SecretKey, Suite, XWing};

pub mod systemd;

const BASE64_GENERAL: GeneralPurpose = base64::engine::general_purpose::STANDARD;

#[derive(Debug)]
pub enum SecretDescryptorError {
  EncryptionFailed,
  DecryptionFailed,
  DecodeFailed,
  BadKeyPubPriv,
}

pub trait SecretDecryptor: Sync + Send {
  fn decrypt(&self, encrypted_value: &Vec<u8>, key: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError>;
}

// Used for tests
pub struct Base64SecretDecryptor {}

impl SecretDecryptor for Base64SecretDecryptor {
  fn decrypt(&self, encrypted_value: &Vec<u8>, _key_bytes: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {
    
    let output_result = BASE64_GENERAL.decode(encrypted_value);

    if output_result.is_err() {
      return Err(SecretDescryptorError::DecodeFailed);
    }

    return Ok(output_result.unwrap());
  }
}

pub struct EciesX25519SecretDecryptor {
  _ecies25519: EciesX25519,
}

impl EciesX25519SecretDecryptor {
  pub fn new(ecies25519: EciesX25519) -> Self {

    return Self {
      _ecies25519: ecies25519,
    }
  }
}

impl Default for EciesX25519SecretDecryptor {
  fn default() -> Self {
    Self::new(EciesX25519::new())
  }
}

impl SecretDecryptor for EciesX25519SecretDecryptor {
  fn decrypt(&self, encrypted_value: &Vec<u8>, key_bytes: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {

    let decoded_value_result = BASE64_GENERAL.decode(&encrypted_value);

    if decoded_value_result.is_err() {
      return Err(SecretDescryptorError::DecodeFailed);
    }

    let decoded_value = decoded_value_result.unwrap();

    let key_32bytes: [u8; 32] = key_bytes.as_slice().try_into().map_err(|_| SecretDescryptorError::BadKeyPubPriv)?;
    let key = StaticSecret::from(key_32bytes);

    match self._ecies25519.decrypt(&key, &decoded_value) {
      Ok(value) => {

        return Ok(value);
      },
      Err(ecies_25519::Error::EncryptionFailed) => {

        return Err(SecretDescryptorError::EncryptionFailed);
      },
      Err(ecies_25519::Error::DecryptionFailed | ecies_25519::Error::DecryptionFailedCiphertextShort) => {

        return Err(SecretDescryptorError::DecryptionFailed);
      },
      Err(ecies_25519::Error::InvalidPublicKeyBytes) => {

        return Err(SecretDescryptorError::BadKeyPubPriv);
      },
    }
  }
}

/// The associated data of every `xwing`, `mlkem768` and `mlkem1024` secret. c5cli seals with the same bytes.
pub const SEALED_CONTEXT: &[u8] = b"c5encval";

/// Opens an `xwing` secret: X25519 beside ML-KEM-768. The key is its 32-byte seed or its PEM text.
#[derive(Debug, Default, Clone, Copy)]
pub struct XWingSecretDecryptor;

/// Opens an `mlkem768` secret. The key is its 64-byte seed or its PEM text.
#[derive(Debug, Default, Clone, Copy)]
pub struct MlKem768SecretDecryptor;

/// Opens an `mlkem1024` secret. The key is its 64-byte seed or its PEM text.
#[derive(Debug, Default, Clone, Copy)]
pub struct MlKem1024SecretDecryptor;

impl SecretDecryptor for XWingSecretDecryptor {
  fn decrypt(&self, encrypted_value: &Vec<u8>, key: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {
    open::<XWing>(encrypted_value, key)
  }
}

impl SecretDecryptor for MlKem768SecretDecryptor {
  fn decrypt(&self, encrypted_value: &Vec<u8>, key: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {
    open::<MlKem768>(encrypted_value, key)
  }
}

impl SecretDecryptor for MlKem1024SecretDecryptor {
  fn decrypt(&self, encrypted_value: &Vec<u8>, key: &Vec<u8>) -> Result<Vec<u8>, SecretDescryptorError> {
    open::<MlKem1024>(encrypted_value, key)
  }
}

fn open<S: Suite>(encrypted_value: &[u8], key: &[u8]) -> Result<Vec<u8>, SecretDescryptorError> {
  let ciphertext = BASE64_GENERAL.decode(encrypted_value).map_err(|_| SecretDescryptorError::DecodeFailed)?;
  let secret = match std::str::from_utf8(key) {
    Ok(pem) if pem.contains("-----BEGIN ") => SecretKey::<S>::from_pem(pem),
    _ => SecretKey::<S>::from_bytes(key),
  }
  .map_err(|_| SecretDescryptorError::BadKeyPubPriv)?;
  match Ecies::<S>::new().decrypt(&secret, &ciphertext, SEALED_CONTEXT) {
    Ok(plaintext) => Ok(plaintext.to_vec()),
    Err(_) => Err(SecretDescryptorError::DecryptionFailed),
  }
}

/// The raw key bytes of a private key file: X25519, X-Wing or ML-KEM.
pub(crate) fn parse_key_file(key: &[u8]) -> Result<Vec<u8>, String> {
  let not_x25519 = match ecies_25519::parse_private_key(key) {
    Ok(parsed) => return Ok(parsed.to_bytes().to_vec()),
    Err(e) => e.to_string(),
  };
  let Ok(pem) = std::str::from_utf8(key) else {
    return Err(not_x25519);
  };
  for attempt in [seed::<XWing>(pem), seed::<MlKem768>(pem), seed::<MlKem1024>(pem)] {
    match attempt {
      // How a suite refuses another suite's key.
      Err(ecies_pqc::Error::InvalidKeyEncoding) => {}
      settled => return settled.map_err(|e| e.to_string()),
    }
  }
  Err(not_x25519)
}

fn seed<S: Suite>(pem: &str) -> Result<Vec<u8>, ecies_pqc::Error> {
  Ok(SecretKey::<S>::from_pem(pem)?.as_bytes().to_vec())
}

pub struct SecretKeyStore {
  _secret_decryptors: HashMap<String, Box<dyn SecretDecryptor>>,
  _keys: HashMap<String, Vec<u8>>,
}

impl SecretKeyStore {

  pub fn new() -> Self {

    let secret_decryptors = HashMap::new();
    let keys = HashMap:: new();

    return SecretKeyStore {
      _secret_decryptors: secret_decryptors,
      _keys: keys,
    };
  }

  pub fn get_decryptor(&self, name: &str) -> Option<&Box<dyn SecretDecryptor>> {
    return self._secret_decryptors.get(name);
  }

  pub fn set_decryptor(&mut self, name: &str, decryptor: Box<dyn SecretDecryptor>) {
    self._secret_decryptors.insert(name.to_string(), decryptor);
  }

  pub fn get_key(&self, name: &str) -> Option<&Vec<u8>> {
    return self._keys.get(name);
  }

  pub fn set_key(&mut self, name: &str, key: Vec<u8>) {
    self._keys.insert(name.to_string(), key);
  }
}