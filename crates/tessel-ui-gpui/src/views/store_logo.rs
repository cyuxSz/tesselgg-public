//! Marca de cada tienda: el logo del programa instalado o, si no está, el símbolo de la app.
#![forbid(unsafe_code)]

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;

use crate::{
    bridge::{
        cover_cache::CoverLruCache,
        raster_cache::load_or_rasterize_svg,
        store_icons::{LogoImages, LOGO_SIZES},
    },
    state::GameSource,
};

const MAX_SYMBOLS: usize = 64;

thread_local! {
    /// Una imagen por tienda y tamaño, compartida por todas las vistas.
    static LOGOS: RefCell<HashMap<(GameSource, u32), Arc<RenderImage>>> = RefCell::default();
    static SYMBOLS: RefCell<CoverLruCache<Arc<RenderImage>>> =
        RefCell::new(CoverLruCache::new(MAX_SYMBOLS));
}

/// Guarda el logo de una tienda. Desde el siguiente dibujo sustituye a su símbolo.
pub fn insert_store_logo(source: GameSource, images: LogoImages) {
    LOGOS.with_borrow_mut(|logos| {
        for (size, image) in images {
            logos.insert((source, size), image);
        }
    });
}

fn source_for(code: &str) -> Option<GameSource> {
    match code {
        "STM" => Some(GameSource::Steam),
        "GOG" => Some(GameSource::GogGalaxy),
        "EPC" => Some(GameSource::EpicGames),
        "BNET" => Some(GameSource::BattleNet),
        _ => None,
    }
}

/// El logo preparado para ese tamaño o el siguiente más grande.
fn logo(code: &str, size: u32) -> Option<Arc<RenderImage>> {
    let source = source_for(code)?;
    let size = LOGO_SIZES.into_iter().find(|side| *side >= size).unwrap_or(LOGO_SIZES[2]);
    LOGOS.with_borrow(|logos| logos.get(&(source, size)).cloned())
}

/// Si ya se ve el logo real de esa tienda, que se reconoce sin escribir su nombre.
pub fn has_logo(code: &str) -> bool {
    logo(code, LOGO_SIZES[2]).is_some()
}

/// El símbolo se dibuja en el momento, sin esperar a otro hilo: así nunca queda un hueco.
fn symbol(code: &str, color: u32, size: u32) -> Option<Arc<RenderImage>> {
    let key = format!("{code}/{color:06x}/{size}");
    if let Some(image) = SYMBOLS.with_borrow_mut(|symbols| symbols.get(&key)) {
        return Some(image);
    }
    // En pequeño, menos margen y un trazo más grueso.
    let (view, stroke) = if size <= 24 { ("2 2 20 20", "2") } else { ("0 0 24 24", "1.7") };
    let mark = store_mark(code);
    let (dx, dy) = super::optica::corrimiento(mark, if size <= 24 { 2. } else { 0. });
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="{view}"><g transform="translate({dx:.2} {dy:.2})" stroke="#{color:06x}" stroke-width="{stroke}" fill="none" stroke-linecap="round" stroke-linejoin="round">{mark}</g></svg>"##
    );
    let image = load_or_rasterize_svg(None, &key, &svg, size, size, 2.)?.image;
    SYMBOLS.with_borrow_mut(|symbols| symbols.insert(key, image.clone()));
    Some(image)
}

/// Solo la imagen, para controles que ya dicen el nombre de la tienda.
pub fn store_image(code: &str, color: u32, size: u32) -> Div {
    let image = logo(code, size).or_else(|| symbol(code, color, size));
    div()
        .flex_shrink_0()
        .size(px(size as f32))
        .children(image.map(|image| img(image).size_full().object_fit(ObjectFit::Contain)))
}

/// La marca con su nombre en la ayuda emergente y para los lectores de pantalla.
pub fn store_logo(code: &'static str, name: &'static str, color: u32, size: u32) -> Stateful<Div> {
    store_image(code, color, size)
        .id(("store-logo", size as usize))
        .role(accesskit::Role::Image)
        .aria_label(name)
        .tooltip(move |_, cx| super::theme::hint(name, cx))
}

/// Insignia redonda con la tienda de un juego, sobre su carátula.
pub fn store_badge(store: &str) -> Stateful<Div> {
    let (id, name, code, color) = match store {
        "Steam" => ("badge-steam", "Steam", "STM", 0x3E78C9),
        "GOG" => ("badge-gog", "GOG", "GOG", 0x2C8069),
        "Epic" => ("badge-epic", "Epic", "EPC", 0xA87710),
        "Battle.net" => ("badge-bnet", "Battle.net", "BNET", 0x6B4FA3),
        _ => ("badge-local", "Local", "LOC", 0x625A8A),
    };
    // El logo ya trae sus colores: va sobre un fondo oscuro y ocupa toda la insignia.
    let (fill, size) = if logo(code, 24).is_some() { (super::artwork::BADGE_EDGE, 24) } else { (color, 18) };
    super::artwork::badge_frame(id, name, fill).child(store_image(code, 0xF5F3FB, size))
}

pub(super) fn store_mark(code: &str) -> &'static str {
    match code {
        "STM" => {
            r#"<circle cx="12" cy="12" r="3.2"/><path d="M4 16.5l5.2 2.1M16.4 8.6l3.2-2.4"/>"#
        }
        "GOG" => {
            r#"<path d="M12 4l7.5 4v8L12 20l-7.5-4V8z"/><path d="M9 10.5h6M9 13.5h4"/>"#
        }
        "EPC" => {
            r#"<path d="M12 3.5l7 3v6.2c0 4-2.9 6.9-7 8.3-4.1-1.4-7-4.3-7-8.3V6.5z"/><path d="M9.5 9v6l5-3z"/>"#
        }
        "BNET" => {
            r#"<path d="M5 9.5a4 4 0 0 1 6.8-1.6M19 14.5a4 4 0 0 1-6.8 1.6"/><circle cx="8" cy="16" r="2.2"/><circle cx="16" cy="8" r="2.2"/>"#
        }
        "LOC" => {
            r#"<path d="M4.5 8.5V18h15V8.5"/><path d="M3.5 6.5h17V10h-17z"/><path d="M10 13h4"/>"#
        }
        // Todas las tiendas juntas.
        _ => {
            r#"<rect x="5" y="5" width="6" height="6" rx="1.5"/><rect x="13" y="5" width="6" height="6" rx="1.5"/><rect x="5" y="13" width="6" height="6" rx="1.5"/><rect x="13" y="13" width="6" height="6" rx="1.5"/>"#
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::store_icons::{fit, render_image};

    #[::core::prelude::v1::test]
    fn every_store_has_a_visible_symbol_at_once_and_only_one_copy() {
        for code in ["HUB", "STM", "GOG", "EPC", "BNET", "LOC"] {
            for size in [16, 18, 24, 66] {
                let first = symbol(code, 0xF5F3FB, size).unwrap();
                assert_eq!(first.size(0).width.0 as u32, size * 2);
                assert!(first.as_bytes(0).unwrap().chunks_exact(4).any(|pixel| pixel[3] > 200));
                assert!(Arc::ptr_eq(&first, &symbol(code, 0xF5F3FB, size).unwrap()));
            }
        }
    }

    #[::core::prelude::v1::test]
    fn an_installed_store_uses_one_logo_image_per_size() {
        assert!(LOGO_SIZES.iter().all(|size| logo("STM", *size).is_none()));
        let icon = image::RgbaImage::from_pixel(256, 256, image::Rgba([10, 60, 220, 255]));
        let images = LOGO_SIZES.map(|size| (size, render_image(fit(&icon, size * 2))));
        insert_store_logo(GameSource::Steam, images.to_vec());
        for (size, image) in &images {
            assert!(Arc::ptr_eq(image, &logo("STM", *size).unwrap()));
            assert_eq!(image.size(0).width.0 as u32, size * 2);
        }
        assert!(has_logo("STM"));
        assert!(Arc::ptr_eq(&images[1].1, &logo("STM", 18).unwrap()));
        assert!(Arc::ptr_eq(&images[2].1, &logo("STM", 90).unwrap()));
        // Las demás siguen con su símbolo.
        for code in ["GOG", "EPC", "BNET", "LOC", "HUB"] {
            assert!(logo(code, 24).is_none(), "{code}");
            assert!(!has_logo(code), "{code}");
        }
    }
}
