use assert_cmd::Command;
use predicates::str::{contains, is_empty};
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::tempdir;

fn sshm(home: &std::path::Path) -> Command {
    let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("sshm"));
    cmd.env("HOME", home);
    cmd
}

#[test]
fn add_list_remove_roundtrip() {
    let home = tempdir().unwrap();

    sshm(home.path())
        .args([
            "add",
            "--name",
            "prod-api",
            "--host",
            "1.2.3.4",
            "--user",
            "ubuntu",
            "--tag",
            "prod",
            "--tag",
            "aws",
        ])
        .assert()
        .success();

    sshm(home.path())
        .args(["list"])
        .assert()
        .success()
        .stdout(contains("prod-api\tubuntu@1.2.3.4:22\tprod,aws"));

    sshm(home.path())
        .args(["list", "--tag", "prod"])
        .assert()
        .success()
        .stdout(contains("prod-api\tubuntu@1.2.3.4:22\tprod,aws"));

    sshm(home.path())
        .args(["remove", "prod-api"])
        .assert()
        .success();

    sshm(home.path())
        .args(["list"])
        .assert()
        .success()
        .stdout(is_empty());
}

#[test]
fn cmd_add_list_set_remove_run_roundtrip() {
    let home = tempdir().unwrap();

    sshm(home.path())
        .args(["cmd", "add", "--name", "hello", "--cli", "/bin/echo hello"])
        .assert()
        .success();

    sshm(home.path())
        .args(["cmd", "list"])
        .assert()
        .success()
        .stdout(contains("hello\t/bin/echo hello"));

    sshm(home.path())
        .args(["cmd", "show", "hello"])
        .assert()
        .success()
        .stdout(contains("/bin/echo hello"));

    sshm(home.path())
        .args(["cmd", "set", "hello", "--cli", "/bin/echo hi"])
        .assert()
        .success();

    sshm(home.path())
        .args(["cmd", "run", "hello"])
        .assert()
        .success()
        .stdout(contains("hi"));

    sshm(home.path())
        .args(["cmd", "remove", "hello"])
        .assert()
        .success();

    sshm(home.path())
        .args(["cmd", "list"])
        .assert()
        .success()
        .stdout(is_empty());
}

#[test]
fn refuses_unsafe_permissions() {
    let home = tempdir().unwrap();
    let dir = home.path().join(".config").join("sshm");
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();

    sshm(home.path())
        .args(["list"])
        .assert()
        .failure()
        .stderr(contains("Unsafe permissions"));

    sshm(home.path())
        .args(["cmd", "list"])
        .assert()
        .failure()
        .stderr(contains("Unsafe permissions"));
}
