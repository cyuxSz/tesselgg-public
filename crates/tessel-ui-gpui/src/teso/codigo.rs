//! Código para compartir: `TESO-` y los números del Teso en base64 para direcciones web.
//!
//! Bytes: versión, 14 partes, cantidad de adornos, 7 por adorno y 4 de comprobación.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use super::modelo::{Adorno, Parte, Teso, MAX_ADORNOS};
use crate::idioma::{self, Idioma};

const PREFIJO: &str = "TESO-";
const VERSION: u8 = 1;
const PARTES: usize = Parte::TODAS.len();
const POR_ADORNO: usize = 7;
const SUMA: usize = 4;
const MIN_BYTES: usize = 1 + PARTES + 1 + SUMA;
const MAX_BYTES: usize = MIN_BYTES + MAX_ADORNOS * POR_ADORNO;
/// Letras del código más largo posible, con prefijo.
pub const MAX_LARGO: usize = PREFIJO.len() + (MAX_BYTES * 4).div_ceil(3);
const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Por qué no se aceptó un código.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodigoError {
    Vacio,
    SinPrefijo,
    Largo,
    Incompleto,
    Letra,
    Version(u8),
    Suma,
    Rango,
}

impl CodigoError {
    pub fn mensaje(self, idioma: Idioma) -> String {
        match self {
            Self::Vacio => idioma::teso::COD_VACIO.get(idioma).to_owned(),
            Self::SinPrefijo => idioma::teso::cod_prefijo_invalido(idioma, PREFIJO),
            Self::Largo => idioma::teso::COD_LARGO.get(idioma).to_owned(),
            Self::Incompleto => idioma::teso::COD_CORTO.get(idioma).to_owned(),
            Self::Letra => idioma::teso::COD_CARACTER.get(idioma).to_owned(),
            Self::Version(v) => idioma::teso::cod_version_desconocida(idioma, v),
            Self::Suma => idioma::teso::COD_DANADO.get(idioma).to_owned(),
            Self::Rango => idioma::teso::COD_RANGO.get(idioma).to_owned(),
        }
    }
}

impl fmt::Display for CodigoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.mensaje(Idioma::En))
    }
}

impl std::error::Error for CodigoError {}

fn suma(datos: &[u8]) -> [u8; SUMA] {
    let hash = Sha256::new()
        .chain_update(PREFIJO)
        .chain_update(datos)
        .finalize();
    std::array::from_fn(|i| hash[i])
}

fn a_letras(bytes: &[u8]) -> String {
    let mut texto = String::with_capacity(PREFIJO.len() + (bytes.len() * 4).div_ceil(3));
    texto.push_str(PREFIJO);
    for grupo in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| (n << 8) | u32::from(*grupo.get(i).unwrap_or(&0)));
        for i in 0..=grupo.len() {
            texto.push(char::from(ALFABETO[((n >> (18 - 6 * i)) & 63) as usize]));
        }
    }
    texto
}

/// Solo acepta la forma exacta que escribe `a_letras`: cada Teso tiene un único código.
fn a_bytes(letras: &str) -> Result<Vec<u8>, CodigoError> {
    let mut bytes = Vec::with_capacity(letras.len() * 3 / 4);
    for grupo in letras.as_bytes().chunks(4) {
        let mut n = 0;
        for i in 0..4 {
            let valor = match grupo.get(i) {
                Some(letra) => ALFABETO
                    .iter()
                    .position(|a| a == letra)
                    .ok_or(CodigoError::Letra)?,
                None => 0,
            };
            n = (n << 6) | valor as u32;
        }
        let utiles = grupo.len() * 6 / 8;
        if utiles == 0 {
            return Err(CodigoError::Incompleto);
        }
        let todos = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        // Bits sueltos al final: se cortó al copiar.
        if todos[utiles..].iter().any(|sobra| *sobra != 0) {
            return Err(CodigoError::Incompleto);
        }
        bytes.extend(&todos[..utiles]);
    }
    Ok(bytes)
}

impl Teso {
    pub fn codigo(&self) -> String {
        let mut datos = Vec::with_capacity(MAX_BYTES);
        datos.push(VERSION);
        datos.extend(self.partes());
        datos.push(self.adornos().len() as u8);
        for adorno in self.adornos() {
            let (x, y) = adorno.posicion();
            datos.extend([
                adorno.tipo(),
                x as i8 as u8,
                y as i8 as u8,
                adorno.tamano() as u8,
            ]);
            datos.extend(adorno.giro().to_be_bytes());
            // El bit alto del color guarda si está volteado.
            datos.push(adorno.color() | (u8::from(adorno.espejo()) << 7));
        }
        datos.extend(suma(&datos));
        a_letras(&datos)
    }

    /// Valida todo antes de devolver nada.
    pub fn desde_codigo(texto: &str) -> Result<Self, CodigoError> {
        let texto = texto.trim();
        if texto.is_empty() {
            return Err(CodigoError::Vacio);
        }
        let letras = texto
            .strip_prefix(PREFIJO)
            .ok_or(CodigoError::SinPrefijo)?;
        if texto.len() > MAX_LARGO {
            return Err(CodigoError::Largo);
        }
        let bytes = a_bytes(letras)?;
        match bytes.first() {
            None => return Err(CodigoError::Incompleto),
            Some(&VERSION) => {}
            Some(&otra) => return Err(CodigoError::Version(otra)),
        }
        if bytes.len() < MIN_BYTES {
            return Err(CodigoError::Incompleto);
        }
        let (datos, comprobacion) = bytes.split_at(bytes.len() - SUMA);
        if suma(datos) != comprobacion {
            return Err(CodigoError::Suma);
        }
        let partes = std::array::from_fn(|i| datos[1 + i]);
        let cantidad = usize::from(datos[1 + PARTES]);
        let resto = &datos[2 + PARTES..];
        if resto.len() != cantidad * POR_ADORNO {
            return Err(CodigoError::Incompleto);
        }
        let adornos = resto
            .chunks_exact(POR_ADORNO)
            .map(|a| {
                Adorno::new(
                    a[0],
                    (i16::from(a[1] as i8), i16::from(a[2] as i8)),
                    a[3].into(),
                    i16::from_be_bytes([a[4], a[5]]),
                    a[6] & 0x7F,
                    a[6] >> 7 == 1,
                )
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(CodigoError::Rango)?;
        Self::new(partes, adornos).ok_or(CodigoError::Rango)
    }
}

// En los ajustes se guarda el mismo código, con la misma validación al leerlo.
impl Serialize for Teso {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.codigo())
    }
}

impl<'de> Deserialize<'de> for Teso {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let codigo = String::deserialize(deserializer)?;
        Self::desde_codigo(&codigo).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teso::{modelo::ANIMALES, LISTOS};

    fn lleno() -> Teso {
        let mut teso = Teso::default();
        for i in 0..MAX_ADORNOS as i16 {
            let lado = if i % 2 == 0 { 1 } else { -1 };
            let adorno = Adorno::new(
                i as u8,
                (75 * lado, -90 + i * 13),
                220,
                180 * lado,
                7,
                i % 3 == 0,
            );
            assert!(teso.poner_adorno(adorno.unwrap()));
        }
        teso
    }

    /// Un código bien sellado con esos datos, para probar lo que viene después de la suma.
    fn sellado(cambio: impl FnOnce(&mut Vec<u8>)) -> String {
        let mut datos = a_bytes(lleno().codigo().strip_prefix(PREFIJO).unwrap()).unwrap();
        datos.truncate(datos.len() - SUMA);
        cambio(&mut datos);
        datos.extend(suma(&datos));
        a_letras(&datos)
    }

    #[test]
    fn codes_survive_the_round_trip() {
        let mut tesos: Vec<Teso> = LISTOS.iter().map(|t| t.1.clone()).collect();
        tesos.push(lleno());
        tesos.extend((0..300).map(|_| Teso::al_azar(&mut rand::thread_rng())));
        for teso in tesos {
            let codigo = teso.codigo();
            assert!(codigo.len() <= MAX_LARGO);
            assert_eq!(Teso::desde_codigo(&codigo), Ok(teso.clone()));
            assert_eq!(Teso::desde_codigo(&format!("  {codigo}\r\n")), Ok(teso));
        }
        assert_eq!(lleno().codigo().len(), MAX_LARGO);
    }

    #[test]
    fn codes_of_animals_not_offered_are_kept_as_they_are() {
        // Un código ya compartido antes de ofrecer solo gatos, con cada animal y cada oreja.
        for (especie, animal) in ANIMALES.iter().enumerate() {
            for orejas in 0..Parte::Orejas.cantidad() {
                let teso = animal.con(Parte::Orejas, orejas);
                let leido = Teso::desde_codigo(&teso.codigo()).unwrap();
                assert_eq!(leido, teso);
                assert_eq!(usize::from(leido.parte(Parte::Especie)), especie);
            }
        }
    }

    #[test]
    fn any_changed_or_missing_letter_is_rejected() {
        let codigo = lleno().codigo();
        for i in 0..codigo.len() {
            assert!(Teso::desde_codigo(&codigo[..i]).is_err(), "cortado en {i}");
            for letra in ["A", "z", "_", "<"] {
                let mut otro = codigo.clone();
                otro.replace_range(i..=i, letra);
                if otro != codigo {
                    assert!(Teso::desde_codigo(&otro).is_err(), "{letra} en {i}");
                }
            }
        }
    }

    #[test]
    fn each_failure_says_why() {
        let codigo = Teso::default().codigo();
        let cortado = &codigo[..codigo.len() - 4];
        for (texto, error) in [
            ("", CodigoError::Vacio),
            ("  \n", CodigoError::Vacio),
            ("hola", CodigoError::SinPrefijo),
            ("teso-AQAA", CodigoError::SinPrefijo),
            ("TESO-", CodigoError::Incompleto),
            ("TESO-AQ", CodigoError::Incompleto),
            (cortado, CodigoError::Incompleto),
            ("TESO-<svg onload=1>", CodigoError::Letra),
            ("TESO-ñandú", CodigoError::Letra),
            (&codigo.replace("TESO-AQ", "TESO-AR"), CodigoError::Suma),
            (&format!("TESO-{}", "A".repeat(100_000)), CodigoError::Largo),
            (&sellado(|d| d[0] = 2), CodigoError::Version(2)),
        ] {
            assert_eq!(Teso::desde_codigo(texto), Err(error), "{texto:.40}");
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn sealed_codes_with_numbers_out_of_range_are_rejected() {
        let base = 2 + PARTES;
        for (i, parte) in Parte::TODAS.into_iter().enumerate() {
            let codigo = sellado(|d| d[1 + i] = parte.cantidad());
            let resultado = Teso::desde_codigo(&codigo);
            assert_eq!(resultado, Err(CodigoError::Rango), "{parte:?}");
        }
        for (campo, valor) in [
            (0, 18),
            (0, 255),
            (1, 76),
            (1, 0x80),
            (2, 59),
            (2, 0x80),
            (3, 29),
            (3, 221),
            (4, 0x7F),
            (6, 8),
            (6, 0x88),
        ] {
            let codigo = sellado(|d| d[base + campo] = valor);
            let resultado = Teso::desde_codigo(&codigo);
            assert_eq!(resultado, Err(CodigoError::Rango), "{campo} {valor}");
        }
        for cantidad in [11, 13, 255] {
            let codigo = sellado(|d| d[base - 1] = cantidad);
            assert_eq!(Teso::desde_codigo(&codigo), Err(CodigoError::Incompleto));
        }
        // Trece adornos de verdad ya no caben en el largo permitido.
        let de_mas = sellado(|d| {
            d[base - 1] = 13;
            d.extend([0, 0, 0, 100, 0, 0, 0]);
        });
        assert_eq!(Teso::desde_codigo(&de_mas), Err(CodigoError::Largo));
    }
}
