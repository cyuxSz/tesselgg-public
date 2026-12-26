//! Ambientes: cada uno es un archivo TOML con colores y un estilo elegido de listas cerradas.
//! Los de fábrica usan el mismo formato y van dentro del ejecutable. Guía: `docs/ambientes.md`.

pub mod carga;
mod carpeta;
pub mod contraste;
pub mod dibujo;
pub mod imagenes;
#[cfg(test)]
mod pruebas;

use std::{
    borrow::Cow,
    cell::Cell,
    collections::BTreeMap,
    sync::{Arc, LazyLock, RwLock},
};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};

use crate::idioma::{self, Idioma};
use crate::views::theme::ThemePalette;

thread_local! {
    static IDIOMA_LECTURA: Cell<Idioma> = const { Cell::new(Idioma::En) };
}

fn idioma_lectura() -> Idioma {
    IDIOMA_LECTURA.with(Cell::get)
}

fn con_idioma_lectura<R>(idioma: Idioma, f: impl FnOnce() -> R) -> R {
    struct Restaura(Idioma);
    impl Drop for Restaura {
        fn drop(&mut self) {
            IDIOMA_LECTURA.with(|cell| cell.set(self.0));
        }
    }
    let anterior = idioma_lectura();
    IDIOMA_LECTURA.with(|cell| cell.set(idioma));
    let _restaura = Restaura(anterior);
    f()
}

const FORMATO: i64 = 1;
const MAX_ID: usize = 40;
const MAX_NOMBRE: usize = 40;
const MAX_TEXTO: usize = 80;
const MAX_IDIOMAS: usize = 20;

/// Identificador de un ambiente. Los de fábrica conservan el nombre con el que siempre se guardaron.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct AmbienteId(Cow<'static, str>);

impl AmbienteId {
    pub const ESTANDAR: Self = Self(Cow::Borrowed("Estandar"));
    pub const RETRO_TV: Self = Self(Cow::Borrowed("RetroTv"));
    pub const VAPORWAVE: Self = Self(Cow::Borrowed("Vaporwave"));
    pub const AURORA_BOREAL: Self = Self(Cow::Borrowed("AuroraBoreal"));

    pub fn new(id: &str) -> Result<Self, String> {
        let validos = id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if id.is_empty() || id.len() > MAX_ID || !validos || id.starts_with('-') {
            return Err(idioma::ajustes::amb_id_invalido(idioma_lectura(), MAX_ID));
        }
        Ok(Self(Cow::Owned(id.to_owned())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for AmbienteId {
    fn default() -> Self {
        Self::RETRO_TV
    }
}

impl<'de> Deserialize<'de> for AmbienteId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(&String::deserialize(deserializer)?).map_err(D::Error::custom)
    }
}

#[derive(Clone, Copy, Debug)]
struct Color(u32);

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("#{:06X}", self.0))
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Self)
            .ok_or_else(|| D::Error::custom(idioma::ajustes::AMB_COLOR_INVALIDO.get(idioma_lectura())))
    }
}

macro_rules! opciones {
    ($($(#[$nota:meta])* $nombre:ident { $($opcion:ident),+ $(,)? })+) => {$(
        $(#[$nota])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $nombre { $($opcion),+ }

        impl $nombre {
            pub const TODAS: &'static [Self] = &[$(Self::$opcion),+];
        }
    )+};
}

opciones! {
    Trazo { Liso, Irregular }
    Esquinas { Rectas, Suaves, Redondas, Cortadas }
    Sombra { Ninguna, Dura, Suave }
    /// Trama que se repite sobre el fondo, los paneles y las barras.
    Textura { Ninguna, Barrido, Puntos, Papel, Grano, Circuito, Cuadricula, Pixeles }
    /// Remate de los bordes de paneles y barras.
    Adorno {
        Ninguno, BarrasColor, Hojas, Cortes, Velocidad, Horizonte, Caracteres, LuzBaja, Cotas,
        Desfase, Estrellas, Perforaciones, Bloques, Sello,
    }
    /// Escena detrás de todo.
    Fondo {
        Liso, Barras, Vitral, Circuito, Velocidad, Atardecer, Terminal, SolBajo, Plano, Tintas,
        Aurora, Pelicula, Pixeles, Pincel,
    }
    Movimiento { Quieto, Deriva, Vaiven, Respiro }
}

/// Un entero dentro de `MIN..=MAX`.
fn entero<'de, const MIN: i64, const MAX: i64, D>(d: D) -> Result<u8, D::Error>
where
    D: Deserializer<'de>,
{
    let valor = i64::deserialize(d)?;
    if !(MIN..=MAX).contains(&valor) {
        return Err(D::Error::custom(idioma::ajustes::amb_entero_rango(
            idioma_lectura(),
            valor,
            MIN,
            MAX,
        )));
    }
    Ok(valor as u8)
}

fn grosor<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let valor = f64::deserialize(d)?;
    if !(1.0..=4.0).contains(&valor) {
        return Err(D::Error::custom(idioma::ajustes::amb_grosor_rango(
            idioma_lectura(),
            valor,
        )));
    }
    Ok((valor * 10.).round() as u8)
}

fn grosor_a_toml<S: Serializer>(decimas: &u8, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64(f64::from(*decimas) / 10.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estilo {
    pub trazo: Trazo,
    /// En décimas de píxel, para poder comparar estilos.
    #[serde(rename = "grosor", deserialize_with = "grosor", serialize_with = "grosor_a_toml")]
    pub grosor_decimas: u8,
    pub esquinas: Esquinas,
    pub sombra: Sombra,
    pub textura: Textura,
    #[serde(deserialize_with = "entero::<0, 100, _>")]
    pub textura_pct: u8,
    pub adorno: Adorno,
    pub fondo: Fondo,
    #[serde(deserialize_with = "entero::<0, 100, _>")]
    pub fondo_pct: u8,
    pub movimiento: Movimiento,
    /// Segundos de una vuelta completa.
    #[serde(deserialize_with = "entero::<10, 120, _>")]
    pub movimiento_s: u8,
}

impl Estilo {
    pub fn grosor(&self) -> f32 {
        f32::from(self.grosor_decimas) / 10.
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Colores {
    bg: Color,
    surface: Color,
    surface_2: Color,
    mat_bg: Color,
    border: Color,
    ink: Color,
    ink_muted: Color,
    accent: Color,
    accent_text: Color,
    ok: Color,
    warn: Color,
    danger: Color,
}

impl Colores {
    fn paleta(self, estilo: Estilo) -> ThemePalette {
        ThemePalette {
            bg: self.bg.0,
            surface: self.surface.0,
            surface_2: self.surface_2.0,
            mat_bg: self.mat_bg.0,
            border: self.border.0,
            ink: self.ink.0,
            ink_muted: self.ink_muted.0,
            accent: self.accent.0,
            accent_text: self.accent_text.0,
            ok: self.ok.0,
            warn: self.warn.0,
            danger: self.danger.0,
            estilo,
        }
    }
}

/// Texto que se muestra en la app: corto, visible y sin direcciones ni rutas.
fn revisar_texto(texto: &str, maximo: usize) -> Result<(), String> {
    let invisible = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    if texto.trim().is_empty() || texto.chars().count() > maximo || texto.chars().any(invisible) {
        return Err(idioma::ajustes::amb_texto_invalido(idioma_lectura(), maximo));
    }
    // «MIT/Apache-2.0» y «Ana / Luis» no son rutas.
    let ruta = |palabra: &str| {
        let palabra = palabra.trim_start_matches(|c: char| !c.is_alphanumeric() && !"/.~".contains(c));
        (palabra.starts_with('/') && palabra.len() > 1)
            || ["./", "../", "~/"].iter().any(|inicio| palabra.starts_with(inicio))
            || palabra.contains("/../")
    };
    if texto.contains(":/")
        || texto.contains('\\')
        || texto.to_lowercase().contains("www.")
        || texto.split_whitespace().any(ruta)
    {
        return Err(idioma::ajustes::AMB_SIN_RUTAS.get(idioma_lectura()).to_owned());
    }
    Ok(())
}

fn texto<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let texto = String::deserialize(d)?;
    revisar_texto(&texto, MAX_TEXTO).map_err(D::Error::custom)?;
    Ok(texto)
}

fn es_idioma(codigo: &str) -> bool {
    let (idioma, region) = codigo.split_once('-').unwrap_or((codigo, "es"));
    matches!(idioma.len(), 2 | 3)
        && idioma.bytes().all(|b| b.is_ascii_lowercase())
        && matches!(region.len(), 2..=4)
        && region.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn nombres<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, String>, D::Error> {
    let lang = idioma_lectura();
    let nombres = BTreeMap::<String, String>::deserialize(d)?;
    if !nombres.contains_key("en") {
        return Err(D::Error::custom(idioma::ajustes::AMB_FALTA_EN.get(lang)));
    }
    if nombres.len() > MAX_IDIOMAS {
        return Err(D::Error::custom(idioma::ajustes::amb_muchos_idiomas(lang, MAX_IDIOMAS)));
    }
    for (idioma, nombre) in &nombres {
        let visible: String = idioma.chars().take(20).collect();
        if !es_idioma(idioma) {
            return Err(D::Error::custom(idioma::ajustes::amb_idioma_invalido(lang, &visible)));
        }
        revisar_texto(nombre, MAX_NOMBRE)
            .map_err(|error| D::Error::custom(idioma::ajustes::amb_nombre_error(lang, &visible, &error)))?;
    }
    Ok(nombres)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archivo {
    formato: i64,
    id: AmbienteId,
    #[serde(deserialize_with = "texto")]
    autor: String,
    #[serde(deserialize_with = "texto")]
    licencia: String,
    #[serde(deserialize_with = "nombres")]
    nombre: BTreeMap<String, String>,
    estilo: Estilo,
    #[serde(skip_serializing_if = "Option::is_none")]
    claro: Option<Colores>,
    #[serde(skip_serializing_if = "Option::is_none")]
    oscuro: Option<Colores>,
}

#[derive(Clone, Debug)]
pub struct Ambiente {
    datos: Archivo,
    /// De qué archivo de la carpeta salió; vacío en los de fábrica.
    archivo: String,
    pub de_fabrica: bool,
    /// Contraste que no llega al mínimo, ya redactado. Solo avisa.
    pub avisos: Vec<String>,
}

impl Ambiente {
    pub fn leer(toml: &str, idioma: Idioma) -> Result<Self, String> {
        con_idioma_lectura(idioma, || Self::leer_inner(toml, idioma))
    }

    fn leer_inner(toml: &str, idioma: Idioma) -> Result<Self, String> {
        let toml = toml.strip_prefix('\u{FEFF}').unwrap_or(toml);
        // Primero la versión: un formato futuro no debe fallar por sus campos nuevos.
        let suelto: toml::Table =
            toml::from_str(toml).map_err(|error| explicar(toml, &error, idioma))?;
        match suelto.get("formato") {
            Some(toml::Value::Integer(FORMATO)) => {}
            Some(_) => {
                return Err(idioma::ajustes::amb_formato_invalido(idioma, FORMATO));
            }
            None => {
                return Err(idioma::ajustes::amb_falta_formato(idioma, FORMATO));
            }
        }
        let datos: Archivo =
            toml::from_str(toml).map_err(|error| explicar(toml, &error, idioma))?;
        if datos.claro.is_none() && datos.oscuro.is_none() {
            return Err(idioma::ajustes::AMB_FALTAN_COLORES.get(idioma).to_owned());
        }
        let mut avisos = Vec::new();
        for (oscuro, colores) in [(false, datos.claro), (true, datos.oscuro)] {
            let Some(colores) = colores else { continue };
            for falla in contraste::revisar(&colores.paleta(datos.estilo), idioma) {
                avisos.push(idioma::ajustes::amb_aviso_contraste(
                    idioma,
                    oscuro,
                    falla.color,
                    falla.sobre,
                    // Hacia abajo: 4.49 no debe leerse como si llegara.
                    (falla.medido * 10.).floor() / 10.,
                    falla.minimo,
                ));
            }
        }
        Ok(Self {
            datos,
            archivo: String::new(),
            de_fabrica: false,
            avisos,
        })
    }

    pub fn id(&self) -> &AmbienteId {
        &self.datos.id
    }

    pub fn autor(&self) -> &str {
        &self.datos.autor
    }

    /// Nombre del ambiente en `idioma`; si falta ese idioma se usa el inglés, que es obligatorio.
    pub fn nombre(&self, idioma: Idioma) -> &str {
        let nombres = &self.datos.nombre;
        nombres
            .get(idioma.codigo())
            .or_else(|| nombres.get("en"))
            .map_or("", String::as_str)
    }

    /// Con una sola variante, se usa siempre esa.
    pub fn paleta(&self, oscuro: bool) -> ThemePalette {
        let (primera, segunda) = if oscuro {
            (self.datos.oscuro, self.datos.claro)
        } else {
            (self.datos.claro, self.datos.oscuro)
        };
        primera
            .or(segunda)
            .expect("leer exige una variante")
            .paleta(self.datos.estilo)
    }

    /// Las variantes que trae el archivo: `true` es la oscura.
    pub fn variantes(&self) -> impl Iterator<Item = bool> {
        let (claro, oscuro) = (self.datos.claro.is_some(), self.datos.oscuro.is_some());
        [(false, claro), (true, oscuro)]
            .into_iter()
            .filter_map(|(variante, esta)| esta.then_some(variante))
    }

    /// El texto de una copia editable con otro id.
    fn copia(&self, id: AmbienteId, idioma: Idioma) -> Result<String, String> {
        let mut datos = self.datos.clone();
        datos.id = id;
        for (lang, nombre) in &mut datos.nombre {
            let marca = if lang == "es" { " (copia)" } else { " (copy)" };
            if !nombre.ends_with(marca) {
                let corto: String = nombre.chars().take(MAX_NOMBRE - marca.len()).collect();
                *nombre = format!("{}{marca}", corto.trim_end());
            }
        }
        let cuerpo = toml::to_string(&datos).map_err(|error| error.to_string())?;
        Ok(format!("{}{cuerpo}", idioma::ajustes::AMB_COPIA_CABECERA.get(idioma)))
    }
}

/// Un error de TOML con la línea, el campo y qué corregir.
fn explicar(fuente: &str, error: &toml::de::Error, idioma: Idioma) -> String {
    let mut mensaje = error.message().trim().replace('\n', "; ");
    if idioma == Idioma::Es {
        for (ingles, espanol) in [
            ("unknown field", "campo desconocido"),
            ("missing field", "falta el campo"),
            ("duplicate key", "campo repetido"),
            ("unknown variant", "valor desconocido"),
            ("expected one of", "usa uno de"),
            ("invalid type", "tipo incorrecto"),
            (", expected ", ", se esperaba "),
        ] {
            mensaje = mensaje.replace(ingles, espanol);
        }
    }
    if mensaje.chars().count() > 400 {
        mensaje = mensaje.chars().take(400).chain(['…']).collect();
    }
    let Some(inicio) = error.span().map(|span| span.start.min(fuente.len())) else {
        return mensaje;
    };
    let antes = &fuente.as_bytes()[..inicio];
    let numero = antes.iter().filter(|b| **b == b'\n').count() + 1;
    let campo = fuente
        .lines()
        .nth(numero - 1)
        .and_then(|linea| linea.split_once('='))
        .map(|(campo, _)| campo.trim())
        .filter(|campo| !campo.is_empty() && campo.len() <= 40);
    idioma::ajustes::amb_linea_campo(idioma, numero, campo, &mensaje)
}

/// Un archivo que no se pudo usar. Se muestra en el selector con su error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Danado {
    pub archivo: String,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct Catalogo {
    pub ambientes: Vec<Ambiente>,
    pub danados: Vec<Danado>,
}

impl Catalogo {
    pub fn de_fabrica() -> Self {
        let ambientes = FABRICA
            .iter()
            .map(|toml| Ambiente {
                de_fabrica: true,
                ..Ambiente::leer(toml, Idioma::En).expect("los ambientes de fábrica son válidos")
            })
            .collect();
        Self {
            ambientes,
            danados: Vec::new(),
        }
    }

    pub fn buscar(&self, id: &AmbienteId) -> Option<&Ambiente> {
        self.ambientes.iter().find(|ambiente| ambiente.id() == id)
    }

    /// El pedido o, si falta, Estándar.
    pub fn elegir(&self, id: &AmbienteId) -> &Ambiente {
        self.buscar(id)
            .or_else(|| self.buscar(&AmbienteId::ESTANDAR))
            .expect("Estándar siempre está")
    }

    /// Qué decir si el ambiente guardado no está. El ajuste no se toca: si vuelve el archivo,
    /// vuelve el ambiente.
    pub fn aviso_si_falta(&self, id: &AmbienteId, idioma: Idioma) -> Option<String> {
        self.buscar(id)
            .is_none()
            .then(|| idioma::ajustes::amb_falta_elegido(idioma, id.as_str()))
    }

    /// Quien ya usa ese id, sin distinguir mayúsculas.
    fn dueno(&self, id: &str) -> Option<&Ambiente> {
        self.ambientes
            .iter()
            .find(|ambiente| ambiente.id().as_str().eq_ignore_ascii_case(id))
    }
}

/// En el orden del selector.
const FABRICA: [&str; 14] = [
    include_str!("../../ambientes/Estandar.toml"),
    include_str!("../../ambientes/RetroTv.toml"),
    include_str!("../../ambientes/Solarpunk.toml"),
    include_str!("../../ambientes/Cyberpunk.toml"),
    include_str!("../../ambientes/Anime.toml"),
    include_str!("../../ambientes/Vaporwave.toml"),
    include_str!("../../ambientes/FosforoVerde.toml"),
    include_str!("../../ambientes/HoraDorada.toml"),
    include_str!("../../ambientes/PlanoTecnico.toml"),
    include_str!("../../ambientes/Serigrafia.toml"),
    include_str!("../../ambientes/AuroraBoreal.toml"),
    include_str!("../../ambientes/Celuloide.toml"),
    include_str!("../../ambientes/ConsolaPortatil.toml"),
    include_str!("../../ambientes/TintaJaponesa.toml"),
];

static CATALOGO: LazyLock<RwLock<Arc<Catalogo>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Catalogo::de_fabrica())));

/// Los ambientes disponibles ahora.
pub fn catalogo() -> Arc<Catalogo> {
    CATALOGO
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub fn instalar(catalogo: Catalogo) {
    *CATALOGO.write().unwrap_or_else(|error| error.into_inner()) = Arc::new(catalogo);
}
