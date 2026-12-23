use c5_core::{
  decrypt_data,
  encrypt_data,
  generate_c5_keypair,
  load_private_key,
  load_public_key,
  load_ecies_private_key,
  load_ecies_public_key,
  C5CoreError,
  CryptoAlgorithm,
  KeyPair,
  PemEncodedKey,
};
use c5_core::{EciesPublicKey, EciesStaticSecret};
use rand::rngs::StdRng;
use std::fs;
use std::path::Path;
use tempfile::NamedTempFile;

fn create_temp_pem_file(content: &str) -> NamedTempFile {
  use std::io::Write;
  let mut file = NamedTempFile::new().unwrap();
  file.write_all(content.as_bytes()).unwrap();
  file
}

#[test]
fn test_encrypt_decrypt_round_trip() -> Result<(), C5CoreError> {
  let mut rng_for_gen = rand::make_rng::<StdRng>();
  let key_pair: KeyPair = generate_c5_keypair(CryptoAlgorithm::EciesX25519, &mut rng_for_gen)?;

  let pub_key_file = create_temp_pem_file(&key_pair.public.0);
  let priv_key_file = create_temp_pem_file(&key_pair.private.0);

  let loaded_public_key: EciesPublicKey = load_ecies_public_key(pub_key_file.path())?;
  let loaded_private_key: EciesStaticSecret = load_ecies_private_key(priv_key_file.path())?;

  let original_plaintext = b"Hello, c5_core crypto!";

  let mut rng_for_encrypt = rand::make_rng::<StdRng>();
  let ciphertext = encrypt_data(
    original_plaintext,
    &loaded_public_key.into(),
    CryptoAlgorithm::EciesX25519,
    &mut rng_for_encrypt,
  )?;

  assert_ne!(original_plaintext.as_slice(), ciphertext.as_slice());

  let decrypted_plaintext = decrypt_data(&ciphertext, &loaded_private_key.into(), CryptoAlgorithm::EciesX25519)?;

  assert_eq!(original_plaintext.as_slice(), decrypted_plaintext.as_slice());

  Ok(())
}

#[test]
fn every_algorithm_round_trips_through_its_pem_files() -> Result<(), C5CoreError> {
  let mut rng = rand::make_rng::<StdRng>();
  for algo in CryptoAlgorithm::ALL {
    let pair = generate_c5_keypair(algo, &mut rng)?;
    let public = load_public_key(create_temp_pem_file(&pair.public.0).path())?;
    let private = load_private_key(create_temp_pem_file(&pair.private.0).path())?;
    assert_eq!((public.algorithm(), private.algorithm()), (algo, algo));

    let ciphertext = encrypt_data(b"s3cret", &public, algo, &mut rng)?;
    assert_eq!(decrypt_data(&ciphertext, &private, algo)?, b"s3cret");
  }
  Ok(())
}

#[test]
fn a_key_for_another_algorithm_is_refused() -> Result<(), C5CoreError> {
  let mut rng = rand::make_rng::<StdRng>();
  for key_algo in CryptoAlgorithm::ALL {
    let pair = generate_c5_keypair(key_algo, &mut rng)?;
    let public = load_public_key(create_temp_pem_file(&pair.public.0).path())?;
    let private = load_private_key(create_temp_pem_file(&pair.private.0).path())?;
    for algo in CryptoAlgorithm::ALL.into_iter().filter(|algo| *algo != key_algo) {
      assert!(matches!(
        encrypt_data(b"s3cret", &public, algo, &mut rng),
        Err(C5CoreError::AlgorithmMismatch { key, requested }) if key == key_algo && requested == algo
      ));
      assert!(matches!(
        decrypt_data(b"anything", &private, algo),
        Err(C5CoreError::AlgorithmMismatch { key, requested }) if key == key_algo && requested == algo
      ));
    }
  }
  Ok(())
}

#[test]
fn a_file_that_is_no_key_is_refused() {
  let file = create_temp_pem_file("-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n");
  assert!(load_public_key(file.path()).is_err());
  assert!(load_private_key(file.path()).is_err());
}

#[test]
fn an_algorithm_name_reads_back_as_itself() {
  for algo in CryptoAlgorithm::ALL {
    assert_eq!(CryptoAlgorithm::from_name(algo.name()), Some(algo));
  }
  assert_eq!(CryptoAlgorithm::from_name("rot13"), None);
}
