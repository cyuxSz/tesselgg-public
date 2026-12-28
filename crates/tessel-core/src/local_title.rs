//! El nombre de un juego local a partir de su carpeta. Las copias suelen llevar la versión, el sitio
//! o quién las empaquetó pegado al nombre con puntos: `Mi.Juego.2.v1.0.3-GRUPO`.
#![forbid(unsafe_code)]

use crate::scanners::normalize_title_key;

/// Palabras que nunca son parte del título: desde ellas, lo demás sobra.
const NOISE: [&str; 6] = ["onlinefix", "online-fix", "repack", "portable", "multiplayerfix", "preinstalled"];
const DOMAINS: [&str; 4] = ["com", "net", "org", "ru"];

/// `v1`, `v0.111.1-grupo`, `build1234`. En un nombre con espacios la versión tiene que llevar punto:
/// `v2` a secas puede ser parte del título.
fn is_version(word: &str, needs_dot: bool) -> bool {
    let word = word.to_ascii_lowercase();
    let digits = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    match word.strip_prefix('v') {
        Some(rest) => digits(rest) && (!needs_dot || rest.contains('.')),
        None => !needs_dot && word.strip_prefix("build").is_some_and(digits),
    }
}

/// Quita `(1)` del final, lo que añade Windows al repetir una carpeta.
fn without_copy_number(name: &str) -> &str {
    let name = name.trim();
    let Some((rest, number)) = name.strip_suffix(')').and_then(|inner| inner.rsplit_once(" (")) else {
        return name;
    };
    let is_copy = (1..=2).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    if is_copy { rest.trim_end() } else { name }
}

/// Quita lo que va entre corchetes.
fn without_brackets(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('[') {
        let Some((_, after)) = after.split_once(']') else { break; };
        out.push_str(before);
        rest = after;
    }
    out + rest
}

/// `Juego2` → `Juego 2`. Solo al final y con una palabra delante.
fn split_final_number(word: &str) -> String {
    let name = word.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = &word[name.len()..];
    if number.len() == 1 && name.chars().count() >= 4 && name.chars().all(char::is_alphabetic) {
        format!("{name} {number}")
    } else {
        word.to_owned()
    }
}

fn from_dots(name: &str) -> Option<String> {
    let mut words: Vec<&str> = name.split('.').filter(|word| !word.is_empty()).collect();
    // Siglas como `F.E.A.R`, o solo un número de versión.
    let short_or_number = |word: &&str| word.chars().count() == 1 || word.bytes().all(|b| b.is_ascii_digit());
    if words.len() < 2 || is_version(words[0], false) || words.iter().all(short_or_number) {
        return None;
    }
    let extra = |word: &&str| {
        is_version(word, false) || NOISE.iter().any(|noise| word.eq_ignore_ascii_case(noise))
    };
    let cut = words.iter().skip(1).position(extra).map(|at| at + 1);
    if let Some(cut) = cut {
        words.truncate(cut);
    } else if words.last().is_some_and(|last| DOMAINS.iter().any(|end| last.eq_ignore_ascii_case(end))) {
        // `Mi.Juego-Sitio.com` o `Mi.Juego.Sitio.com`.
        words.pop();
        let site = words.pop()?;
        if let Some((title, _)) = site.rsplit_once('-') {
            words.push(title);
        }
    } else if let Some((title, group)) = words.last().and_then(|last| last.rsplit_once('-'))
        && group.len() >= 4
        && group.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        words.pop();
        words.push(title);
    }
    let last = words.pop()?;
    let last = split_final_number(last);
    words.push(&last);
    Some(words.join(" "))
}

/// El título limpio de una carpeta. Si al limpiar no queda nada, el nombre tal cual.
pub(crate) fn clean(folder: &str) -> String {
    let original = folder.replace('_', " ");
    let name = without_brackets(without_copy_number(&original));
    let name = name.trim();
    let cleaned = if name.contains(char::is_whitespace) {
        let words: Vec<&str> = name.split_whitespace().collect();
        let cut = words.iter().skip(1).position(|word| is_version(word, true));
        words[..cut.map_or(words.len(), |at| at + 1)].join(" ")
    } else {
        from_dots(name).unwrap_or_else(|| name.to_owned())
    };
    let cleaned = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '-');
    if normalize_title_key(cleaned).is_empty() { original.trim().to_owned() } else { cleaned.to_owned() }
}

/// El mejor nombre entre el de la carpeta y los de dentro (la carpeta interior y el programa): uno
/// de dentro solo gana si es el mismo nombre escrito con sus espacios.
pub(crate) fn best<'a>(folder: &str, inside: impl IntoIterator<Item = &'a str>) -> String {
    let title = clean(folder);
    if title == folder {
        return title;
    }
    let key = normalize_title_key(&title);
    inside
        .into_iter()
        .find(|name| name.contains(' ') && clean(name) == *name && normalize_title_key(name) == key)
        .map_or(title, str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dirty_folder_gives_the_name_of_the_game() {
        for (folder, title) in [
            ("Star.Garden.2.v0.111.1-0xgroup", "Star Garden 2"),
            ("OceanBase2.v0.2.0.1.SomeSite.com", "OceanBase 2"),
            ("OceanBase2.OnlineFix.SomeSite.com", "OceanBase 2"),
            ("Data.Hall.Tycoon-Portal.com (1)", "Data Hall Tycoon"),
            ("Star.Garden.SomeSite.com", "Star Garden"),
            ("Star.Garden-GROUP", "Star Garden"),
            ("Star Garden II v1.2.3", "Star Garden II"),
            ("Star Garden [Some Repack]", "Star Garden"),
            ("Dos_y_medio", "Dos y medio"),
            ("Star_Garden_v1.0", "Star Garden"),
        ] {
            assert_eq!(clean(folder), title, "{folder}");
        }
    }

    #[test]
    fn a_name_that_was_already_good_stays_the_same() {
        for name in [
            "Juego ñ 上海", "F.E.A.R", "S.T.A.L.K.E.R. 2", "Half-Life 2", "Portal2", "Vector v2", "1.5", "1.10.2", "上海",
            "Site.com", "[Prototipo]", "!!!", "v1.0", "Área 51 (2005)", "2048",
        ] {
            assert_eq!(clean(name), name);
        }
        assert_eq!(clean("Marvels.Spider-Man"), "Marvels Spider-Man");
        assert_eq!(clean(""), "");
        assert_eq!(clean("..."), "...");
    }

    #[test]
    fn a_name_inside_wins_only_if_it_is_the_same_with_spaces() {
        assert_eq!(best("Data.Hall.Tycoon-Portal.com", ["DataHall Tycoon", "tycoon"]), "DataHall Tycoon");
        assert_eq!(best("OceanBase2.v1.0", ["Ocean Base 2"]), "Ocean Base 2");
        assert_eq!(best("OceanBase2.v1.0", ["OceanBase2", "Otra cosa"]), "OceanBase 2");
        assert_eq!(best("Portal2", ["Portal 2"]), "Portal2");
    }
}
