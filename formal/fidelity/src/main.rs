//! Checks the Lean model against mpv's real code by running both on the same inputs.
//!
//! For each target it compares the outputs on a random script, then plants bugs
//! in a copy of the mpv source and confirms the comparison notices each one.

mod avsync;
#[cfg(test)]
mod grammar;
mod playlist;
mod playloop;
mod rng;

use anyhow::{Context as _, Result, bail, ensure};
use clap::Parser;
use rng::Rng;
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

/// A target's name and the generator for its operation scripts.
type Generator = fn(&mut Rng, usize, usize) -> String;
const TARGETS: [(&str, Generator); 4] = [
    ("playlist", playlist::script),
    ("playloop", playloop::script),
    ("audio", avsync::audio_script),
    ("video", avsync::video_script),
];

#[derive(Debug, Parser)]
#[command(about)]
struct Cli {
    /// Directory holding the Lean model and `fidelity/targets`.
    #[arg(long, default_value = "formal")]
    formal: PathBuf,
    /// mpv checkout at the locked commit. Defaults to `<formal>/.mpv`.
    #[arg(long)]
    mpv: Option<PathBuf>,
    /// Static mpv build from `make mpv-build`. Defaults to `<formal>/.mpv-build`.
    #[arg(long)]
    build: Option<PathBuf>,
    /// Independent operation sequences per target, each starting from an empty state.
    #[arg(long, default_value_t = 5000)]
    sequences: usize,
    /// Operations per sequence.
    #[arg(long, default_value_t = 40)]
    operations: usize,
    #[arg(long, default_value_t = 1)]
    seed: u64,
}

#[derive(Debug, Deserialize)]
struct Target {
    oracle: String,
    file: String,
    /// Extra linker arguments, such as `-Wl,--wrap=name`.
    #[serde(default)]
    link_args: Vec<String>,
    mutation: Vec<Mutation>,
}

#[derive(Debug, Deserialize)]
struct Mutation {
    function: String,
    find: String,
    replace: String,
}

/// Where one differential run reads from and writes to.
#[derive(Debug)]
struct Run<'a> {
    mpv: &'a Path,
    build: &'a Path,
    target_dir: &'a Path,
    work: &'a Path,
    script: &'a Path,
    target: &'a Target,
}

impl Run<'_> {
    /// Builds the harness against mpv's source. With a mutation, given with its
    /// index in the manifest, the bug is planted and the build gets a directory
    /// of its own, so mutants can be built at the same time.
    fn build(&self, mutation: Option<(usize, &Mutation)>) -> Result<PathBuf> {
        let directory = mutation.map_or_else(
            || self.work.to_path_buf(),
            |(index, _)| self.work.join("mutants").join(index.to_string()),
        );
        let binary = directory.join("harness");
        let mut cc = Command::new("cc");
        if let Some((_, mutation)) = mutation {
            let original = self.mpv.join(&self.target.file);
            let text = fs::read_to_string(&original)?;
            ensure!(
                text.matches(&mutation.find).count() == 1,
                "`{}` must occur exactly once in {}",
                mutation.find,
                self.target.file
            );
            let source = directory.join("src");
            let mutated = source.join(&self.target.file);
            fs::create_dir_all(mutated.parent().context("mutant path has no parent")?)?;
            fs::write(&mutated, text.replace(&mutation.find, &mutation.replace))?;
            // The copy still includes its sibling headers by bare name.
            cc.arg("-I").arg(source);
            cc.arg("-I")
                .arg(original.parent().context("mpv file has no parent")?);
        }
        // mpv's build makes this an error; the response file carries no -W flags.
        cc.arg("-Werror=implicit-function-declaration");
        // Mutant directories must precede the -I flags in the response file.
        cc.arg(format!("@{}", self.build.join("harness.rsp").display()));
        cc.arg(self.target_dir.join("harness.c"));
        cc.arg(format!(
            "@{}",
            self.build.join("harness-link.rsp").display()
        ));
        cc.args(&self.target.link_args);
        let output = cc.arg("-o").arg(&binary).output().context("running cc")?;
        ensure!(
            output.status.success(),
            "harness does not compile{}:\n{}",
            mutation.map_or_else(String::new, |(_, mutation)| format!(
                " with `{}` replaced by `{}` in {}",
                mutation.find, mutation.replace, mutation.function
            )),
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(binary)
    }

    /// Whether each planted bug goes unnoticed, in the manifest's order.
    /// Mutants are built and run in parallel. The first one in that order that
    /// does not compile is the error.
    fn survivors(&self, model: &[String]) -> Result<Vec<bool>> {
        let mutations = &self.target.mutation;
        let workers = thread::available_parallelism()
            .map_or(1, std::num::NonZero::get)
            .min(mutations.len());
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(mutation) = mutations.get(index) else {
                    return done;
                };
                let survived = self
                    .build(Some((index, mutation)))
                    .and_then(|mutant| self.output(&mutant))
                    .map(|mutant| first_divergence(model, &mutant).is_none());
                done.push((index, survived));
            }
        };
        let mut outcomes = Vec::new();
        thread::scope(|scope| {
            let handles: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
            for handle in handles {
                match handle.join() {
                    Ok(done) => outcomes.extend(done),
                    Err(_) => bail!("a thread building mutants panicked"),
                }
            }
            Ok(())
        })?;
        outcomes.sort_by_key(|(index, _)| *index);
        outcomes.into_iter().map(|(_, survived)| survived).collect()
    }

    /// Runs a program on the script. A crash or hang yields whatever it printed first.
    fn output(&self, program: &Path) -> Result<Vec<String>> {
        let output = Command::new("timeout")
            .arg("120")
            .arg(program)
            .stdin(Stdio::from(File::open(self.script)?))
            .output()
            .with_context(|| format!("running {}", program.display()))?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect())
    }
}

/// The first script line where the two outputs disagree.
fn first_divergence(model: &[String], mpv: &[String]) -> Option<usize> {
    let differing = model.iter().zip(mpv).position(|(model, mpv)| model != mpv);
    differing.or_else(|| (model.len() != mpv.len()).then(|| model.len().min(mpv.len())))
}

fn explain(script: &str, at: usize, model: &[String], mpv: &[String]) -> String {
    let lines: Vec<&str> = script.lines().collect();
    let start = lines
        .iter()
        .take(at + 1)
        .rposition(|line| *line == "reset")
        .unwrap_or(0);
    let sequence: Vec<&str> = lines.iter().take(at + 1).skip(start).copied().collect();
    let shown = |output: &[String]| {
        output
            .get(at)
            .cloned()
            .unwrap_or_else(|| "<no output>".into())
    };
    format!(
        "  after: {}\n  model: {}\n  mpv:   {}\n",
        sequence.join("; "),
        shown(model),
        shown(mpv)
    )
}

fn check(cli: &Cli, name: &str, generate: Generator) -> Result<bool> {
    let mpv = cli.mpv.clone().unwrap_or_else(|| cli.formal.join(".mpv"));
    let build = cli
        .build
        .clone()
        .unwrap_or_else(|| cli.formal.join(".mpv-build"));
    for response in ["harness.rsp", "harness-link.rsp"] {
        ensure!(
            build.join(response).exists(),
            "{} is missing; run `make mpv-build`",
            build.join(response).display()
        );
    }
    let target_dir = cli.formal.join("fidelity/targets").join(name);
    let manifest = target_dir.join("target.toml");
    let target: Target = toml::from_str(&fs::read_to_string(&manifest)?)
        .with_context(|| format!("parsing {}", manifest.display()))?;
    let work = cli.formal.join(".fidelity").join(name);
    fs::create_dir_all(&work)?;

    let script = generate(&mut Rng(cli.seed), cli.sequences, cli.operations);
    let script_path = work.join("script");
    fs::write(&script_path, &script)?;
    let run = Run {
        mpv: &mpv,
        build: &build,
        target_dir: &target_dir,
        work: &work,
        script: &script_path,
        target: &target,
    };

    let oracle = cli.formal.join(".lake/build/bin").join(&target.oracle);
    ensure!(
        oracle.exists(),
        "{} is missing; run `lake build` in formal/",
        oracle.display()
    );
    let model = run.output(&oracle)?;
    let expected = script.lines().count();
    if model.len() != expected {
        bail!(
            "the Lean oracle answered {} of {expected} operations",
            model.len()
        );
    }

    let real = run.output(&run.build(None)?)?;
    let mut out = std::io::stdout().lock();
    let mut passed = true;
    if let Some(at) = first_divergence(&model, &real) {
        passed = false;
        writeln!(out, "{name}: model and mpv DIVERGE at operation {at}")?;
        write!(out, "{}", explain(&script, at, &model, &real))?;
    } else {
        writeln!(out, "{name}: model and mpv agree on {expected} operations")?;
    }

    let mut survivors = 0;
    for (mutation, survived) in target.mutation.iter().zip(run.survivors(&model)?) {
        if survived {
            survivors += 1;
            writeln!(
                out,
                "{name}: SURVIVED in {}: `{}` replaced by `{}`",
                mutation.function, mutation.find, mutation.replace
            )?;
        }
    }
    let total = target.mutation.len();
    writeln!(
        out,
        "{name}: caught {} of {total} planted bugs",
        total - survivors
    )?;
    Ok(passed && survivors == 0)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut passed = true;
    for (name, generate) in TARGETS {
        match check(&cli, name, generate) {
            Ok(result) => passed &= result,
            Err(error) => {
                let _ = writeln!(std::io::stderr(), "error: {name}: {error:#}");
                return ExitCode::from(2);
            }
        }
    }
    if passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn the_first_divergence_is_the_first_differing_or_missing_line() {
        let lines = |text: &str| -> Vec<String> { text.split(' ').map(str::to_owned).collect() };
        assert_eq!(first_divergence(&lines("a b c"), &lines("a b c")), None);
        assert_eq!(first_divergence(&lines("a b c"), &lines("a x c")), Some(1));
        assert_eq!(first_divergence(&lines("a b c"), &lines("a b")), Some(2));
        assert_eq!(first_divergence(&lines("a"), &lines("a b")), Some(1));
    }

    #[test]
    fn a_divergence_is_explained_from_the_last_reset() {
        let script = "reset\nx 1\nreset\ny 2\nz 3\n";
        let model = ["ok", "1", "ok", "2", "3"].map(str::to_owned);
        let mpv = ["ok", "1", "ok", "2", "4"].map(str::to_owned);
        assert_eq!(
            explain(script, 4, &model, &mpv),
            "  after: reset; y 2; z 3\n  model: 3\n  mpv:   4\n"
        );
        assert_eq!(
            explain("a\n", 1, &model[..1], &[]),
            "  after: a\n  model: <no output>\n  mpv:   <no output>\n"
        );
    }

    /// A target named `toy`: mpv's `toy.c` doubles a number, the harness
    /// prints the double of each line, and the oracle is a shell script
    /// that does the same, or `oracle` if given.
    struct Toy {
        root: PathBuf,
    }

    const TOY_C: &str = "static int twice(int x) { return x + x; }\n";
    const HARNESS_C: &str = r#"#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "toy.c"
int main(void) {
    char line[256];
    while (fgets(line, sizeof line, stdin)) {
        if (strncmp(line, "reset", 5) == 0) {
            puts("ok");
        } else {
            printf("%d\n", twice(atoi(line)));
        }
    }
    return 0;
}
"#;
    const ORACLE: &str = "#!/bin/sh\nwhile read -r line; do\n  \
        if [ \"$line\" = reset ]; then echo ok; else echo $((line * 2)); fi\ndone\n";

    impl Toy {
        fn new(name: &str, mutations: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("mpv-fidelity-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let target = root.join("formal/fidelity/targets/toy");
            fs::create_dir_all(&target).unwrap();
            fs::create_dir_all(root.join("mpv")).unwrap();
            fs::create_dir_all(root.join("build")).unwrap();
            fs::write(root.join("mpv/toy.c"), TOY_C).unwrap();
            fs::write(target.join("harness.c"), HARNESS_C).unwrap();
            fs::write(
                target.join("target.toml"),
                format!("oracle = \"toy-oracle\"\nfile = \"toy.c\"\n{mutations}"),
            )
            .unwrap();
            fs::write(
                root.join("build/harness.rsp"),
                format!("-I{}\n", root.join("mpv").display()),
            )
            .unwrap();
            fs::write(root.join("build/harness-link.rsp"), "-lm\n").unwrap();
            let toy = Self { root };
            toy.oracle(ORACLE);
            toy
        }

        fn oracle(&self, text: &str) {
            let bin = self.root.join("formal/.lake/build/bin");
            fs::create_dir_all(&bin).unwrap();
            let oracle = bin.join("toy-oracle");
            fs::write(&oracle, text).unwrap();
            fs::set_permissions(&oracle, fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn cli(&self) -> Cli {
            let path = |name: &str| self.root.join(name).display().to_string();
            Cli::try_parse_from([
                "mpv-fidelity",
                "--formal",
                &path("formal"),
                "--mpv",
                &path("mpv"),
                "--build",
                &path("build"),
                "--sequences",
                "3",
                "--operations",
                "6",
                "--seed",
                "4",
            ])
            .unwrap()
        }

        fn check(&self) -> Result<bool> {
            check(&self.cli(), "toy", toy_script)
        }
    }

    impl Drop for Toy {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn toy_script(rng: &mut Rng, sequences: usize, operations: usize) -> String {
        let mut out = String::new();
        for _ in 0..sequences {
            out.push_str("reset\n");
            for _ in 0..operations {
                out.push_str(&rng.range(-50, 50).to_string());
                out.push('\n');
            }
        }
        out
    }

    const CAUGHT: &str =
        "[[mutation]]\nfunction = \"twice\"\nfind = \"x + x\"\nreplace = \"x * 3\"\n";
    const SURVIVES: &str =
        "[[mutation]]\nfunction = \"twice\"\nfind = \"x + x\"\nreplace = \"2 * x\"\n";

    #[test]
    fn a_faithful_model_with_every_bug_caught_passes() {
        let toy = Toy::new("pass", CAUGHT);
        assert!(toy.check().unwrap());
        let script = fs::read_to_string(toy.root.join("formal/.fidelity/toy/script")).unwrap();
        assert_eq!(script, toy_script(&mut Rng(4), 3, 6));
    }

    #[test]
    fn a_bug_the_comparison_misses_fails_the_target() {
        let toy = Toy::new("survivor", &format!("{CAUGHT}{SURVIVES}"));
        assert!(!toy.check().unwrap());
        let run = Run {
            mpv: &toy.root.join("mpv"),
            build: &toy.root.join("build"),
            target_dir: &toy.root.join("formal/fidelity/targets/toy"),
            work: &toy.root.join("formal/.fidelity/toy"),
            script: &toy.root.join("formal/.fidelity/toy/script"),
            target: &toml::from_str(&format!(
                "oracle = \"toy-oracle\"\nfile = \"toy.c\"\n{CAUGHT}{SURVIVES}"
            ))
            .unwrap(),
        };
        let model = run.output(&toy.root.join("formal/.lake/build/bin/toy-oracle"));
        assert_eq!(run.survivors(&model.unwrap()).unwrap(), [false, true]);
    }

    #[test]
    fn a_model_that_disagrees_with_mpv_fails_the_target() {
        let toy = Toy::new("diverge", CAUGHT);
        toy.oracle("#!/bin/sh\nwhile read -r line; do echo ok; done\n");
        assert!(!toy.check().unwrap());
    }

    #[test]
    fn an_oracle_that_answers_too_few_operations_is_an_error() {
        let toy = Toy::new("short", CAUGHT);
        toy.oracle("#!/bin/sh\nread -r line; echo ok\n");
        let error = toy.check().unwrap_err().to_string();
        assert!(error.contains("answered 1 of 21 operations"), "{error}");
    }

    #[test]
    fn missing_inputs_are_errors_that_say_how_to_make_them() {
        let toy = Toy::new("missing", CAUGHT);
        fs::remove_file(toy.root.join("formal/.lake/build/bin/toy-oracle")).unwrap();
        let error = toy.check().unwrap_err().to_string();
        assert!(error.contains("run `lake build`"), "{error}");
        fs::remove_file(toy.root.join("build/harness-link.rsp")).unwrap();
        let error = toy.check().unwrap_err().to_string();
        assert!(error.contains("run `make mpv-build`"), "{error}");
    }

    #[test]
    fn a_bug_must_be_planted_at_exactly_one_place_that_compiles() {
        let ambiguous = "[[mutation]]\nfunction = \"twice\"\nfind = \"x\"\nreplace = \"y\"\n";
        let toy = Toy::new("ambiguous", ambiguous);
        let error = toy.check().unwrap_err().to_string();
        assert!(error.contains("must occur exactly once"), "{error}");

        let broken = "[[mutation]]\nfunction = \"twice\"\nfind = \"x + x\"\nreplace = \"x +\"\n";
        let toy = Toy::new("broken", broken);
        let error = format!("{:#}", toy.check().unwrap_err());
        assert!(
            error.contains("does not compile with `x + x` replaced by `x +` in twice"),
            "{error}"
        );
    }
}
