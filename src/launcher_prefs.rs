//! The desktop client's preferences, `launcher.json` in the data directory.
//!
//! A file that exists but cannot be read is never replaced by defaults behind
//! the user's back: it names the runtime and the profile, so starting without
//! it boots another Android. The caller shows [`Unreadable::message`] and
//! waits for the user, who either fixes the file or starts over, in which case
//! [`Unreadable::set_aside`] keeps the old file under another name.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::locale::Locale;

pub(crate) const FILE: &str = "launcher.json";

/// `launcher.json` exists but cannot be used.
#[derive(Debug)]
pub(crate) struct Unreadable {
    pub(crate) path: PathBuf,
    problem: Problem,
}

#[derive(Debug)]
enum Problem {
    Io(io::Error),
    Json {
        line: usize,
        column: usize,
        detail: String,
        /// A backslash that does not start a JSON escape, as in a Windows
        /// path written with single backslashes.
        bad_escape: bool,
    },
}

/// The file's bytes, or `None` when there is no file yet.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, Unreadable> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Unreadable {
            path: path.to_owned(),
            problem: Problem::Io(error),
        }),
    }
}

/// The command line does not use the preferences, but refuses to work on a
/// data directory whose preferences are broken, as the desktop client does.
pub(crate) fn check(path: &Path) -> Result<(), Unreadable> {
    let Some(bytes) = read(path)? else {
        return Ok(());
    };
    serde_json::from_slice::<serde_json::Value>(&bytes)
        .map(drop)
        .map_err(|error| Unreadable::json(path, &error))
}

impl Unreadable {
    pub(crate) fn json(path: &Path, error: &serde_json::Error) -> Self {
        let (line, column) = (error.line(), error.column());
        let full = error.to_string();
        let detail = full
            .strip_suffix(&format!(" at line {line} column {column}"))
            .unwrap_or(&full)
            .to_owned();
        Self {
            path: path.to_owned(),
            problem: Problem::Json {
                line,
                column,
                bad_escape: detail.contains("escape"),
                detail,
            },
        }
    }

    /// The language saved in the file, when it can still be found.
    pub(crate) fn saved_locale(&self) -> Option<Locale> {
        saved_locale(&fs::read(&self.path).ok()?)
    }

    /// The position of the parse error, when the file was read.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn position(&self) -> Option<(usize, usize)> {
        match self.problem {
            Problem::Json { line, column, .. } => Some((line, column)),
            Problem::Io(_) => None,
        }
    }

    /// What happened and what the user can do in the desktop client.
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn message(&self, locale: Locale) -> String {
        format!(
            "{}\n\n{}",
            self.describe(locale),
            locale.pick(
                "O Android não foi iniciado: sem essas configurações ele usaria outro motor e outro perfil. Corrija o arquivo e tente de novo, ou comece de novo com as configurações padrão (o arquivo atual é guardado com outro nome).",
                "Android was not started: without these settings it would use another engine and another profile. Fix the file and try again, or start over with the default settings (the current file is kept under another name).",
                "Android no se ha iniciado: sin esta configuración usaría otro motor y otro perfil. Corrige el archivo y vuelve a intentarlo, o empieza de nuevo con la configuración predeterminada (el archivo actual se guarda con otro nombre).",
            )
        )
    }

    /// The same for a command run in a terminal.
    pub(crate) fn cli_message(&self, locale: Locale) -> String {
        format!(
            "{}\n\n{}",
            self.describe(locale),
            locale.pick(
                "Nada foi iniciado. Corrija o arquivo, ou mova-o para outro lugar para começar com as configurações padrão, e execute o comando de novo.",
                "Nothing was started. Fix the file, or move it elsewhere to start with the default settings, and run the command again.",
                "No se ha iniciado nada. Corrige el archivo, o muévelo a otro lugar para empezar con la configuración predeterminada, y vuelve a ejecutar el comando.",
            )
        )
    }

    fn describe(&self, locale: Locale) -> String {
        let headline = locale.pick(
            "O RustEmuDroid não conseguiu ler o arquivo de configurações:",
            "RustEmuDroid could not read its settings file:",
            "RustEmuDroid no ha podido leer su archivo de configuración:",
        );
        let reason = match &self.problem {
            Problem::Io(error) => error.to_string(),
            Problem::Json {
                line,
                column,
                detail,
                ..
            } => format!(
                "{} {line}, {} {column}: {detail}",
                locale.pick("Linha", "Line", "Línea"),
                locale.pick("coluna", "column", "columna"),
            ),
        };
        let mut message = format!("{headline}\n{}\n\n{reason}", self.path.display());
        if matches!(
            self.problem,
            Problem::Json {
                bad_escape: true,
                ..
            }
        ) {
            message.push_str("\n\n");
            message.push_str(locale.pick(
                "Em caminhos do Windows dentro do arquivo, escreva cada barra invertida duas vezes (C:\\\\Users\\\\...) ou use barras normais (C:/Users/...).",
                "In Windows paths inside the file, write each backslash twice (C:\\\\Users\\\\...) or use forward slashes (C:/Users/...).",
                "En las rutas de Windows dentro del archivo, escribe cada barra invertida dos veces (C:\\\\Users\\\\...) o usa barras normales (C:/Users/...).",
            ));
        }
        message
    }

    /// Moves the file to `launcher.json.bad-<UTC time>` next to it and
    /// returns the new path. Nothing is deleted.
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    pub(crate) fn set_aside(&self) -> io::Result<PathBuf> {
        let stamp = utc_stamp(SystemTime::now());
        let name = self
            .path
            .file_name()
            .map_or_else(|| FILE.into(), |name| name.to_string_lossy().into_owned());
        let mut target = self.path.with_file_name(format!("{name}.bad-{stamp}"));
        let mut n = 2;
        while target.exists() {
            target = self.path.with_file_name(format!("{name}.bad-{stamp}-{n}"));
            n += 1;
        }
        fs::rename(&self.path, &target)?;
        Ok(target)
    }
}

/// The language saved in a file that does not parse, so the message about it
/// can use it. Looks only for `"locale": "<tag>"`.
fn saved_locale(bytes: &[u8]) -> Option<Locale> {
    let text = String::from_utf8_lossy(bytes);
    let after = &text[text.find("\"locale\"")? + "\"locale\"".len()..];
    let value = after.trim_start().strip_prefix(':')?.trim_start();
    let value = value.strip_prefix('"')?;
    let tag = &value[..value.find('"')?];
    match tag {
        "pt-br" => Some(Locale::PtBr),
        "en-us" => Some(Locale::EnUs),
        "es-es" => Some(Locale::EsEs),
        _ => None,
    }
}

/// `YYYYMMDD-HHMMSS` in UTC.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
fn utc_stamp(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // Civil date from days since 1970-01-01 (proleptic Gregorian calendar).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const BROKEN: &str = "{\n  \"sdk\": \"C:\\Users\\me\\Sdk\",\n  \"locale\": \"en-us\"\n}\n";

    #[test]
    fn a_missing_file_is_not_a_problem_and_a_broken_one_is_named_with_its_position() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        assert!(check(&path).is_ok());
        assert!(read(&path).unwrap().is_none());

        fs::write(&path, BROKEN).unwrap();
        let error = check(&path).unwrap_err();
        // `\U` is not a JSON escape: line 2, right after the backslash.
        assert_eq!(error.position(), Some((2, 14)));
        for locale in [Locale::PtBr, Locale::EnUs, Locale::EsEs] {
            let message = error.message(locale);
            assert!(message.contains(&path.display().to_string()), "{message}");
            assert!(message.contains("2, "), "{message}");
            assert!(message.contains(" 14: "), "{message}");
            assert!(message.contains("C:/Users/"), "{message}");
        }
        assert!(error.message(Locale::EsEs).contains("Línea 2, columna 14"));

        fs::write(&path, "{\"sdk\": \"C:/Users/me/Sdk\"}").unwrap();
        assert!(check(&path).is_ok());
    }

    #[test]
    fn starting_over_keeps_the_old_file_under_another_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::write(&path, BROKEN).unwrap();
        let error = check(&path).unwrap_err();
        let first = error.set_aside().unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&first).unwrap(), BROKEN);
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("launcher.json.bad-"), "{name}");

        // A second broken file in the same second does not overwrite the first.
        fs::write(&path, "{").unwrap();
        let second = check(&path).unwrap_err().set_aside().unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read_to_string(&first).unwrap(), BROKEN);
        assert_eq!(fs::read_to_string(&second).unwrap(), "{");
    }

    #[test]
    fn the_language_of_a_broken_file_is_still_found() {
        assert_eq!(saved_locale(BROKEN.as_bytes()), Some(Locale::EnUs));
        assert_eq!(saved_locale(b"{\"locale\" : \"es-es\""), Some(Locale::EsEs));
        assert_eq!(saved_locale(b"{\"locale\": 3}"), None);
        assert_eq!(saved_locale(b"{"), None);
    }

    #[test]
    fn the_stamp_is_a_utc_date_and_time() {
        let at = UNIX_EPOCH + Duration::from_secs(1_796_027_460); // 2026-11-30 08:31:00 UTC
        assert_eq!(utc_stamp(at), "20261130-083100");
        assert_eq!(utc_stamp(UNIX_EPOCH), "19700101-000000");
    }
}
