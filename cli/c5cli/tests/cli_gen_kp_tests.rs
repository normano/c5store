use assert_cmd::prelude::*;
use predicates::prelude::*;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn c5cli_cmd() -> Command {
  Command::cargo_bin(env!("CARGO_PKG_NAME")).unwrap()
  // CARGO_PKG_NAME will be "c5cli" if running tests from within the c5cli crate
}

#[test]
fn test_gen_kp_default_no_args() -> Result<(), Box<dyn std::error::Error>> {
  let temp_dir = tempdir()?;
  let output_dir = temp_dir.path();

  let mut cmd = c5cli_cmd();
  cmd.current_dir(output_dir);
  cmd.arg("gen").arg("kp");

  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains(
      "Generating c5store key pair with prefix 'c5key'",
    ))
    .stdout(predicate::str::contains("Public key saved to:").and(predicate::str::contains("c5key.c5.pub.pem")))
    .stdout(predicate::str::contains("Private key saved to:").and(predicate::str::contains("c5key.c5.pem")))
    .stdout(predicate::str::contains("c5store key pair generated successfully."));

  assert!(output_dir.join("c5key.c5.pub.pem").exists());
  assert!(output_dir.join("c5key.c5.pem").exists());

  Ok(())
}

#[test]
fn test_gen_kp_with_prefix_and_output_dir() -> Result<(), Box<dyn std::error::Error>> {
  let base_temp_dir = tempdir()?;
  let specific_output_dir = base_temp_dir.path().join("custom_keys");

  let mut cmd = c5cli_cmd();
  // We don't need to cmd.current_dir() if --output-dir is absolute or relative to where cmd is run
  cmd
    .arg("gen")
    .arg("kp")
    .arg("my_service_key") // Positional prefix
    .arg("--output-dir")
    .arg(specific_output_dir.as_os_str());

  cmd
    .assert()
    .success()
    .stdout(predicate::str::contains(
      "Generating c5store key pair with prefix 'my_service_key'",
    ))
    .stdout(predicate::str::contains("my_service_key.c5.pub.pem"))
    .stdout(predicate::str::contains("my_service_key.c5.pem"));

  assert!(specific_output_dir.join("my_service_key.c5.pub.pem").exists());
  assert!(specific_output_dir.join("my_service_key.c5.pem").exists());

  Ok(())
}

#[test]
fn test_gen_kp_with_algo() -> Result<(), Box<dyn std::error::Error>> {
  let temp_dir = tempdir()?;
  let output_dir = temp_dir.path();

  let mut cmd = c5cli_cmd();
  cmd.current_dir(output_dir);
  cmd
    .arg("gen")
    .arg("kp")
    .arg("algo_test_key")
    .arg("--algo")
    .arg("ecies_x25519");

  cmd.assert().success();
  assert!(output_dir.join("algo_test_key.c5.pub.pem").exists());
  assert!(output_dir.join("algo_test_key.c5.pem").exists());
  Ok(())
}

#[test]
fn test_gen_kp_force_overwrite() -> Result<(), Box<dyn std::error::Error>> {
  let temp_dir = tempdir()?;
  let output_dir = temp_dir.path();

  fs::write(output_dir.join("overwrite_key.c5.pub.pem"), "old pub data")?;
  fs::write(output_dir.join("overwrite_key.c5.pem"), "old priv data")?;

  let mut cmd = c5cli_cmd();
  cmd.current_dir(output_dir);
  cmd.arg("gen").arg("kp").arg("overwrite_key").arg("-y"); // --force flag

  cmd.assert().success();

  // Check content is new (hard to check exact PEM content without parsing,
  // but we can check it's not the old dummy data)
  let pub_content = fs::read_to_string(output_dir.join("overwrite_key.c5.pub.pem"))?;
  assert_ne!(pub_content, "old pub data");
  assert!(pub_content.contains("-----BEGIN PUBLIC KEY-----"));

  let priv_content = fs::read_to_string(output_dir.join("overwrite_key.c5.pem"))?;
  assert_ne!(priv_content, "old priv data");
  assert!(priv_content.contains("-----BEGIN PRIVATE KEY-----"));

  Ok(())
}

#[test]
fn test_gen_kp_no_overwrite_error() -> Result<(), Box<dyn std::error::Error>> {
  let temp_dir = tempdir()?;
  let output_dir = temp_dir.path();

  let pub_key_path = output_dir.join("no_overwrite.c5.pub.pem");
  fs::write(&pub_key_path, "old pub data")?;

  let mut cmd = c5cli_cmd();
  cmd.current_dir(output_dir);
  cmd.arg("gen").arg("kp").arg("no_overwrite"); // No --force flag

  cmd
    .assert()
    .failure()
    .stderr(predicate::str::contains("File already exists").and(predicate::str::contains("no_overwrite.c5.pub.pem")));

  // Ensure the old file was not modified
  let pub_content = fs::read_to_string(&pub_key_path)?;
  assert_eq!(pub_content, "old pub data");

  Ok(())
}

#[test]
fn test_gen_kp_invalid_output_dir() -> Result<(), Box<dyn std::error::Error>> {
  let mut cmd = c5cli_cmd();
  // Let's test trying to write into a file as if it were a directory.
  let temp_file = tempfile::NamedTempFile::new()?;
  let file_as_dir_path = temp_file.path().to_path_buf(); // Path to an existing file

  cmd
    .arg("gen")
    .arg("kp")
    .arg("key_in_file_dir")
    .arg("--output-dir")
    .arg(file_as_dir_path.join("sub")); // Try to create "sub" inside a file

  cmd.assert().failure().stderr(predicate::str::contains("I/O error"));

  Ok(())
}

/// A c5store key folder files a key under its file name without the last extension.
fn name_a_key_folder_gives(file: &Path) -> String {
  file.file_stem().unwrap().to_str().unwrap().to_string()
}

#[test]
fn a_generated_private_key_file_carries_the_key_name_encrypt_records() -> Result<(), Box<dyn std::error::Error>> {
  let temp_dir = tempdir()?;
  let dir = temp_dir.path();

  c5cli_cmd().current_dir(dir).arg("gen").arg("kp").arg("my_app").assert().success();

  fs::write(dir.join("app.yaml"), "")?;
  c5cli_cmd()
    .arg("encrypt")
    .arg("app.yaml")
    .arg("my_app.c5.pub.pem")
    .arg("database.password")
    .arg("-v")
    .arg("s3cret")
    .arg("--config-root-dir")
    .arg(dir)
    .arg("--public-key-dir")
    .arg(dir)
    .arg("--commit")
    .assert()
    .success();

  let config = fs::read_to_string(dir.join("app.yaml"))?;
  let document = c5_core::Document::parse(config, c5_core::Format::Yaml)?;
  let holder = document.get(&c5_core::parse_path("database.password")?)?.expect("the secret was written");
  let recorded = c5_core::parse_c5_secret_array(holder.get(".c5encval").expect("the secret array"))?.key_name;

  let private_keys: Vec<_> = fs::read_dir(dir)?
    .map(|entry| entry.unwrap().path())
    .filter(|path| path.extension().is_some_and(|e| e == "pem") && !path.to_str().unwrap().ends_with(".pub.pem"))
    .collect();
  assert_eq!(private_keys.len(), 1, "{private_keys:?}");
  assert_eq!(name_a_key_folder_gives(&private_keys[0]), recorded);
  assert!(fs::read_to_string(&private_keys[0])?.starts_with("-----BEGIN PRIVATE KEY-----"));

  Ok(())
}
