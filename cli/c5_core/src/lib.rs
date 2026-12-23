pub mod error;
pub mod crypto_ops;
pub mod keys;
pub mod io_utils;
pub mod secrets_format;
pub mod document;
pub mod path;
pub mod value;

pub use ecies_25519::{PublicKey as EciesPublicKey, StaticSecret as EciesStaticSecret};
pub use error::C5CoreError;
pub use crypto_ops::{encrypt_data, decrypt_data, SEALED_CONTEXT};
pub use keys::{
  generate_c5_keypair, generate_ssh_keypair, load_ecies_public_key, load_ecies_private_key,
  load_private_key, load_public_key, C5PrivateKey, C5PublicKey, CryptoAlgorithm,
  KeyPair, PemEncodedKey, SshKeyAlgorithm, SshKeyPair,
};
pub use io_utils::{
  base64_string_to_bytes, bytes_to_base64_string, read_file_to_bytes, read_file_to_string,
  write_bytes_to_file, write_string_to_file,
};
pub use document::{Document, Format};
pub use path::{parse_path, PathSegment};
pub use value::Value;
pub use secrets_format::{C5SecretValueParts, format_c5_secret_array, parse_c5_secret_array};