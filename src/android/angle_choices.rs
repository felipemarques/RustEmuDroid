//! Android's per-app OpenGL ES driver choices that game profiles write, and
//! the record of the ones the client wrote.
//!
//! Android keeps one list of packages and a parallel list of drivers
//! (`guest-angle.sh`). The client adds `angle` for the games whose profile
//! asks for it, for games built on an engine that needs ANGLE (its library in
//! the APK, `guest-engine-scan.sh`) and, when the instance asks for OpenGL ES
//! 3.2, for every app the user installed. It takes a choice back when the
//! game is switched off or its profile asks for Android's own driver, and
//! also when the game no longer has a reason for it, but then only for a
//! choice the client itself added: those packages are kept in a file next to
//! the virtual device, so a choice set by hand is never removed.
//!
//! The scan reads the list of names at the end of each APK. What it found is
//! kept next to the virtual device too, per install folder (a new folder for
//! each update), so a boot reads only the apps installed or updated since:
//! the first read of large games after a boot took 13 s, a known one costs
//! one package query.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use crate::game_profiles::valid_package;

/// The packages whose `angle` choice this client added, one per line.
const RECORD: &str = "rustemudroid-angle-choices-v1";
/// `mark folder` for each install folder the scan looked at (`Engine::mark`).
const SCANNED: &str = "rustemudroid-engine-scan-v2";
/// The record of the scans before the engine's fifth version was looked for
/// (`Y` or `N`): removed, its folders are read again once.
const SCANNED_BEFORE: &str = "rustemudroid-engine-scan-v1";

/// The engine library an app's APKs carry, as far as the client cares.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Engine {
    /// None of the libraries below.
    #[default]
    None,
    /// The library of a widely used engine's fourth version: these games
    /// refuse Android's own OpenGL ES driver because of how they ask for a
    /// context, and start with ANGLE.
    Fourth,
    /// The library of the same engine's fifth version: its games draw with
    /// Vulkan, or ask for OpenGL ES 3.2 when the generic settings they pick
    /// for an unknown phone model turn Vulkan off. Android's own driver
    /// offers 3.1.
    Fifth,
}

impl Engine {
    /// The libraries looked for, in order, with their marks.
    const LIBRARIES: [(Self, &'static str); 2] =
        [(Self::Fourth, "libUE4.so"), (Self::Fifth, "libUnreal.so")];

    fn mark(self) -> char {
        match self {
            Self::None => 'N',
            Self::Fourth => '4',
            Self::Fifth => '5',
        }
    }

    fn from_mark(mark: &str) -> Option<Self> {
        [Self::None, Self::Fourth, Self::Fifth]
            .into_iter()
            .find(|engine| mark.len() == 1 && mark.starts_with(engine.mark()))
    }
}

/// What the guest script did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The table was left to its owner (it was malformed or half written,
    /// or this Android has no ANGLE): nothing was looked at.
    Skipped,
    Unchanged,
    Applied {
        added: Vec<String>,
        removed: Vec<String>,
    },
}

fn record_path(avd: &Path) -> PathBuf {
    avd.join(RECORD)
}

/// The packages whose choice this client added in this virtual device.
pub(crate) fn record(avd: &Path) -> BTreeSet<String> {
    fs::read_to_string(record_path(avd))
        .map(|text| {
            text.lines()
                .map(str::trim)
                .filter(|package| valid_package(package))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn save(avd: &Path, packages: &BTreeSet<String>) -> io::Result<()> {
    write_lines(&record_path(avd), packages.iter().map(String::as_str))
}

/// Replaces `path` with `lines`; removes it when there is none.
fn write_lines<'a>(path: &Path, lines: impl Iterator<Item = &'a str>) -> io::Result<()> {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    if text.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    fs::write(file.path(), text)?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// The guest script that sets ANGLE for `angle` and takes it back for `back`
/// (package names, checked by `game_profiles`).
pub(crate) fn script(angle: &[String], back: &[String]) -> String {
    format!(
        "add='{}'\nremove='{}'\n{}",
        angle.join(" "),
        back.join(" "),
        include_str!("../../android/guest-angle.sh")
    )
}

/// An install folder of an app, as Android names it: only characters that
/// need no quoting in its shell.
fn valid_folder(folder: &str) -> bool {
    folder.starts_with("/data/app/")
        && folder.len() <= 512
        && !folder.contains("/../")
        && folder.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~' | '=' | '+')
        })
}

/// The install folders already looked at, with what each has.
fn known_folders(avd: &Path) -> Vec<(Engine, String)> {
    fs::read_to_string(avd.join(SCANNED))
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    let (mark, folder) = line.trim().split_once(' ')?;
                    let engine = Engine::from_mark(mark)?;
                    valid_folder(folder).then(|| (engine, folder.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The guest script that looks at those of `packages` (every app the user
/// installed when empty) for the engines' libraries, skipping `known` folders.
fn scan_script(packages: &[String], known: &[(Engine, String)]) -> String {
    let libraries: Vec<String> = Engine::LIBRARIES
        .iter()
        .map(|(engine, library)| format!("{}:{library}", engine.mark()))
        .collect();
    let known: Vec<String> = known
        .iter()
        .map(|(engine, folder)| format!("{}:{folder}", engine.mark()))
        .collect();
    format!(
        "pkgs='{}'
libs='{}'
known='{}'
{}",
        packages.join(" "),
        libraries.join(" "),
        known.join(" "),
        include_str!("../../android/guest-engine-scan.sh")
    )
}

/// The packages, with their install folder, that the scan printed, and what
/// each has.
fn scanned(output: &str) -> Vec<(Engine, String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let engine = Engine::from_mark(fields.next()?)?;
            let package = fields.next().filter(|package| valid_package(package))?;
            let folder = fields.next().filter(|folder| valid_folder(folder))?;
            Some((engine, package.to_owned(), folder.to_owned()))
        })
        .collect()
}

/// Those of `packages` (every app when empty) that the user installed, with
/// the engine library their APKs carry. `shell` runs a script in Android and
/// may take a while; `None` when it failed. The folders looked at are kept
/// for the next scan.
pub(crate) fn scan(
    shell: &mut dyn FnMut(&str) -> Option<String>,
    avd: &Path,
    packages: &[String],
) -> Option<BTreeMap<String, Engine>> {
    let known = known_folders(avd);
    let results = scanned(&shell(&scan_script(packages, &known))?);
    // A full scan lists every app: a folder it did not print is gone.
    let mut keep = if packages.is_empty() {
        Vec::new()
    } else {
        known
    };
    keep.extend(
        results
            .iter()
            .map(|(engine, _, folder)| (*engine, folder.clone())),
    );
    keep.sort_by(|a, b| a.1.cmp(&b.1));
    keep.dedup_by(|a, b| a.1 == b.1);
    let lines: Vec<String> = keep
        .iter()
        .map(|(engine, folder)| format!("{} {folder}", engine.mark()))
        .collect();
    if write_lines(&avd.join(SCANNED), lines.iter().map(String::as_str)).is_ok() {
        let _ = fs::remove_file(avd.join(SCANNED_BEFORE));
    }
    Some(
        results
            .into_iter()
            .map(|(engine, package, _)| (package, engine))
            .collect(),
    )
}

fn outcome(output: &str) -> Outcome {
    let mut lines = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    match lines.next() {
        Some("unchanged") => Outcome::Unchanged,
        Some("applied") => {
            let (mut added, mut removed) = (Vec::new(), Vec::new());
            for line in lines {
                if let Some(package) = line.strip_prefix('+').filter(|p| valid_package(p)) {
                    added.push(package.to_owned());
                } else if let Some(package) = line.strip_prefix('-').filter(|p| valid_package(p)) {
                    removed.push(package.to_owned());
                }
            }
            Outcome::Applied { added, removed }
        }
        _ => Outcome::Skipped,
    }
}

/// Sets ANGLE for `angle`, takes it back for `back` and for the packages
/// this client added before that are no longer in `angle` (the complete list
/// of what the profiles ask for), and keeps the record. `shell` runs a script
/// in Android; `None` when it failed.
pub(crate) fn apply(
    shell: &mut dyn FnMut(&str) -> Option<String>,
    avd: &Path,
    angle: &[String],
    back: &[String],
) -> Option<Outcome> {
    let mut remove: BTreeSet<String> = back.iter().cloned().collect();
    remove.extend(record(avd));
    remove.retain(|package| !angle.contains(package));
    run(shell, avd, angle, &remove.into_iter().collect::<Vec<_>>())
}

/// Sets ANGLE for one more `package` while Android runs, and records it when
/// it was added. Leaves every other choice as it is.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
pub(crate) fn add(
    shell: &mut dyn FnMut(&str) -> Option<String>,
    avd: &Path,
    package: &str,
) -> Option<Outcome> {
    run(shell, avd, &[package.to_owned()], &[])
}

fn run(
    shell: &mut dyn FnMut(&str) -> Option<String>,
    avd: &Path,
    angle: &[String],
    remove: &[String],
) -> Option<Outcome> {
    if angle.is_empty() && remove.is_empty() {
        return Some(Outcome::Unchanged);
    }
    let outcome = outcome(&shell(&script(angle, remove))?);
    if outcome != Outcome::Skipped {
        let mut ours = record(avd);
        // A package asked back is no longer the client's choice: it was
        // removed, or someone set another driver for it meanwhile.
        for package in remove {
            ours.remove(package);
        }
        if let Outcome::Applied { added, .. } = &outcome {
            ours.extend(added.iter().cloned());
        }
        // Without the record a choice stays in Android, as before v0.32.0.
        let _ = save(avd, &ours);
    }
    Some(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Android's two lists, and the shell that runs the guest script's logic.
    #[derive(Default)]
    struct Table {
        entries: Vec<(String, String)>,
        scripts: usize,
    }

    impl Table {
        fn with(entries: &[(&str, &str)]) -> Self {
            Self {
                entries: entries
                    .iter()
                    .map(|&(package, driver)| (package.into(), driver.into()))
                    .collect(),
                scripts: 0,
            }
        }

        /// What `guest-angle.sh` does with its `add` and `remove` lines.
        fn run(&mut self, script: &str) -> Option<String> {
            self.scripts += 1;
            let line = |key: &str| {
                script
                    .lines()
                    .find_map(|line| line.strip_prefix(key))
                    .map(|value| value.trim_matches('\'').to_owned())
                    .unwrap()
            };
            let (add, remove) = (line("add="), line("remove="));
            let mut report = Vec::new();
            let before = self.entries.len();
            self.entries.retain(|(package, driver)| {
                let gone = driver == "angle" && remove.split(' ').any(|p| p == package);
                if gone {
                    report.push(format!("-{package}"));
                }
                !gone
            });
            let mut changed = self.entries.len() != before;
            for package in add.split_whitespace() {
                if self.entries.iter().all(|(known, _)| known != package) {
                    self.entries.push((package.into(), "angle".into()));
                    report.insert(0, format!("+{package}"));
                    changed = true;
                }
            }
            Some(if changed {
                format!("applied\n{}\n", report.join("\n"))
            } else {
                "unchanged\n".into()
            })
        }

        fn driver(&self, package: &str) -> Option<&str> {
            self.entries
                .iter()
                .find(|(known, _)| known == package)
                .map(|(_, driver)| driver.as_str())
        }
    }

    fn list(packages: &[&str]) -> Vec<String> {
        packages.iter().map(|&package| package.to_owned()).collect()
    }

    #[test]
    fn the_scripts_output_is_read() {
        assert_eq!(outcome(""), Outcome::Skipped);
        assert_eq!(outcome("unchanged\n"), Outcome::Unchanged);
        assert_eq!(
            outcome("applied\r\n+org.example.a\r\n-org.example.b\r\n+not a package\r\n"),
            Outcome::Applied {
                added: list(&["org.example.a"]),
                removed: list(&["org.example.b"]),
            }
        );
        let script = script(&list(&["a.b"]), &list(&["c.d", "e.f"]));
        assert!(script.starts_with("add='a.b'\nremove='c.d e.f'\n"));
        assert!(script.contains("echo unchanged"));
    }

    #[test]
    fn the_scan_reads_each_install_folder_once() {
        let avd = tempfile::tempdir().unwrap();
        let game = "/data/app/~~V51W==/org.example.game-OPZV_tg==";
        let other = "/data/app/~~Ab-c==/org.example.other-x~y==";
        let fifth = "/data/app/~~F5==/org.example.fifth-f==";
        // A record of the earlier scan, which did not look for the fifth version.
        fs::write(
            avd.path().join(SCANNED_BEFORE),
            format!(
                "N {fifth}
"
            ),
        )
        .unwrap();
        let mut sent = Vec::new();
        let mut shell = |script: &str| {
            sent.push(script.to_owned());
            Some(format!(
                "4 org.example.game {game}
N org.example.other {other}
5 org.example.fifth {fifth}
Y old /data/app/x
4 bad /system/app/x
Warning: x
"
            ))
        };
        let found = scan(&mut shell, avd.path(), &[]).unwrap();
        assert_eq!(
            found,
            BTreeMap::from([
                ("org.example.fifth".to_owned(), Engine::Fifth),
                ("org.example.game".to_owned(), Engine::Fourth),
                ("org.example.other".to_owned(), Engine::None),
            ])
        );
        assert!(!avd.path().join(SCANNED_BEFORE).exists());
        // The next scan passes every folder as known.
        scan(&mut shell, avd.path(), &[]).unwrap();
        assert!(sent[0].starts_with(
            "pkgs=''
libs='4:libUE4.so 5:libUnreal.so'
known=''
"
        ));
        assert!(sent[1].contains(&format!("known='N:{other} 5:{fifth} 4:{game}'")));
        // The other app is updated: its old folder is forgotten.
        let updated = "/data/app/~~New==/org.example.other-new==";
        let mut shell = |_: &str| {
            Some(format!(
                "4 org.example.game {game}
4 org.example.other {updated}
"
            ))
        };
        let found = scan(&mut shell, avd.path(), &[]).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            known_folders(avd.path()),
            [
                (Engine::Fourth, updated.to_owned()),
                (Engine::Fourth, game.to_owned())
            ]
        );
        // A scan of one app keeps the others.
        let third = "/data/app/~~T==/org.example.third-t==";
        let mut shell = |script: &str| {
            assert!(script.starts_with(
                "pkgs='org.example.third'
"
            ));
            Some(format!(
                "N org.example.third {third}
"
            ))
        };
        let found = scan(&mut shell, avd.path(), &["org.example.third".to_owned()]).unwrap();
        assert_eq!(found.get("org.example.third"), Some(&Engine::None));
        assert_eq!(known_folders(avd.path()).len(), 3);
        assert_eq!(scan(&mut |_| None, avd.path(), &[]), None);
        assert_eq!(known_folders(avd.path()).len(), 3);
        assert!(!valid_folder("/data/app/x y"));
        assert!(!valid_folder("/data/app/x'y"));
        assert!(!valid_folder("/data/app/../x"));
    }

    #[test]
    fn a_choice_the_client_added_is_taken_back_when_its_profile_goes() {
        let avd = tempfile::tempdir().unwrap();
        let mut android = Table::with(&[("org.example.byhand", "angle")]);
        let mut shell = |script: &str| android.run(script);
        // A profile asks for ANGLE; the hand-set entry is already there.
        let first = apply(
            &mut shell,
            avd.path(),
            &list(&["org.example.game", "org.example.byhand"]),
            &[],
        )
        .unwrap();
        assert_eq!(
            first,
            Outcome::Applied {
                added: list(&["org.example.game"]),
                removed: vec![],
            }
        );
        assert_eq!(
            record(avd.path()),
            BTreeSet::from(["org.example.game".to_owned()])
        );
        // Same table at the next boot: nothing changes.
        let again = apply(
            &mut shell,
            avd.path(),
            &list(&["org.example.game", "org.example.byhand"]),
            &[],
        );
        assert_eq!(again, Some(Outcome::Unchanged));
        // Both entries leave the user's file: only the client's choice goes.
        let gone = apply(&mut shell, avd.path(), &[], &[]).unwrap();
        assert_eq!(
            gone,
            Outcome::Applied {
                added: vec![],
                removed: list(&["org.example.game"]),
            }
        );
        assert!(record(avd.path()).is_empty());
        assert!(!avd.path().join(RECORD).exists());
        assert_eq!(android.driver("org.example.byhand"), Some("angle"));
        assert_eq!(android.driver("org.example.game"), None);
        // Nothing recorded and nothing asked: no script runs.
        let runs = android.scripts;
        let mut shell = |script: &str| android.run(script);
        assert_eq!(
            apply(&mut shell, avd.path(), &[], &[]),
            Some(Outcome::Unchanged)
        );
        assert_eq!(android.scripts, runs);
    }

    #[test]
    fn a_choice_changed_by_hand_leaves_the_record_and_stays() {
        let avd = tempfile::tempdir().unwrap();
        let mut android = Table::default();
        apply(
            &mut |script| android.run(script),
            avd.path(),
            &list(&["org.example.game"]),
            &[],
        )
        .unwrap();
        // Someone sets Android's own driver for the game by hand.
        android.entries[0].1 = "native".into();
        let outcome = apply(&mut |script| android.run(script), avd.path(), &[], &[]);
        assert_eq!(outcome, Some(Outcome::Unchanged));
        assert_eq!(android.driver("org.example.game"), Some("native"));
        assert!(record(avd.path()).is_empty());
    }

    #[test]
    fn a_choice_added_while_android_runs_leaves_the_others() {
        let avd = tempfile::tempdir().unwrap();
        let mut android = Table::default();
        apply(
            &mut |script| android.run(script),
            avd.path(),
            &list(&["org.example.first"]),
            &[],
        )
        .unwrap();
        let added = add(
            &mut |script| android.run(script),
            avd.path(),
            "org.example.engine",
        );
        assert_eq!(
            added,
            Some(Outcome::Applied {
                added: list(&["org.example.engine"]),
                removed: vec![],
            })
        );
        assert_eq!(android.driver("org.example.first"), Some("angle"));
        assert_eq!(record(avd.path()).len(), 2);
        // Already there: nothing to restart the game for.
        let again = add(
            &mut |script| android.run(script),
            avd.path(),
            "org.example.engine",
        );
        assert_eq!(again, Some(Outcome::Unchanged));
    }

    #[test]
    fn a_skipped_or_failed_script_keeps_the_record() {
        let avd = tempfile::tempdir().unwrap();
        save(avd.path(), &BTreeSet::from(["org.example.game".to_owned()])).unwrap();
        let mut sent = String::new();
        let skipped = apply(
            &mut |script| {
                sent = script.to_owned();
                Some(String::new())
            },
            avd.path(),
            &[],
            &[],
        );
        assert_eq!(skipped, Some(Outcome::Skipped));
        assert!(sent.contains("remove='org.example.game'"));
        assert_eq!(apply(&mut |_| None, avd.path(), &[], &[]), None);
        assert_eq!(record(avd.path()).len(), 1);
        // A package asked for again is not asked back.
        let mut sent = String::new();
        apply(
            &mut |script| {
                sent = script.to_owned();
                Some("unchanged".into())
            },
            avd.path(),
            &list(&["org.example.game"]),
            &list(&["org.example.game"]),
        );
        assert!(sent.contains("remove=''"));
        assert_eq!(record(avd.path()).len(), 1);
    }
}
