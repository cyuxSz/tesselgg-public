//! Inspect one Steam manifest (.acf) explicitly selected by the user, read-only.
//! No global library scanning, login, network access, installation, or game launch.
#![forbid(unsafe_code)]

use std::io::{self, Read};
use std::iter::Peekable;
use std::path::Path;
use std::str::Chars;

pub const MAX_MANIFEST_BYTES: usize = 512 * 1024;
const STATE_FULLY_INSTALLED: u32 = 4;

/// Verifiable installation state reported directly by the selected `.acf` manifest
/// (`StateFlags`), without scanning directories or probing executables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamInstallState {
    Installed,
    InProgress(u32),
    Unverified,
}

impl SteamInstallState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Installed => "Instalado (según manifiesto)",
            Self::InProgress(_) => "Incompleto o actualizando",
            Self::Unverified => "Estado de instalación no indicado",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSteamGame {
    pub app_id: u32,
    pub title: String,
    pub install_state: SteamInstallState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedManifestOutcome {
    Selected(SelectedSteamGame),
    Cancelled,
    Rejected { kind: io::ErrorKind, message: String },
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Validates strictly `appmanifest_<numeric-id>.acf` (basename only, no directories).
pub fn manifest_file_id(filename: &str) -> Option<u32> {
    if filename.len() > 26 || filename.contains('/') || filename.contains('\\') {
        return None;
    }
    let file = filename.to_ascii_lowercase();
    file.strip_prefix("appmanifest_")
        .and_then(|s| s.strip_suffix(".acf"))
        .and_then(parse_nonzero_u32)
}

/// Reads and parses a single explicitly opened Steam manifest up to `MAX_MANIFEST_BYTES`.
pub fn read_selected_steam_manifest(
    filename: &str,
    source: impl Read,
) -> io::Result<SelectedSteamGame> {
    let file_id = manifest_file_id(filename)
        .ok_or_else(|| invalid("Expected an appmanifest_<id>.acf basename"))?;
    let mut bytes = Vec::new();
    source
        .take(MAX_MANIFEST_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(invalid("Steam manifest exceeds the import limit"));
    }
    let input = std::str::from_utf8(&bytes).map_err(|_| invalid("Manifest is not UTF-8"))?;
    parse(file_id, input.trim_start_matches('\u{feff}'))
}

/// Pure UI/caller bridge separating user cancellation (`None`) from path opening and parsing.
pub fn evaluate_selection_choice<R, F>(
    choice: Option<&Path>,
    mut open_read: F,
) -> SelectedManifestOutcome
where
    R: Read,
    F: FnMut(&Path) -> io::Result<R>,
{
    let Some(path) = choice else {
        return SelectedManifestOutcome::Cancelled;
    };
    let Some(name) = path.file_name().and_then(std::ffi::OsStr::to_str) else {
        return SelectedManifestOutcome::Rejected {
            kind: io::ErrorKind::InvalidInput,
            message: "Elige un archivo appmanifest_<id>.acf de Steam.".into(),
        };
    };
    if manifest_file_id(name).is_none() {
        return SelectedManifestOutcome::Rejected {
            kind: io::ErrorKind::InvalidInput,
            message: "Elige un archivo appmanifest_<id>.acf de Steam.".into(),
        };
    }
    let reader = match open_read(path) {
        Ok(r) => r,
        Err(e) => {
            return SelectedManifestOutcome::Rejected {
                kind: e.kind(),
                message: e.to_string(),
            };
        }
    };
    match read_selected_steam_manifest(name, reader) {
        Ok(game) => SelectedManifestOutcome::Selected(game),
        Err(e) => SelectedManifestOutcome::Rejected {
            kind: e.kind(),
            message: e.to_string(),
        },
    }
}

fn parse_nonzero_u32(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok().filter(|id| *id > 0)
}

fn parse_u32(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>().ok()
}

#[derive(PartialEq)]
enum Token {
    Open,
    Close,
    Text(String),
}

fn token(chars: &mut Peekable<Chars<'_>>) -> io::Result<Option<Token>> {
    loop {
        let Some(c) = chars.next() else {
            return Ok(None);
        };
        match c {
            c if c.is_whitespace() => continue,
            '/' if chars.next_if_eq(&'/').is_some() => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '{' => return Ok(Some(Token::Open)),
            '}' => return Ok(Some(Token::Close)),
            '"' => {
                let mut value = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => return Ok(Some(Token::Text(value))),
                        '\\' if matches!(chars.peek(), Some('"' | '\\')) => {
                            if let Some(escaped) = chars.next() {
                                value.push(escaped);
                            }
                        }
                        _ => value.push(c),
                    }
                }
                return Err(invalid("Unterminated quoted value"));
            }
            _ => return Err(invalid("Unsupported Steam manifest syntax")),
        }
    }
}

fn parse(file_id: u32, input: &str) -> io::Result<SelectedSteamGame> {
    let mut chars = input.chars().peekable();
    if !matches!(token(&mut chars)?, Some(Token::Text(name)) if name.eq_ignore_ascii_case("AppState"))
        || token(&mut chars)? != Some(Token::Open)
    {
        return Err(invalid("Expected one AppState object"));
    }
    let (mut id, mut title, mut state_flags, mut depth) = (None, None, None, 1_u8);
    while depth > 0 {
        match token(&mut chars)? {
            Some(Token::Close) => {
                depth -= 1;
            }
            Some(Token::Text(key)) => match token(&mut chars)? {
                Some(Token::Open) if depth < 32 => {
                    depth += 1;
                }
                Some(Token::Text(value)) => {
                    if depth == 1 && key.eq_ignore_ascii_case("appid") {
                        if id.is_some() {
                            return Err(invalid("Duplicate Steam app ID"));
                        }
                        id = Some(
                            parse_nonzero_u32(&value)
                                .ok_or_else(|| invalid("Invalid Steam app ID"))?,
                        );
                    } else if depth == 1 && key.eq_ignore_ascii_case("name") {
                        let value = value.trim();
                        if title.is_some()
                            || value.is_empty()
                            || value.chars().count() > 256
                            || value.chars().any(char::is_control)
                        {
                            return Err(invalid("Missing, duplicate, or invalid Steam title"));
                        }
                        title = Some(value.to_owned());
                    } else if depth == 1 && key.eq_ignore_ascii_case("StateFlags") {
                        if state_flags.is_some() {
                            return Err(invalid("Duplicate StateFlags"));
                        }
                        let flags = parse_u32(&value)
                            .ok_or_else(|| invalid("Invalid StateFlags value"))?;
                        state_flags = Some(flags);
                    }
                }
                _ => return Err(invalid("Expected a value or supported nested object")),
            },
            _ => return Err(invalid("Incomplete Steam manifest")),
        }
    }
    if token(&mut chars)?.is_some() || id != Some(file_id) {
        return Err(invalid(
            "Unexpected contents or app ID does not match filename",
        ));
    }
    let install_state = match state_flags {
        Some(STATE_FULLY_INSTALLED) => SteamInstallState::Installed,
        Some(other) => SteamInstallState::InProgress(other),
        None => SteamInstallState::Unverified,
    };
    Ok(SelectedSteamGame {
        app_id: file_id,
        title: title.ok_or_else(|| invalid("Steam title is missing"))?,
        install_state,
    })
}
