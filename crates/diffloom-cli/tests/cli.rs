use std::fs;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_diffloom"))
}

#[test]
fn cli_diff_patch_roundtrip_and_json() {
    let dir = std::env::temp_dir().join(format!("diffloom-cli-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let old_p = dir.join("old.txt");
    let new_p = dir.join("new.txt");
    let patch_p = dir.join("change.patch");
    let out_p = dir.join("out.txt");

    fs::write(&old_p, "The quick brown fox").unwrap();
    fs::write(&new_p, "The quick red fox!").unwrap();

    // diff --format=json
    let out = bin()
        .args([
            "diff",
            old_p.to_str().unwrap(),
            new_p.to_str().unwrap(),
            "--mode=dmp",
            "--cleanup=semantic",
            "--format=json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("\"op\":-1") && stdout.contains("\"op\":1"));

    // patch make
    let out = bin()
        .args([
            "patch",
            "make",
            old_p.to_str().unwrap(),
            new_p.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(&patch_p, &out.stdout).unwrap();

    // patch inspect --format=json
    let out = bin()
        .args([
            "patch",
            "inspect",
            patch_p.to_str().unwrap(),
            "--format=json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("old_start"));

    // patch apply
    let out = bin()
        .args([
            "patch",
            "apply",
            patch_p.to_str().unwrap(),
            old_p.to_str().unwrap(),
            out_p.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(fs::read_to_string(&out_p).unwrap(), "The quick red fox!");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_match_profiles_and_negative_cases() {
    let exact = bin()
        .args(["match", "hello brave world", "brave", "0", "--bitap"])
        .output()
        .unwrap();
    assert!(exact.status.success());
    assert_eq!(String::from_utf8(exact.stdout).unwrap().trim(), "6");

    let miss = bin()
        .args(["match", "zzzzzzzzzz", "abcde", "0", "--bitap"])
        .output()
        .unwrap();
    assert!(miss.status.success());
    assert_eq!(String::from_utf8(miss.stdout).unwrap().trim(), "-1");

    let utf16 = bin()
        .args(["match", "a😀b", "b", "0", "--profile=dmp-js"])
        .output()
        .unwrap();
    assert!(utf16.status.success());
    assert_eq!(String::from_utf8(utf16.stdout).unwrap().trim(), "3");

    let scalar = bin()
        .args(["match", "a😀b", "b", "0", "--profile=canonical"])
        .output()
        .unwrap();
    assert!(scalar.status.success());
    assert_eq!(String::from_utf8(scalar.stdout).unwrap().trim(), "2");
}

#[test]
fn cli_error_exit_codes_and_panic_freedom() {
    let bad_cmd = bin().arg("nonexistent").output().unwrap();
    assert_eq!(bad_cmd.status.code(), Some(2));

    let dir = std::env::temp_dir().join(format!("diffloom-cli-bad-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let bad_patch = dir.join("bad.patch");
    fs::write(&bad_patch, "@@ -1,1 +1,1 @@\n😀\n").unwrap();

    let inspect = bin()
        .args(["patch", "inspect", bad_patch.to_str().unwrap()])
        .output()
        .unwrap();
    // Must exit cleanly with code 1 (InvalidPatch), NEVER panic (code 101).
    assert_eq!(inspect.status.code(), Some(1));

    let _ = fs::remove_dir_all(&dir);
}
