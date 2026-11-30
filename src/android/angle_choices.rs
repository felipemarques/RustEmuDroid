//! Android's per-app OpenGL ES driver choices that game profiles write, and
//! the record of the ones the client wrote.
//!
//! Android keeps one list of packages and a parallel list of drivers
//! (`guest-angle.sh`). The client adds `angle` for the games whose profile
//! asks for it and for games built on an engine that refuses Android's own
//! driver (its library in the APK, `guest-engine-scan.sh`). It takes a choice
//! back when the game is switched off or its profile asks for Android's own
//! driver, and also when the game no longer has a profile, but then only for
//! a choice the client itself added: those packages are kept in a file next
//! to the virtual device, so a choice set by hand is never removed.
//!
//! The scan reads the list of names at the end of each APK. What it found is
//! kept next to the virtual device too, per install folder (a new folder for
//! each update), so a boot reads only the apps installed or updated since:
//! the first read of large games after a boot took 13 s, a known one costs
//! one package query.

use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use crate::game_profiles::valid_package;

/// The packages whose `angle` choice this client added, one per line.
const RECORD: &str = "rustemudroid-angle-choices-v1";
/// `Y folder` or `N folder` for each install folder the scan looked at.
const SCANNED: &str = "rustemudroid-engine-scan-v1";
/// The library of the engine whose games refuse Android's own OpenGL ES
/// driver and start with ANGLE.
pub(crate) const ENGINE_LIBRARY: &str = "libUE4.so";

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

/// The install folders already looked at: whether each has the library.
fn known_folders(avd: &Path) -> Vec<(bool, String)> {
    fs::read_to_string(avd.join(SCANNED))
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    let (verdict, folder) = line.trim().split_once(' ')?;
                    let found = match verdict {
                        "Y" => true,
                        "N" => false,
                        _ => return None,
                    };
                    valid_folder(folder).then(|| (found, folder.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The guest script that looks at those of `packages` (every app the user
/// installed when empty) for the engine's library, skipping `known` folders.
fn scan_script(packages: &[String], known: &[(bool, String)]) -> String {
    let known: Vec<String> = known
        .iter()
        .map(|(found, folder)| format!("{}:{folder}", if *found { 'Y' } else { 'N' }))
        .collect();
    format!(
        "pkgs='{}'\nlib='{ENGINE_LIBRARY}'\nknown='{}'\n{}",
        packages.join(" "),
        known.join(" "),
        include_str!("../../android/guest-engine-scan.sh")
    )
}

/// The packages, with their install folder, that the scan printed, and
/// whether each has the library.
fn scanned(output: &str) -> Vec<(bool, String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let found = match fields.next()? {
                "Y" => true,
                "N" => false,
                _ => return None,
            };
            let package = fields.next().filter(|package| valid_package(package))?;
            let folder = fields.next().filter(|folder| valid_folder(folder))?;
            Some((found, package.to_owned(), folder.to_owned()))
        })
        .collect()
}

/// Those of `packages` (every app the user installed when empty) whose APKs
/// carry the library of the engine that refuses Android's own driver.
/// `shell` runs a script in Android and may take a while; `None` when it
/// failed. The folders looked at are kept for the next scan.
pub(crate) fn scan(
    shell: &mut dyn FnMut(&str) -> Option<String>,
    avd: &Path,
    packages: &[String],
) -> Option<BTreeSet<String>> {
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
            .map(|(found, _, folder)| (*found, folder.clone())),
    );
    keep.sort_by(|a, b| a.1.cmp(&b.1));
    keep.dedup_by(|a, b| a.1 == b.1);
    let lines: Vec<String> = keep
        .iter()
        .map(|(found, folder)| format!("{} {folder}", if *found { 'Y' } else { 'N' }))
        .collect();
    let _ = write_lines(&avd.join(SCANNED), lines.iter().map(String::as_str));
    Some(
        results
            .into_iter()
            .filter(|(found, _, _)| *found)
            .map(|(_, package, _)| package)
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
        let mut sent = Vec::new();
        let mut shell = |script: &str| {
            sent.push(script.to_owned());
            Some(format!(
                "Y org.example.game {game}\r\nN org.example.other {other}\r\nY bad /system/app/x\r\nWarning: x\n"
            ))
        };
        let found = scan(&mut shell, avd.path(), &[]).unwrap();
        assert_eq!(found, BTreeSet::from(["org.example.game".to_owned()]));
        // The next scan passes both folders as known.
        scan(&mut shell, avd.path(), &[]).unwrap();
        assert!(sent[0].starts_with("pkgs=''\nlib='libUE4.so'\nknown=''\n"));
        assert!(sent[1].contains(&format!("known='N:{other} Y:{game}'")));
        // The other app is updated: its old folder is forgotten.
        let updated = "/data/app/~~New==/org.example.other-new==";
        let mut shell = |_: &str| {
            Some(format!(
                "Y org.example.game {game}\nY org.example.other {updated}\n"
            ))
        };
        let found = scan(&mut shell, avd.path(), &[]).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            known_folders(avd.path()),
            [(true, updated.to_owned()), (true, game.to_owned())]
        );
        // A scan of one app keeps the others.
        let third = "/data/app/~~T==/org.example.third-t==";
        let mut shell = |script: &str| {
            assert!(script.starts_with("pkgs='org.example.third'\n"));
            Some(format!("N org.example.third {third}\n"))
        };
        let found = scan(&mut shell, avd.path(), &["org.example.third".to_owned()]).unwrap();
        assert!(found.is_empty());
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
