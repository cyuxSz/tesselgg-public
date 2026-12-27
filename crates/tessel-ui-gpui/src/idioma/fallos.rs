use super::Idioma;

/// Al abrir, después de que un fallo cerrara la app.
pub fn se_cerro(idioma: Idioma, archivo: &str) -> String {
    match idioma {
        Idioma::En => format!(
            "TesselGG closed because of an error last time. What happened was saved on this PC and was not sent to anyone: {archivo}"
        ),
        Idioma::Es => format!(
            "TesselGG se cerró por un error la última vez. Lo que pasó quedó guardado en este equipo y no se envió a nadie: {archivo}"
        ),
    }
}
