//! End-to-end checks of the pine-docket binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn data_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pine-docket-cli-{name}-{}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    dir.join("list.data")
}

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pine-docket"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .expect("the binary starts")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn smoke_run_succeeds_and_reports_json() {
    let output = Command::new(env!("CARGO_BIN_EXE_pine-docket"))
        .arg("--smoke")
        .output()
        .expect("the binary starts");
    assert!(output.status.success());
    assert!(stdout(&output).contains("\"project\":\"pine-docket\""));
}

#[test]
fn add_list_and_remove_round_trip() {
    let data = data_file("round-trip");
    assert!(run(&data, &["add", "write the report"]).status.success());
    assert!(stdout(&run(&data, &["list"])).contains("write the report"));
    assert!(run(&data, &["remove", "1"]).status.success());
    assert!(!stdout(&run(&data, &["list"])).contains("write the report"));
    fs::remove_dir_all(data.parent().expect("has parent")).ok();
}

#[test]
fn removing_a_missing_entry_fails() {
    let data = data_file("missing");
    let output = run(&data, &["remove", "99"]);
    assert_eq!(output.status.code(), Some(1));
    fs::remove_dir_all(data.parent().expect("has parent")).ok();
}

#[test]
fn bad_usage_exits_with_two() {
    let data = data_file("usage");
    assert_eq!(run(&data, &["frobnicate"]).status.code(), Some(2));
    assert_eq!(run(&data, &["add"]).status.code(), Some(2));
}

#[test]
fn help_and_version_work() {
    let data = data_file("help");
    assert!(stdout(&run(&data, &["--help"])).contains("USAGE"));
    assert!(stdout(&run(&data, &["--version"])).starts_with("pine-docket "));
}
