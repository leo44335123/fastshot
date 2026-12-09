use std::process::Command;

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_fastshot-rs"))
        .args(args)
        .output()
        .expect("binary should be runnable");
    assert!(output.status.success(), "command failed: {:?}", args);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn no_args_prints_help() {
    let out = run(&[]);
    assert!(out.contains("USAGE"), "got: {}", out);
    assert!(out.contains("lock"), "got: {}", out);
    assert!(out.contains("minimized"), "got: {}", out);
}

#[test]
fn version_command() {
    assert_eq!(run(&["version"]).trim(), "1.0.0");
}

#[test]
fn info_command() {
    let out = run(&["info"]);
    assert!(out.contains("primary"), "got: {}", out);
    assert!(out.contains("monitors"), "got: {}", out);
}

#[test]
fn status_command_without_lock() {
    // Lock state may exist from a prior run, just assert it doesn't crash.
    let out = run(&["status"]);
    assert!(out.contains("lock"), "got: {}", out);
}

#[test]
fn unknown_option_errors() {
    let output = Command::new(env!("CARGO_BIN_EXE_fastshot-rs"))
        .args(["screen", "--bogus"])
        .output()
        .expect("binary should be runnable");
    assert!(!output.status.success());
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(err.contains("error"), "got stderr: {}", err);
}
