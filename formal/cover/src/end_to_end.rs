//! Runs the commands on a small mpv checkout, build and model made in a
//! temporary directory: a git repository with two C files, a header, a Lua
//! script and an excluded file, a compile database for one of the C files,
//! and a Lean file with claims.

#![expect(
    clippy::expect_used,
    reason = "a test that meets a surprise should fail there"
)]

use super::{Cli, run};
use clap::Parser as _;
use std::{fs, path::PathBuf, process::Command};

/// Preprocessed through the compile database: a macro, an `else`, a `case`
/// and a loop.
const COMPILED_C: &str = r#"#include "a.h"
int f(int a) {
    if (a)
        return TWICE(a);
    else
        a = 2;
    return 0;
}
int g(int a) {
    switch (a) {
    case 1:
        return 1;
    }
    for (; a > 0; a--)
        a = __typeof__ (a) 0;
    return a;
}
"#;
const HEADER: &str = "#define TWICE(x) ((x) + (x))\nint f(int a);\n";
/// Not in the compile database: parsed as written. Two definitions of `h`
/// in different `#if` branches.
const RAW_C: &str =
    "#if A\nint h(int a) { return a ? 1 : 2; }\n#else\nint h(int a) { return a; }\n#endif\n";

struct Fixture {
    root: PathBuf,
    commit: String,
}

fn git(dir: &PathBuf, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("mpv-cover-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mpv = root.join("mpv");
        for dir in [
            "mpv/common",
            "mpv/player",
            "mpv/excluded",
            "build",
            "formal",
        ] {
            fs::create_dir_all(root.join(dir)).expect("fixture directory");
        }
        let files = [
            ("mpv/common/a.c", COMPILED_C),
            ("mpv/common/a.h", HEADER),
            ("mpv/player/raw.c", RAW_C),
            (
                "mpv/player/s.lua",
                "local a = 1\nlocal b = 2\nreturn a + b\n",
            ),
            ("mpv/excluded/x.c", "int x(void) { return 0; }\n"),
            ("other.c", "int y;\n"),
            (
                "formal/scope.toml",
                "[[exclude]]\nglob = \"excluded/**\"\nreason = \"not ours\"\n",
            ),
        ];
        for (path, text) in files {
            fs::write(root.join(path), text).expect("fixture file");
        }
        git(&mpv, &["init", "-q"]);
        git(&mpv, &["add", "-A"]);
        git(&mpv, &["commit", "-q", "-m", "mpv"]);
        let commit = git(&mpv, &["rev-parse", "HEAD"]);
        fs::write(
            root.join("formal/mpv.lock.toml"),
            format!("commit = \"{commit}\"\n"),
        )
        .expect("lock file");
        let fixture = Self { root, commit };
        fixture.database(&format!(
            r#"[
                {{"directory": "{mpv}", "file": "common/a.c", "command": "cc -I common -c 'common/a.c' -o a.o"}},
                {{"directory": "{root}", "file": "other.c", "arguments": ["cc", "-c", "other.c"]}}
            ]"#,
            mpv = mpv.display(),
            root = fixture.root.display()
        ));
        fixture
    }

    fn database(&self, json: &str) {
        fs::write(self.root.join("build/compile_commands.json"), json).expect("database");
    }

    fn lean(&self, text: &str) {
        fs::write(self.root.join("formal/Model.lean"), text).expect("lean file");
    }

    fn target(&self, text: &str) {
        let dir = self.root.join("formal/fidelity/targets/t");
        fs::create_dir_all(&dir).expect("target directory");
        fs::write(dir.join("target.toml"), text).expect("target manifest");
    }

    fn run(&self, args: &[&str]) -> anyhow::Result<(String, bool)> {
        let path = |name: &str| self.root.join(name).display().to_string();
        let mut command_line = vec![
            "mpv-cover".to_owned(),
            "--formal".to_owned(),
            path("formal"),
            "--mpv".to_owned(),
            path("mpv"),
            "--build".to_owned(),
            path("build"),
        ];
        command_line.extend(args.iter().map(|arg| (*arg).to_owned()));
        run(&Cli::try_parse_from(command_line).expect("arguments parse"))
    }

    /// The claim `show` prints for a function, with `paths=` as given.
    fn claim(&self, file: &str, function: &str) -> String {
        let (shown, passed) = self.run(&["show", file, function]).expect("show runs");
        assert!(passed);
        shown.lines().next().expect("a claim line").to_owned()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn report_counts_paths_claims_exclusions_and_untracked_languages() {
    let fixture = Fixture::new("report");
    let claim_f = fixture.claim("common/a.c", "f");
    assert!(
        claim_f.starts_with("-- mpv-cover: common/a.c f paths=all hash="),
        "{claim_f}"
    );
    fixture.lean(&format!("{claim_f}\ndef fModel := 1\n"));
    fixture.target("file = \"common/a.c\"\n[[mutation]]\nfunction = \"f\"\nfind = \"a = 2;\"\n");

    let (report, passed) = fixture.run(&["report"]).expect("report runs");
    assert!(passed);
    assert!(
        report.starts_with(&format!("mpv @ {}\n", fixture.commit)),
        "{report}"
    );
    // f: body, if, else; g: body, case, loop; h and h#2 in player/.
    assert!(
        report.contains("\ncommon            1 / 2      "),
        "{report}"
    );
    assert!(
        report.contains("\n  3 lines of .lua are not parsed\n"),
        "{report}"
    );
    assert!(
        report.contains("\n  1 files excluded by `excluded/**`: not ours\n"),
        "{report}"
    );
    assert!(
        report.contains("  1 .c files not compiled in this build and 1 headers"),
        "{report}"
    );
    assert!(!report.contains("problem"), "{report}");

    let (check, passed) = fixture.run(&["check"]).expect("check runs");
    assert!(passed, "{check}");
    assert!(check.starts_with("TOTAL"), "{check}");
    let (full, passed) = fixture.run(&["check", "--full"]).expect("check runs");
    assert!(!passed);
    assert!(full.contains(" paths are not modelled\n"), "{full}");
}

#[test]
fn diff_marks_unclaimed_lines_and_names_the_model() {
    let fixture = Fixture::new("diff");
    let claim_f = fixture.claim("common/a.c", "f");
    fixture.lean(&format!("{claim_f}\ndef fModel := 1\n"));
    fixture.target("file = \"common/a.c\"\n[[mutation]]\nfunction = \"f\"\nfind = \"a = 2;\"\n");

    let (diff, passed) = fixture.run(&["diff"]).expect("diff runs");
    assert!(passed);
    assert!(
        diff.starts_with("--- mpv/common/a.c\n+++ model/common/a.c\n"),
        "{diff}"
    );
    assert!(
        diff.contains("@@ f : 3/3 paths, modelled by fModel, checked against mpv @@\n"),
        "{diff}"
    );
    assert!(
        diff.contains("@@ g : 0/3 paths, not modelled @@\n"),
        "{diff}"
    );
    assert!(diff.contains("\n-        return 1;\n"), "{diff}");
    assert!(!diff.contains("player/raw.c"), "{diff}");

    let (uncovered, _) = fixture
        .run(&["diff", "--uncovered", "common/"])
        .expect("diff runs");
    assert!(!uncovered.contains("@@ f "), "{uncovered}");
    assert!(uncovered.contains("@@ g "), "{uncovered}");

    let (player, _) = fixture.run(&["diff", "player/raw.c"]).expect("diff runs");
    assert!(
        player.contains("@@ h : 0/3 paths, not modelled @@\n"),
        "{player}"
    );
    assert!(
        player.contains("@@ h#2 : 0/1 paths, not modelled @@\n"),
        "{player}"
    );
}

#[test]
fn bad_and_stale_claims_and_escape_hatches_fail_check() {
    let fixture = Fixture::new("problems");
    let claim_g = fixture.claim("common/a.c", "g");
    let stale = claim_g.replace("hash=", "hash=0");
    fixture.lean(&format!(
        "{stale}\ndef gModel := 1\n\
         -- mpv-cover: common/a.c nope paths=all hash=1\ndef n := 1\n\
         -- mpv-cover: common/a.c f paths=all\ndef m := 1\n\
         theorem t : True := by sorry\n"
    ));
    fixture.target("file = \"common/a.c\"\n[[mutation]]\nfunction = \"g\"\nfind = \"a = 2;\"\n");

    let (check, passed) = fixture.run(&["check"]).expect("check runs");
    assert!(!passed);
    assert!(check.contains("\n5 problem(s):\n"), "{check}");
    for problem in [
        "Model.lean:1: stale: `g` now hashes to",
        "Model.lean:3: no function `nope` in common/a.c",
        "Model.lean:5: missing `hash=`",
        "Model.lean:7: `sorry` bypasses the proof checker",
        "mutation 1 names `g`, but its `find` text is outside that function in common/a.c",
    ] {
        assert!(check.contains(problem), "{problem}\n{check}");
    }
    let (diff, _) = fixture.run(&["diff", "common/a.c"]).expect("diff runs");
    assert!(
        diff.contains("@@ g : 0/3 paths, STALE claim @@\n"),
        "{diff}"
    );
}

#[test]
fn a_path_cannot_be_claimed_by_one_declaration_and_unobservable_in_another() {
    let fixture = Fixture::new("conflict");
    let claim_f = fixture.claim("common/a.c", "f");
    let listed = claim_f.replace("paths=all", "paths=0,1");
    let other = claim_f.replace("paths=all", "paths=0 unobservable=1");
    fixture.lean(&format!("{listed}\ndef a := 1\n{other}\ndef b := 1\n"));
    let (check, passed) = fixture.run(&["check"]).expect("check runs");
    assert!(!passed);
    assert!(
        check.contains(
            "common/a.c f: path 1 is claimed by one declaration and unobservable in another"
        ),
        "{check}"
    );
}

#[test]
fn the_checkout_and_the_build_must_match_the_lock_file() {
    let fixture = Fixture::new("mismatch");
    fs::write(
        fixture.root.join("formal/mpv.lock.toml"),
        "commit = \"0000\"\n",
    )
    .expect("lock file");
    let error = fixture
        .run(&["report"])
        .expect_err("wrong commit")
        .to_string();
    assert!(error.contains("but mpv.lock.toml pins 0000"), "{error}");
    fs::write(
        fixture.root.join("formal/mpv.lock.toml"),
        format!("commit = \"{}\"\n", fixture.commit),
    )
    .expect("lock file");

    let database_errors = [
        ("", "is missing; run `make mpv-build`"),
        ("[]", "has no entry for a file in"),
        ("{", "parsing"),
        (
            r#"[{"directory": "/", "file": "no/such/file.c", "command": "cc"}]"#,
            "resolving /no/such/file.c",
        ),
        (
            &format!(
                r#"[{{"directory": "{}", "file": "common/a.c"}}]"#,
                fixture.root.join("mpv").display()
            ),
            "has neither `command` nor `arguments`",
        ),
        (
            &format!(
                r#"[{{"directory": "{}", "file": "common/a.c", "command": "cc 'common/a.c"}}]"#,
                fixture.root.join("mpv").display()
            ),
            "compile command for",
        ),
        (
            &format!(
                r#"[{{"directory": "{}", "file": "common/a.c", "arguments": ["cc", "-c", "missing.c"]}}]"#,
                fixture.root.join("mpv").display()
            ),
            "failed in",
        ),
        (
            &format!(
                r#"[{{"directory": "{}", "file": "common/a.c", "arguments": []}}]"#,
                fixture.root.join("mpv").display()
            ),
            "running -E in",
        ),
    ];
    for (json, expected) in database_errors {
        if json.is_empty() {
            let _ = fs::remove_file(fixture.root.join("build/compile_commands.json"));
        } else {
            fixture.database(json);
        }
        let error = format!("{:#}", fixture.run(&["report"]).expect_err(expected));
        assert!(error.contains(expected), "{expected}\n{error}");
    }
}

#[test]
fn show_marks_lines_the_parser_cannot_read_and_lists_their_paths() {
    let fixture = Fixture::new("show");
    fs::write(
        fixture.root.join("mpv/player/raw.c"),
        "int k(int a) {\n    if (a)\n        return __builtin_offsetof(struct s, m);\n    return 0;\n}\n",
    )
    .expect("raw file");
    let (shown, passed) = fixture
        .run(&["show", "player/raw.c", "k"])
        .expect("show runs");
    assert!(passed);
    let mut lines = shown.lines();
    assert!(
        lines
            .next()
            .is_some_and(|line| line.starts_with("-- mpv-cover: player/raw.c k paths=0,1 hash=")),
        "{shown}"
    );
    assert!(shown.contains("so `paths=all` is refused"), "{shown}");
    assert!(
        shown.contains("        0:body | int k(int a) {\n"),
        "{shown}"
    );
    assert!(
        shown.contains("\n          1:if X         return __builtin_offsetof"),
        "{shown}"
    );
    let error = fixture
        .run(&["show", "player/none.c", "k"])
        .expect_err("no such file")
        .to_string();
    assert_eq!(error, "no in-scope mpv file `player/none.c`");
}
