use crate::error::C5CoreError;
use crate::keys::{C5PrivateKey, C5PublicKey, CryptoAlgorithm};

use ecies_25519::EciesX25519;
use ecies_pqc::{Ecies, PublicKey, SecretKey, Suite};
use rand_core::{CryptoRng, Rng};

/// The associated data of every `ecies_pqc` secret. c5store's decryptors use the same bytes.
pub const SEALED_CONTEXT: &[u8] = b"c5encval";

/// Fails with `AlgorithmMismatch` when `public_key` is for another algorithm than `algo`.
pub fn encrypt_data(
  plaintext: &[u8],
  public_key: &C5PublicKey,
  algo: CryptoAlgorithm,
  rng: &mut (impl Rng + CryptoRng),
) -> Result<Vec<u8>, C5CoreError> {
  check_algorithm(public_key.algorithm(), algo)?;
  match public_key {
    C5PublicKey::EciesX25519(key) => Ok(EciesX25519::new().encrypt(key, plaintext, rng)?),
    C5PublicKey::XWing(key) => seal(key, plaintext, rng),
    C5PublicKey::MlKem768(key) => seal(key, plaintext, rng),
    C5PublicKey::MlKem1024(key) => seal(key, plaintext, rng),
  }
}

/// Fails with `AlgorithmMismatch` when `private_key` is for another algorithm than `algo`.
pub fn decrypt_data(
  ciphertext: &[u8],
  private_key: &C5PrivateKey,
  algo: CryptoAlgorithm,
) -> Result<Vec<u8>, C5CoreError> {
  check_algorithm(private_key.algorithm(), algo)?;
  match private_key {
    C5PrivateKey::EciesX25519(key) => Ok(EciesX25519::new().decrypt(key, ciphertext)?),
    C5PrivateKey::XWing(key) => open(key, ciphertext),
    C5PrivateKey::MlKem768(key) => open(key, ciphertext),
    C5PrivateKey::MlKem1024(key) => open(key, ciphertext),
  }
}

fn check_algorithm(key: CryptoAlgorithm, requested: CryptoAlgorithm) -> Result<(), C5CoreError> {
  if key != requested {
    return Err(C5CoreError::AlgorithmMismatch { key, requested });
  }
  Ok(())
}

fn seal<S: Suite>(
  key: &PublicKey<S>,
  plaintext: &[u8],
  rng: &mut (impl Rng + CryptoRng),
) -> Result<Vec<u8>, C5CoreError> {
  Ok(Ecies::<S>::new().encrypt_with_rng(key, plaintext, SEALED_CONTEXT, rng)?)
}

fn open<S: Suite>(key: &SecretKey<S>, ciphertext: &[u8]) -> Result<Vec<u8>, C5CoreError> {
  Ok(Ecies::<S>::new().decrypt(key, ciphertext, SEALED_CONTEXT)?.to_vec())
}
