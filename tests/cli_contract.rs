use std::fs;
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::tempdir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_takequill"))
        .args(args)
        .output()
        .expect("takequill process should start")
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).expect("--json should emit one JSON value")
}

#[test]
fn doctor_json_uses_versioned_envelope() {
    let output = run(&["doctor", "--json"]);
    let value = json(&output);

    assert_eq!(value["version"], 1);
    assert!(value["ok"].is_boolean());
    assert!(value.get("result").is_some() || value.get("error").is_some());
    assert_eq!(output.status.success(), value["ok"] == true);
}

#[test]
fn invalid_project_version_has_stable_json_error() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project.json");
    fs::write(
        &project,
        r#"{"version":99,"source":{"path":"clip.mp4"},"clips":[]}"#,
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_takequill"))
        .args(["validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let value = json(&output);

    assert!(!output.status.success());
    assert_eq!(value["version"], 1);
    assert_eq!(value["ok"], false);
    assert_eq!(value["error"]["code"], "unsupported_project_version");
}

#[test]
fn preview_never_replaces_an_existing_output() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project.json");
    let output_path = dir.path().join("existing.png");
    let sentinel = b"keep this file";
    fs::write(
        &project,
        r#"{"version":1,"source":{"path":"missing.mp4"},"clips":[]}"#,
    )
    .unwrap();
    fs::write(&output_path, sentinel).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_takequill"))
        .args([
            "preview",
            project.to_str().unwrap(),
            "--at-ms",
            "0",
            "--output",
            output_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let value = json(&output);

    assert!(!output.status.success());
    assert_eq!(value["error"]["code"], "output_exists");
    assert_eq!(fs::read(output_path).unwrap(), sentinel);
}

#[test]
fn validate_rejects_non_local_source_references() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project.json");
    fs::write(
        &project,
        r#"{"version":1,"source":{"path":"https://example.invalid/clip.mp4"},"clips":[]}"#,
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_takequill"))
        .args(["validate", project.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let value = json(&output);

    assert!(!output.status.success());
    assert_eq!(value["error"]["code"], "non_local_source");
}
