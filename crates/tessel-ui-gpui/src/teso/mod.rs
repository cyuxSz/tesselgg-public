//! Tesos: las mascotas de TesselGG. Un Teso es solo números; el dibujo siempre es nuestro.

pub mod adornos;
pub mod codigo;
pub mod dibujo;
pub mod editor;
pub mod imagenes;
pub mod mandos;
pub mod modelo;

pub use codigo::CodigoError;
pub use dibujo::Vista;
pub use mandos::Mando;
pub use modelo::{de_asiento, Adorno, Parte, Teso, LISTOS};
