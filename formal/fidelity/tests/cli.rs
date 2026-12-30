//! Runs the `mpv-fidelity` binary the way `make proofs` does.

#![expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]

use std::process::Command;

// The binary's dependencies; this test only runs the binary.
use {anyhow as _, clap as _, serde as _, toml as _};

#[test]
fn without_the_mpv_build_it_stops_with_exit_code_2_and_says_how_to_build_it() {
    let formal = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("fidelity-cli-empty");
    std::fs::create_dir_all(&formal).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mpv-fidelity"))
        .arg("--formal")
        .arg(&formal)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("error: playlist: "), "{stderr}");
    assert!(stderr.contains("run `make mpv-build`"), "{stderr}");
    assert!(output.stdout.is_empty());
}
