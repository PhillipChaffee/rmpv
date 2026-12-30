//! Runs the `mpv-cover` binary the way `make cover` does.

#![expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]

use std::process::Command;

// The binary's dependencies; this test only runs the binary.
use {
    anyhow as _, clap as _, globset as _, serde as _, serde_json as _, sha2 as _, toml as _,
    tree_sitter as _, tree_sitter_c as _, walkdir as _,
};

#[test]
fn without_the_lock_file_it_stops_with_exit_code_2_and_names_the_file() {
    let formal = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("cover-cli-empty");
    std::fs::create_dir_all(&formal).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mpv-cover"))
        .arg("--formal")
        .arg(&formal)
        .arg("report")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: reading "), "{stderr}");
    assert!(stderr.contains("mpv.lock.toml"), "{stderr}");
    assert!(output.stdout.is_empty());
}
