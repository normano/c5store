pub mod encrypt;
pub mod decrypt;
pub mod generate;

use c5_core::{C5CoreError, C5SecretValueParts, CryptoAlgorithm};

use crate::CliCryptoAlgorithm;

/// The algorithm to open a secret with: the one asked for or else the one the secret records.
fn secret_algorithm(
  requested: Option<CliCryptoAlgorithm>,
  secret: &C5SecretValueParts,
) -> Result<CryptoAlgorithm, C5CoreError> {
  let Some(requested) = requested.map(CryptoAlgorithm::from) else {
    return CryptoAlgorithm::from_name(&secret.algo_str).ok_or_else(|| {
      C5CoreError::UnsupportedAlgorithm(format!(
        "Algorithm '{}' found in secret is not supported for decryption.",
        secret.algo_str
      ))
    });
  };
  if requested.name() != secret.algo_str {
    println!(
      "[Warning] CLI specified algorithm ('{}') mismatches algorithm in secret ('{}'). Using CLI override.",
      requested, secret.algo_str
    );
  }
  Ok(requested)
}
