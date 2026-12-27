//! Idiomas de la interfaz: inglés por defecto y español.
//!
//! Cada texto visible vive aquí en ambos idiomas para que olvidar uno sea un error de compilación.

macro_rules! pares {
    ($(
        $(#[$meta:meta])*
        pub const $name:ident = ($en:expr, $es:expr);
    )*) => {
        $(
            $(#[$meta])*
            pub const $name: crate::idioma::Par = crate::idioma::Par::new($en, $es);
        )*
        #[cfg(test)]
        pub const TODOS_PARES: &[(&str, crate::idioma::Par)] = &[
            $((stringify!($name), $name)),*
        ];
    };
}

pub mod ajustes;
pub mod biblioteca;
pub mod crear;
pub mod dividida;
pub mod errores;
pub mod fallos;
pub mod general;
pub mod handlers;
pub mod mandos;
pub mod mods;
pub mod partida;
pub mod amigos;
pub mod sala;
pub mod secciones;
pub mod tablero;
pub mod teso;

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// Idioma activo de la interfaz. Sin valor guardado se usa inglés.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Idioma {
    #[default]
    #[serde(alias = "en")]
    En,
    #[serde(alias = "es")]
    Es,
}

impl Idioma {
    pub const ALL: [Self; 2] = [Self::En, Self::Es];

    pub const fn codigo(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
        }
    }

    pub const fn nombre(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
        }
    }

    const fn a_u8(self) -> u8 {
        match self {
            Self::En => 0,
            Self::Es => 1,
        }
    }

    const fn desde_u8(valor: u8) -> Self {
        match valor {
            1 => Self::Es,
            _ => Self::En,
        }
    }
}

/// Texto estático en ambos idiomas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Par {
    pub en: &'static str,
    pub es: &'static str,
}

impl Par {
    pub const fn new(en: &'static str, es: &'static str) -> Self {
        Self { en, es }
    }

    pub const fn get(self, idioma: Idioma) -> &'static str {
        match idioma {
            Idioma::En => self.en,
            Idioma::Es => self.es,
        }
    }
}

static ACTUAL: AtomicU8 = AtomicU8::new(0);

/// Idioma activo en hilos de fondo donde no se pasa `App`.
pub fn actual() -> Idioma {
    Idioma::desde_u8(ACTUAL.load(Ordering::Relaxed))
}

/// Actualiza el idioma activo para hilos de fondo (como `bridge` o el ícono junto al reloj).
pub fn fijar_actual(idioma: Idioma) {
    ACTUAL.store(idioma.a_u8(), Ordering::Relaxed);
}

/// Fija el idioma global mientras corre `f` y lo restaura al salir, en serie con otras pruebas
/// que también lo cambien.
#[cfg(test)]
pub fn con_idioma_global<R>(idioma: Idioma, f: impl FnOnce() -> R) -> R {
    use std::sync::{Mutex, OnceLock};
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _guard = LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner());
    struct Restaura(Idioma);
    impl Drop for Restaura {
        fn drop(&mut self) {
            fijar_actual(self.0);
        }
    }
    let anterior = actual();
    let _restaura = Restaura(anterior);
    fijar_actual(idioma);
    f()
}

#[cfg(test)]
mod pruebas;
