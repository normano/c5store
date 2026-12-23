use assert_cmd::prelude::*;
use predicates::prelude::*;
use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::{TempDir, tempdir};

const ALGORITHMS: [&str; 4] = ["ecies_x25519", "xwing", "mlkem768", "mlkem1024"];

fn c5cli_cmd() -> Command {
  Command::cargo_bin(env!("CARGO_PKG_NAME")).unwrap()
}

fn gen_keys(dir: &Path, prefix: &str, algo: &str) {
  c5cli_cmd()
    .current_dir(dir)
    .args(["gen", "kp", prefix, "--algo", algo])
    .assert()
    .success();
}

fn workspace() -> TempDir {
  let dir = tempdir().unwrap();
  for algo in ALGORITHMS {
    gen_keys(dir.path(), algo, algo);
  }
  dir
}

fn encrypt(dir: &Path, key: &str) -> Command {
  let mut cmd = c5cli_cmd();
  cmd
    .current_dir(dir)
    .args(["encrypt", "app.yaml"])
    .arg(format!("{key}.c5.pub.pem"))
    .args(["db.password", "--config-root-dir", ".", "--public-key-dir", ".", "--commit"]);
  cmd
}

fn reencrypt(dir: &Path, from: &str, to: &str) -> Command {
  let mut cmd = encrypt(dir, to);
  cmd
    .args(["--reencrypt", "--old-private-key-file"])
    .arg(format!("{from}.c5.pem"));
  cmd
}

fn decrypt(dir: &Path, key: &str) -> Command {
  let mut cmd = c5cli_cmd();
  cmd
    .current_dir(dir)
    .args(["decrypt", "app.yaml", "db.password"])
    .arg(format!("{key}.c5.pem"))
    .args(["--config-root-dir", ".", "--private-key-dir", ".", "--to-stdout"]);
  cmd
}

fn recorded_algorithm(dir: &Path) -> String {
  let text = fs::read_to_string(dir.join("app.yaml")).unwrap();
  let document = c5_core::Document::parse(text, c5_core::Format::Yaml).unwrap();
  let holder = document.get(&c5_core::parse_path("db.password").unwrap()).unwrap().unwrap();
  c5_core::parse_c5_secret_array(holder.get(".c5encval").unwrap()).unwrap().algo_str
}

#[test]
fn a_new_key_pair_is_xwing_by_default() {
  let dir = tempdir().unwrap();
  c5cli_cmd().current_dir(dir.path()).args(["gen", "kp", "fresh"]).assert().success();

  encrypt(dir.path(), "fresh").args(["-v", "s3cret"]).assert().success();

  assert_eq!(recorded_algorithm(dir.path()), "xwing");
}

#[test]
fn a_secret_takes_the_algorithm_of_its_key_and_decrypts() {
  for algo in ALGORITHMS {
    let dir = workspace();
    encrypt(dir.path(), algo).args(["-v", "s3cret"]).assert().success();

    assert_eq!(recorded_algorithm(dir.path()), algo);
    decrypt(dir.path(), algo).assert().success().stdout(predicate::str::ends_with("s3cret"));
  }
}

#[test]
fn reencrypt_moves_a_secret_between_any_two_algorithms() {
  let dir = workspace();
  for from in ALGORITHMS {
    for to in ALGORITHMS {
      encrypt(dir.path(), from).args(["-v", "s3cret"]).assert().success();
      reencrypt(dir.path(), from, to).assert().success();

      assert_eq!(recorded_algorithm(dir.path()), to, "{from} to {to}");
      decrypt(dir.path(), to).assert().success().stdout(predicate::str::ends_with("s3cret"));
    }
  }
}

#[test]
fn reencrypt_accepts_both_algorithms_as_flags() {
  let dir = workspace();
  encrypt(dir.path(), "ecies_x25519").args(["-v", "s3cret"]).assert().success();

  reencrypt(dir.path(), "ecies_x25519", "xwing")
    .args(["--old-algo", "ecies_x25519", "--algo", "xwing"])
    .assert()
    .success();

  assert_eq!(recorded_algorithm(dir.path()), "xwing");
}

#[test]
fn an_algorithm_flag_that_does_not_match_the_key_changes_nothing() {
  let dir = workspace();
  encrypt(dir.path(), "ecies_x25519").args(["-v", "s3cret"]).assert().success();
  let before = fs::read_to_string(dir.path().join("app.yaml")).unwrap();

  let refused = predicate::str::contains("xwing").and(predicate::str::contains("mlkem768"));
  reencrypt(dir.path(), "ecies_x25519", "xwing")
    .args(["--algo", "mlkem768"])
    .assert()
    .failure()
    .stderr(refused);

  let refused = predicate::str::contains("ecies_x25519").and(predicate::str::contains("mlkem1024"));
  reencrypt(dir.path(), "ecies_x25519", "xwing")
    .args(["--old-algo", "mlkem1024"])
    .assert()
    .failure()
    .stderr(refused);

  assert_eq!(fs::read_to_string(dir.path().join("app.yaml")).unwrap(), before);
}

#[test]
fn old_algo_is_refused_without_reencrypt() {
  let dir = workspace();
  encrypt(dir.path(), "xwing")
    .args(["-v", "s3cret", "--old-algo", "xwing"])
    .assert()
    .failure()
    .stderr(predicate::str::contains("--reencrypt"));
}

#[test]
fn decrypt_with_the_secrets_own_algorithm_flag_does_not_warn() {
  for algo in ALGORITHMS {
    let dir = workspace();
    encrypt(dir.path(), algo).args(["-v", "s3cret"]).assert().success();
    decrypt(dir.path(), algo)
      .args(["--algo", algo])
      .assert()
      .success()
      .stdout(predicate::str::contains("mismatches").not());
  }
}

#[test]
fn decrypt_names_the_algorithms_when_the_key_is_for_another() {
  let dir = workspace();
  encrypt(dir.path(), "xwing").args(["-v", "s3cret"]).assert().success();
  decrypt(dir.path(), "ecies_x25519")
    .assert()
    .failure()
    .stderr(predicate::str::contains("xwing").and(predicate::str::contains("ecies_x25519")));
}

#[test]
fn a_committed_reencrypt_says_the_old_ciphertext_stays_in_git_history() {
  let dir = workspace();
  encrypt(dir.path(), "ecies_x25519").args(["-v", "s3cret"]).assert().success().stdout(predicate::str::contains("git history").not());

  reencrypt(dir.path(), "ecies_x25519", "xwing")
    .assert()
    .success()
    .stdout(predicate::str::contains("old ciphertext is still in this file's git history"))
    .stdout(predicate::str::contains("git gc --prune=now"))
    .stdout(predicate::str::contains("change the secret's value"));
}

#[test]
fn a_dry_run_reencrypt_gives_no_git_history_note() {
  let dir = workspace();
  encrypt(dir.path(), "ecies_x25519").args(["-v", "s3cret"]).assert().success();

  let mut cmd = c5cli_cmd();
  cmd
    .current_dir(dir.path())
    .args(["encrypt", "app.yaml", "xwing.c5.pub.pem", "db.password", "--config-root-dir", ".", "--public-key-dir", "."])
    .args(["--reencrypt", "--old-private-key-file", "ecies_x25519.c5.pem"]);
  cmd.assert().success().stdout(predicate::str::contains("git history").not());
}
