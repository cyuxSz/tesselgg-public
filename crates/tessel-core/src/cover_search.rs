//! La portada de un juego cuya tienda no da ninguna: se busca por su nombre en el catálogo público
//! de Steam. Solo se envía el nombre, y solo si las portadas de internet están encendidas.
#![forbid(unsafe_code)]

use serde_json::Value;
use url::Url;

use crate::cover_fetch::{CoverFetcher, FetchResponse, is_store_cover_url};
use crate::scanners::{GameSource, normalize_title_key};

const SEARCH: &str = "https://store.steampowered.com/api/storesearch/";
const ITEMS: &str = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
const IMAGES: &str = "https://shared.cloudflare.steamstatic.com/store_item_assets/";
/// Más largo no es el nombre de un juego.
const MAX_TITLE: usize = 120;
/// Las ediciones de prueba usan la portada del juego.
const TRIALS: [&str; 6] = [" technical test", " public test", " playtest", " demo", " beta", " ptr"];

/// No se pudo preguntar; no significa que no haya portada.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Unreachable;

/// Las únicas dos consultas permitidas.
pub(crate) fn is_search_url(raw: &str) -> bool {
    [SEARCH, ITEMS].iter().any(|base| raw.strip_prefix(base).is_some_and(|rest| rest.starts_with('?')))
}

fn ask(fetcher: &dyn CoverFetcher, base: &str, params: &[(&str, &str)]) -> Result<Value, Unreachable> {
    let url = Url::parse_with_params(base, params).map_err(|_| Unreachable)?;
    match fetcher.search(url.as_str()) {
        FetchResponse::Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Unreachable),
        FetchResponse::NotFound => Ok(Value::Null),
        FetchResponse::TooLarge | FetchResponse::TransientError(_) => Err(Unreachable),
    }
}

/// El juego que se llama exactamente así; uno parecido pondría la portada de otro.
fn app_named(found: &Value, title: &str) -> Option<u32> {
    let key = normalize_title_key(title);
    let same: Vec<(&str, u32)> = found["items"]
        .as_array()?
        .iter()
        .filter(|item| item["type"] == "app")
        .filter_map(|item| Some((item["name"].as_str()?, u32::try_from(item["id"].as_u64()?).ok()?)))
        .filter(|(name, _)| normalize_title_key(name) == key)
        .collect();
    same.iter().find(|(name, _)| name.eq_ignore_ascii_case(title)).or(same.first()).map(|(_, id)| *id)
}

pub(crate) fn steam_app(fetcher: &dyn CoverFetcher, title: &str) -> Result<Option<u32>, Unreachable> {
    let title = title.trim();
    let lower = title.to_ascii_lowercase();
    let main = TRIALS.iter().find_map(|trial| lower.ends_with(trial).then(|| &title[..title.len() - trial.len()]));
    for name in [Some(title), main].into_iter().flatten() {
        if normalize_title_key(name).is_empty() || name.len() > MAX_TITLE {
            continue;
        }
        let found = ask(fetcher, SEARCH, &[("term", name), ("l", "english"), ("cc", "US")])?;
        if let Some(app) = app_named(&found, name) {
            return Ok(Some(app));
        }
    }
    Ok(None)
}

/// Las portadas verticales de un juego. Las nuevas llevan una huella en la dirección que solo se
/// sabe preguntando.
pub(crate) fn steam_covers(fetcher: &dyn CoverFetcher, app: u32) -> Result<Vec<String>, Unreachable> {
    let input = serde_json::json!({
        "ids": [{ "appid": app }],
        "context": { "language": "english", "country_code": "US" },
        "data_request": { "include_assets": true },
    });
    let found = ask(fetcher, ITEMS, &[("input_json", &input.to_string())])?;
    let assets = &found["response"]["store_items"][0]["assets"];
    let Some(format) = assets["asset_url_format"].as_str() else {
        return Ok(Vec::new());
    };
    let own_folder = format!("steam/apps/{app}/");
    Ok(["library_capsule_2x", "library_capsule"]
        .iter()
        .filter_map(|kind| assets[*kind].as_str())
        .filter(|_| format.starts_with(&own_folder))
        .map(|file| format!("{IMAGES}{}", format.replace("${FILENAME}", file)))
        .filter(|url| !url.contains("..") && is_store_cover_url(GameSource::Steam, url))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Responde a la búsqueda y a los detalles, y apunta lo que se preguntó.
    struct Catalog {
        search: FetchResponse,
        items: FetchResponse,
        asked: Mutex<Vec<String>>,
    }

    impl CoverFetcher for Catalog {
        fn fetch(&self, _: &str) -> FetchResponse {
            panic!("aquí no se descargan imágenes")
        }
        fn search(&self, url: &str) -> FetchResponse {
            assert!(is_search_url(url), "{url}");
            self.asked.lock().unwrap().push(url.to_owned());
            if url.starts_with(SEARCH) { self.search.clone() } else { self.items.clone() }
        }
    }

    fn catalog(search: &str, items: &str) -> Catalog {
        let ok = |text: &str| FetchResponse::Ok(text.as_bytes().to_vec());
        Catalog { search: ok(search), items: ok(items), asked: Mutex::default() }
    }

    #[test]
    fn only_a_game_with_the_same_name_is_used() {
        let found = r#"{"items":[
            {"type":"app","name":"StarGarden 2","id":5},
            {"type":"sub","name":"Star Garden 2","id":6},
            {"type":"app","name":"Star Garden 2","id":7},
            {"type":"app","name":"Star Garden 2 Soundtrack","id":8},
            {"type":"app","name":"Otro®","id":9},
            {"type":"app","name":"Roto"}]}"#;
        let steam = catalog(found, "{}");
        for (title, app) in [
            ("Star Garden 2", Some(7)), ("STAR GARDEN 2", Some(7)), ("Star-Garden 2", Some(5)), ("Otro", Some(9)),
            ("Star Garden", None), ("Roto", None), ("Otro Technical Test", Some(9)), ("Otro Demo", Some(9)),
        ] {
            assert_eq!(steam_app(&steam, title), Ok(app), "{title}");
        }
    }

    #[test]
    fn names_that_say_nothing_are_not_asked() {
        let steam = catalog("{}", "{}");
        for title in ["", " ", "!!!", " demo", &"a".repeat(MAX_TITLE + 1)] {
            assert_eq!(steam_app(&steam, title), Ok(None));
        }
        assert!(steam.asked.lock().unwrap().is_empty());
        assert_eq!(steam_app(&steam, "Ñandú & 上海#?"), Ok(None));
        let asked = steam.asked.lock().unwrap()[0].clone();
        let term = Url::parse(&asked).unwrap().query_pairs().next().unwrap().1.into_owned();
        assert_eq!(term, "Ñandú & 上海#?");
    }

    #[test]
    fn covers_stay_in_the_folder_of_the_game() {
        let items = |format: &str, file: &str| {
            format!(r#"{{"response":{{"store_items":[{{"assets":{{"asset_url_format":"{format}","library_capsule":"{file}"}}}}]}}}}"#)
        };
        let covers = |format: &str, file: &str| steam_covers(&catalog("{}", &items(format, file)), 7).unwrap();
        assert_eq!(
            covers("steam/apps/7/${FILENAME}?t=1", "abc/library_600x900.jpg"),
            ["https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/7/abc/library_600x900.jpg?t=1"]
        );
        assert!(covers("steam/apps/8/${FILENAME}", "a.jpg").is_empty());
        assert!(covers("https://example.com/${FILENAME}", "a.jpg").is_empty());
        assert!(covers("steam/apps/7/${FILENAME}", "../../8/a.jpg").is_empty());
        for odd in ["{}", "[]", "null", r#"{"response":{"store_items":[]}}"#] {
            assert_eq!(steam_covers(&catalog("{}", odd), 7), Ok(vec![]), "{odd}");
        }
    }

    #[test]
    fn not_being_able_to_ask_is_not_an_absence() {
        let broken = catalog("<html>", "<html>");
        assert_eq!(steam_app(&broken, "Juego"), Err(Unreachable));
        assert_eq!(steam_covers(&broken, 7), Err(Unreachable));
    }

    #[test]
    fn only_the_two_catalog_addresses_can_be_asked() {
        assert!(is_search_url("https://store.steampowered.com/api/storesearch/?term=a"));
        for url in [
            "http://store.steampowered.com/api/storesearch/?term=a", "https://store.steampowered.com/?term=a",
            "https://store.steampowered.com/api/storesearch/../login?x", "https://api.steampowered.com.example.com/?a",
        ] {
            assert!(!is_search_url(url), "{url}");
        }
    }
}
