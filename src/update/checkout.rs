//! A RustEmuDroid built from a copy of its source code (a Git checkout):
//! its files are not replaced by a release. Updating it brings the copy up to
//! date with `git pull --ff-only` and builds it again as the checkout's own
//! launcher does, only when the copy has no changes of its own.

use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::locale::Locale;

/// Where the running program was built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Checkout {
    /// The copy of the source code (where `.git` and `Cargo.toml` are).
    pub root: PathBuf,
    /// Cargo's target folder, relative to the copy (`target/integrado`).
    pub target_dir: PathBuf,
    /// Built with `--release`.
    pub release: bool,
}

/// The copy of the source code the program at `exe` was built in, when it
/// runs from Cargo's target folder inside one:
/// `<copy>/<target dir>/{release,debug}/rustemudroid[.exe]`.
pub(crate) fn detect(exe: &Path) -> Option<Checkout> {
    let profile_dir = exe.parent()?;
    let profile = profile_dir.file_name()?.to_str()?;
    if profile != "release" && profile != "debug" {
        return None;
    }
    let target = profile_dir.parent()?;
    let root = target
        .ancestors()
        .skip(1)
        .take(6)
        .find(|dir| is_source(dir))?
        .to_owned();
    let target_dir = target.strip_prefix(&root).ok()?.to_owned();
    Some(Checkout {
        root,
        target_dir,
        release: profile == "release",
    })
}

/// A Git copy of RustEmuDroid's source code.
fn is_source(dir: &Path) -> bool {
    // `.git` is a folder, or a file in a worktree.
    dir.join(".git").exists()
        && std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|manifest| {
            manifest
                .lines()
                .any(|line| line.replace(' ', "") == "name=\"rustemudroid\"")
        })
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("git: {error}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if output.status.success() {
        Ok(text)
    } else {
        Err(format!("git {}: {}", args.join(" "), text.trim()))
    }
}

/// Cargo: the one on the PATH, else the one of the usual installation.
fn cargo() -> PathBuf {
    let name = if cfg!(windows) { "cargo.exe" } else { "cargo" };
    let on_path = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    });
    let home = || {
        std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                    .map(|home| PathBuf::from(home).join(".cargo"))
            })
            .map(|dir| dir.join("bin").join(name))
            .filter(|candidate| candidate.is_file())
    };
    on_path.or_else(home).unwrap_or_else(|| PathBuf::from(name))
}

/// The build the checkout's launcher runs.
pub(crate) fn build_args(checkout: &Checkout) -> Vec<String> {
    let mut args = vec!["build".to_owned(), "--locked".to_owned()];
    if checkout.release {
        args.push("--release".to_owned());
    }
    args.extend(["--features".to_owned(), "ui".to_owned()]);
    args.push("--target-dir".to_owned());
    args.push(checkout.target_dir.to_string_lossy().replace('\\', "/"));
    args
}

/// The files changed in the copy (tracked ones only: new files of the
/// person do not stop a pull that does not touch them).
pub(crate) fn changes(root: &Path) -> Result<Vec<String>, String> {
    Ok(
        git(root, &["status", "--porcelain", "--untracked-files=no"])?
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// What the update of a checkout tells as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Pulling,
    /// The last line Cargo printed.
    Building(String),
}

/// Brings the copy up to date and builds it; `program` is the running
/// executable, which the build replaces (on Windows it is renamed first to
/// `rustemudroid.previous.exe`, and put back when the build fails).
pub(crate) fn update(
    checkout: &Checkout,
    program: &Path,
    l: Locale,
    progress: impl Fn(Progress),
) -> Result<(), String> {
    let changed = changes(&checkout.root)?;
    if !changed.is_empty() {
        return Err(format!(
            "{}\n{}",
            l.pick(
                "A cópia do código tem mudanças que não estão em um commit. Guarde-as (commit ou stash) e atualize de novo:",
                "The copy of the source code has changes that are not committed. Commit or stash them and update again:",
                "La copia del código tiene cambios sin commit. Guárdalos (commit o stash) y vuelve a actualizar:",
            ),
            changed
                .iter()
                .take(8)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    progress(Progress::Pulling);
    git(&checkout.root, &["pull", "--ff-only"])?;
    let previous = super::install::previous_of(program);
    // Windows does not let the build write over a running program.
    #[cfg(windows)]
    let moved = {
        let _ = std::fs::remove_file(&previous);
        std::fs::rename(program, &previous)
            .map_err(|error| format!("{}: {error}", program.display()))?;
        true
    };
    #[cfg(not(windows))]
    let moved = false;
    let result = build(checkout, &progress);
    if moved && (result.is_err() || !program.exists()) {
        let _ = std::fs::rename(&previous, program);
    }
    result
}

fn build(checkout: &Checkout, progress: &impl Fn(Progress)) -> Result<(), String> {
    let mut command = Command::new(cargo());
    command
        .args(build_args(checkout))
        .current_dir(&checkout.root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: no console pops up over the window.
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn().map_err(|error| format!("cargo: {error}"))?;
    let mut tail = std::collections::VecDeque::new();
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let line = line.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            progress(Progress::Building(line.clone()));
            tail.push_back(line);
            if tail.len() > 12 {
                tail.pop_front();
            }
        }
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "cargo build: {status}\n{}",
            Vec::from(tail).join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(dir: &Path) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"rustemudroid\"\nversion = \"1.0.0\"\n",
        )
        .unwrap();
    }

    #[test]
    fn a_program_built_inside_a_copy_of_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("RustEmuDroid");
        source(&root);
        let exe = root
            .join("target")
            .join("integrado")
            .join("release")
            .join("rustemudroid.exe");
        let found = detect(&exe).unwrap();
        assert_eq!(found.root, root);
        assert_eq!(found.target_dir, Path::new("target").join("integrado"));
        assert!(found.release);
        assert_eq!(
            build_args(&found),
            [
                "build",
                "--locked",
                "--release",
                "--features",
                "ui",
                "--target-dir",
                "target/integrado"
            ]
        );
        let debug = detect(&root.join("target").join("debug").join("rustemudroid")).unwrap();
        assert_eq!(debug.target_dir, Path::new("target"));
        assert!(!debug.release);
        assert!(!build_args(&debug).contains(&"--release".to_owned()));
    }

    #[test]
    fn a_program_elsewhere_is_not_a_checkout() {
        let dir = tempfile::tempdir().unwrap();
        // A release extracted into a folder.
        assert_eq!(detect(&dir.path().join("rustemudroid.exe")), None);
        assert_eq!(
            detect(&dir.path().join("release").join("rustemudroid.exe")),
            None
        );
        // Another project's checkout.
        let other = dir.path().join("other");
        std::fs::create_dir_all(other.join(".git")).unwrap();
        std::fs::write(other.join("Cargo.toml"), "[package]\nname = \"other\"\n").unwrap();
        assert_eq!(
            detect(&other.join("target").join("release").join("rustemudroid")),
            None
        );
        // A copy without Git.
        let plain = dir.path().join("plain");
        source(&plain);
        std::fs::remove_dir(plain.join(".git")).unwrap();
        assert_eq!(
            detect(&plain.join("target").join("release").join("rustemudroid")),
            None
        );
    }

    #[test]
    fn local_changes_stop_the_update() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            status.is_ok_and(|status| status.success())
        };
        if !run(&["init", "-q"]) {
            // No Git on this computer.
            return;
        }
        assert!(run(&["config", "user.email", "test@example.invalid"]));
        assert!(run(&["config", "user.name", "test"]));
        assert!(run(&["config", "commit.gpgsign", "false"]));
        std::fs::write(root.join("a.txt"), "1").unwrap();
        assert!(run(&["add", "a.txt"]));
        assert!(run(&["commit", "-q", "-m", "first"]));
        assert_eq!(changes(root), Ok(vec![]));
        // A new file of the person's own does not count.
        std::fs::write(root.join("mine.txt"), "x").unwrap();
        assert_eq!(changes(root), Ok(vec![]));
        std::fs::write(root.join("a.txt"), "2").unwrap();
        assert_eq!(changes(root).unwrap().len(), 1);
        let program = root.join("rustemudroid.exe");
        let checkout = Checkout {
            root: root.to_owned(),
            target_dir: "target".into(),
            release: true,
        };
        let error = update(&checkout, &program, Locale::EnUs, |_| {}).unwrap_err();
        assert!(error.contains("a.txt"), "{error}");
    }

    /// A small program named rustemudroid in a Git copy with a remote: the
    /// running one is updated with a pull and a build while it runs.
    /// `cargo test --features ui updating_a_running_checkout -- --ignored`
    #[test]
    #[ignore = "builds a small project with Cargo"]
    fn updating_a_running_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin");
        let copy = dir.path().join("copy");
        std::fs::create_dir_all(origin.join("src")).unwrap();
        let git = |at: &Path, args: &[&str]| {
            let output = Command::new("git")
                .arg("-C")
                .arg(at)
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "git {args:?}: {output:?}");
        };
        let program = |word: &str| {
            format!(
                "fn main() {{\n    println!(\"{word}\");\n    if std::env::args().nth(1).as_deref() == Some(\"wait\") {{\n        std::thread::sleep(std::time::Duration::from_secs(120));\n    }}\n}}\n"
            )
        };
        std::fs::write(
            origin.join("Cargo.toml"),
            "[package]\nname = \"rustemudroid\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\n[features]\nui = []\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(origin.join("src").join("main.rs"), program("one")).unwrap();
        let status = Command::new(cargo())
            .args(["generate-lockfile", "--offline"])
            .current_dir(&origin)
            .status()
            .unwrap();
        assert!(status.success());
        git(&origin, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "test@example.invalid"),
            ("user.name", "test"),
            ("commit.gpgsign", "false"),
        ] {
            git(&origin, &["config", key, value]);
        }
        std::fs::write(origin.join(".gitignore"), "target/\n").unwrap();
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "-q", "-m", "one"]);
        let status = Command::new("git")
            .arg("clone")
            .arg("-q")
            .arg(&origin)
            .arg(&copy)
            .status()
            .unwrap();
        assert!(status.success());
        let exe = copy
            .join("target")
            .join("integrado")
            .join("release")
            .join(if cfg!(windows) {
                "rustemudroid.exe"
            } else {
                "rustemudroid"
            });
        let checkout = detect(&exe).unwrap();
        assert_eq!(checkout.root, copy);
        build(&checkout, &|_| {}).unwrap();
        let said = |exe: &Path| {
            String::from_utf8(Command::new(exe).output().unwrap().stdout)
                .unwrap()
                .trim()
                .to_owned()
        };
        assert_eq!(said(&exe), "one");
        let mut running = Command::new(&exe)
            .arg("wait")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::fs::write(origin.join("src").join("main.rs"), program("two")).unwrap();
        git(&origin, &["commit", "-q", "-am", "two"]);
        let lines = std::sync::Mutex::new(Vec::new());
        let result = update(&checkout, &exe, Locale::EnUs, |progress| {
            lines.lock().unwrap().push(progress)
        });
        running.kill().ok();
        running.wait().ok();
        result.unwrap();
        assert_eq!(said(&exe), "two");
        assert_eq!(lines.lock().unwrap()[0], Progress::Pulling);
        if cfg!(windows) {
            assert_eq!(said(&super::super::install::previous_of(&exe)), "one");
        }
        // Changes of one's own stop the next update before anything runs.
        std::fs::write(copy.join("src").join("main.rs"), program("mine")).unwrap();
        assert!(update(&checkout, &exe, Locale::EnUs, |_| {}).is_err());
        assert_eq!(said(&exe), "two");
    }
}
