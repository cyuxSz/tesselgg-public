//! Datos de un Teso. Todo índice y número está siempre en rango: solo se crea por aquí.

use std::sync::LazyLock;

use rand::Rng;

use super::adornos::ADORNOS;

/// Cuántos animales se ofrecen, en el orden de `Parte::Especie`: 1 es solo el gato; 5, todos.
/// Los que no se ofrecen siguen siendo válidos si ya estaban guardados o llegan en un código.
pub const ANIMALES_OFRECIDOS: u8 = 1;
const _: () = assert!(ANIMALES_OFRECIDOS >= 1 && ANIMALES_OFRECIDOS <= 5);

const OREJAS_DE_GATO: u8 = 5;

pub const MAX_ADORNOS: usize = 12;
pub const RANGO_X: (i16, i16) = (-75, 75);
pub const RANGO_Y: (i16, i16) = (-90, 58);
pub const RANGO_TAMANO: (i16, i16) = (30, 220);
pub const RANGO_GIRO: (i16, i16) = (-180, 180);

pub const COLORES: [(u32, &str); 8] = [
    (0xD92C54, "Rojo"),
    (0x3E78C9, "Azul"),
    (0x3AA88A, "Verde"),
    (0xF2B632, "Amarillo"),
    (0x6B4FA3, "Violeta"),
    (0xE07A9B, "Rosa"),
    (0x2B2547, "Tinta"),
    (0xF4EDE0, "Crema"),
];
pub const PELAJES: [(u32, &str); 10] = [
    (0xFFFFFF, "Blanco"),
    (0xF3DCB8, "Crema"),
    (0xE39A55, "Naranja"),
    (0xA7A3BA, "Gris"),
    (0x4A4275, "Noche"),
    (0xF0A8BF, "Rosa"),
    (0x9FD8C8, "Menta"),
    (0x8A5A44, "Café"),
    (0x9CC4EE, "Cielo"),
    (0xF4D670, "Limón"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parte {
    Especie,
    Pelaje,
    Color,
    Orejas,
    Pelo,
    ColorPelo,
    Manchas,
    ColorManchas,
    OjoIzquierdo,
    OjoDerecho,
    Boca,
    Mejillas,
    Fondo,
    ColorFondo,
}

impl Parte {
    /// En el orden en que se guardan en el código; no se reordena.
    pub const TODAS: [Self; 14] = [
        Self::Especie,
        Self::Pelaje,
        Self::Color,
        Self::Orejas,
        Self::Pelo,
        Self::ColorPelo,
        Self::Manchas,
        Self::ColorManchas,
        Self::OjoIzquierdo,
        Self::OjoDerecho,
        Self::Boca,
        Self::Mejillas,
        Self::Fondo,
        Self::ColorFondo,
    ];

    /// Los colores posibles si la parte es un color.
    pub fn colores(self) -> Option<&'static [(u32, &'static str)]> {
        match self {
            Self::Color | Self::ColorPelo | Self::ColorManchas => Some(&PELAJES),
            Self::ColorFondo => Some(&COLORES),
            _ => None,
        }
    }

    /// Nombres de las formas posibles; vacío si la parte es un color.
    pub fn formas(self) -> &'static [&'static str] {
        match self {
            Self::Especie => &["Gato", "Perro", "Conejo", "Oso", "Zorro"],
            Self::Pelaje => &["Corto", "Esponjoso", "Rizado", "Pecho claro"],
            Self::Orejas => &[
                "Puntiagudas",
                "Redondas",
                "Dobladas",
                "De lince",
                "Una caída",
                "Colgantes",
                "Largas",
                "Grandes",
            ],
            Self::Pelo => &["Sin pelo", "Flequillo", "Mechón", "Cresta", "Rizos", "Melena"],
            Self::Manchas => {
                &["Sin manchas", "Antifaz", "Parche", "Rayas", "Mitad", "Lunares", "Lucero"]
            }
            Self::OjoIzquierdo | Self::OjoDerecho => &[
                "Punto", "Brillo", "Feliz", "Dormido", "Serio", "Estrella", "Corazón", "Fiero",
                "Lente", "Cruz", "Felino", "Mareado",
            ],
            Self::Boca => {
                &["Sencilla", "Sonrisa", "Sorpresa", "Lengua", "Colmillo", "Carcajada", "Dientes"]
            }
            Self::Mejillas => &["Lisas", "Bigotes", "Rubor", "Pecas"],
            Self::Fondo => &["Liso", "Puntos", "Rayos", "Mosaico", "Franjas", "Sol"],
            Self::Color | Self::ColorPelo | Self::ColorManchas | Self::ColorFondo => &[],
        }
    }

    pub fn cantidad(self) -> u8 {
        self.colores().map_or(self.formas().len(), <[_]>::len) as u8
    }

    /// Cuántas opciones se dan a elegir; las demás son válidas, pero no se enseñan.
    pub fn ofrecidas(self) -> u8 {
        match self {
            Self::Especie => ANIMALES_OFRECIDOS,
            // Las últimas son de perro, conejo y zorro.
            Self::Orejas if ANIMALES_OFRECIDOS == 1 => OREJAS_DE_GATO,
            _ => self.cantidad(),
        }
    }
}

/// Figura suelta que se coloca libremente sobre el Teso.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Adorno {
    tipo: u8,
    x: i16,
    y: i16,
    tamano: i16,
    giro: i16,
    color: u8,
    espejo: bool,
}

impl Adorno {
    /// `None` si algún valor está fuera de rango.
    pub fn new(
        tipo: u8,
        (x, y): (i16, i16),
        tamano: i16,
        giro: i16,
        color: u8,
        espejo: bool,
    ) -> Option<Self> {
        let en = |v: i16, (min, max): (i16, i16)| (min..=max).contains(&v);
        (usize::from(tipo) < ADORNOS.len()
            && usize::from(color) < COLORES.len()
            && en(x, RANGO_X)
            && en(y, RANGO_Y)
            && en(tamano, RANGO_TAMANO)
            && en(giro, RANGO_GIRO))
        .then_some(Self {
            tipo,
            x,
            y,
            tamano,
            giro,
            color,
            espejo,
        })
    }

    /// Recién añadido: en su lugar y con su color de costumbre.
    pub fn de_tipo(tipo: u8) -> Option<Self> {
        let info = ADORNOS.get(usize::from(tipo))?;
        Self::new(tipo, info.lugar, 100, 0, info.color, false)
    }

    pub fn tipo(&self) -> u8 {
        self.tipo
    }
    pub fn posicion(&self) -> (i16, i16) {
        (self.x, self.y)
    }
    pub fn tamano(&self) -> i16 {
        self.tamano
    }
    pub fn giro(&self) -> i16 {
        self.giro
    }
    pub fn color(&self) -> u8 {
        self.color
    }
    pub fn espejo(&self) -> bool {
        self.espejo
    }
    pub fn nombre(&self) -> &'static str {
        ADORNOS[usize::from(self.tipo)].nombre
    }

    // Los cambios del editor se quedan en el límite en vez de fallar.
    pub fn mover_a(&mut self, x: f32, y: f32) {
        self.x = (x.round() as i16).clamp(RANGO_X.0, RANGO_X.1);
        self.y = (y.round() as i16).clamp(RANGO_Y.0, RANGO_Y.1);
    }
    pub fn poner_tamano(&mut self, tamano: i16) {
        self.tamano = tamano.clamp(RANGO_TAMANO.0, RANGO_TAMANO.1);
    }
    pub fn poner_giro(&mut self, giro: i16) {
        self.giro = giro.clamp(RANGO_GIRO.0, RANGO_GIRO.1);
    }
    pub fn poner_color(&mut self, color: u8) {
        self.color = color.min(COLORES.len() as u8 - 1);
    }
    pub fn voltear(&mut self) {
        self.espejo = !self.espejo;
    }

    /// Si un punto del lienzo cae sobre la figura, contando giro y tamaño.
    pub fn contiene(&self, x: f32, y: f32) -> bool {
        let (dx, dy) = (x - f32::from(self.x), y - f32::from(self.y));
        let (sin, cos) = f32::from(-self.giro).to_radians().sin_cos();
        let escala = f32::from(self.tamano) / 100.;
        let mut local = ((dx * cos - dy * sin) / escala, (dx * sin + dy * cos) / escala);
        if self.espejo {
            local.0 = -local.0;
        }
        let (x0, y0, x1, y1) = ADORNOS[usize::from(self.tipo)].caja;
        (x0..=x1).contains(&local.0) && (y0..=y1).contains(&local.1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Teso {
    partes: [u8; Parte::TODAS.len()],
    adornos: Vec<Adorno>,
}

impl Default for Teso {
    fn default() -> Self {
        LISTOS[0].1.clone()
    }
}

impl Teso {
    /// `None` si algo está fuera de rango.
    pub fn new(partes: [u8; Parte::TODAS.len()], adornos: Vec<Adorno>) -> Option<Self> {
        (adornos.len() <= MAX_ADORNOS
            && Parte::TODAS
                .iter()
                .zip(partes)
                .all(|(parte, valor)| valor < parte.cantidad()))
        .then_some(Self { partes, adornos })
    }

    pub fn parte(&self, parte: Parte) -> u8 {
        self.partes[parte as usize]
    }

    pub fn partes(&self) -> [u8; Parte::TODAS.len()] {
        self.partes
    }

    /// Copia con una parte cambiada. Al cambiar de animal también toma sus orejas.
    pub fn con(&self, parte: Parte, valor: u8) -> Self {
        let mut teso = self.clone();
        teso.partes[parte as usize] = valor.min(parte.cantidad() - 1);
        if parte == Parte::Especie {
            teso.partes[Parte::Orejas as usize] = [0, 5, 6, 1, 7][usize::from(teso.parte(parte))];
        }
        teso
    }

    /// Las partes que se distinguen en el dibujo: sin los colores de lo que no lleva, y sin las
    /// manchas del mismo color que su pelaje.
    fn a_la_vista(&self) -> [u8; Parte::TODAS.len()] {
        let mut partes = self.partes;
        if self.parte(Parte::Pelo) == 0 {
            partes[Parte::ColorPelo as usize] = 0;
        }
        if self.parte(Parte::Manchas) == 0
            || self.parte(Parte::ColorManchas) == self.parte(Parte::Color)
        {
            partes[Parte::Manchas as usize] = 0;
            partes[Parte::ColorManchas as usize] = 0;
        }
        partes
    }

    /// Si los dos se ven iguales, aunque cambie algo que no se nota.
    pub fn se_ve_como(&self, otro: &Self) -> bool {
        self.a_la_vista() == otro.a_la_vista() && self.adornos == otro.adornos
    }

    pub fn sin_adornos(&self) -> Self {
        Self {
            partes: self.partes,
            adornos: Vec::new(),
        }
    }

    pub fn adornos(&self) -> &[Adorno] {
        &self.adornos
    }

    pub fn adorno_mut(&mut self, indice: usize) -> Option<&mut Adorno> {
        self.adornos.get_mut(indice)
    }

    /// Falso si ya no caben más.
    pub fn poner_adorno(&mut self, adorno: Adorno) -> bool {
        let cabe = self.adornos.len() < MAX_ADORNOS;
        if cabe {
            self.adornos.push(adorno);
        }
        cabe
    }

    pub fn quitar_adorno(&mut self, indice: usize) -> Option<Adorno> {
        (indice < self.adornos.len()).then(|| self.adornos.remove(indice))
    }

    /// El adorno de más arriba que toca ese punto.
    pub fn adorno_en(&self, x: f32, y: f32) -> Option<usize> {
        self.adornos.iter().rposition(|adorno| adorno.contiene(x, y))
    }

    pub fn al_azar(rng: &mut impl Rng) -> Self {
        let mut partes = Parte::TODAS.map(|parte| rng.gen_range(0..parte.ofrecidas()));
        // Casi siempre los dos ojos iguales.
        if rng.gen_ratio(3, 4) {
            partes[Parte::OjoDerecho as usize] = partes[Parte::OjoIzquierdo as usize];
        }
        let color = partes[Parte::Color as usize];
        let manchas = &mut partes[Parte::ColorManchas as usize];
        if *manchas == color {
            *manchas = (color + 1) % PELAJES.len() as u8;
        }
        let adornos = rng
            .gen_ratio(3, 4)
            .then(|| Adorno::de_tipo(rng.gen_range(0..ADORNOS.len() as u8)))
            .flatten()
            .into_iter()
            .collect();
        Self { partes, adornos }
    }
}

/// Seis gatos para elegir; el primero es el predeterminado.
pub static LISTOS: LazyLock<[(&str, Teso); 6]> = LazyLock::new(|| {
    let adorno = |tipo| vec![Adorno::de_tipo(tipo).expect("adorno conocido")];
    let teso = |partes, adornos| Teso::new(partes, adornos).expect("Teso en rango");
    // especie, pelaje, color, orejas, pelo, su color, manchas, su color, ojos, boca, mejillas, fondo, su color
    [
        ("Nube", teso([0, 0, 0, 0, 0, 2, 0, 3, 1, 1, 1, 1, 5, 0], vec![])),
        ("Canela", teso([0, 0, 2, 2, 0, 7, 3, 7, 2, 2, 3, 1, 1, 1], adorno(10))),
        ("Copo", teso([0, 1, 1, 3, 5, 0, 1, 7, 0, 0, 0, 1, 3, 4], adorno(3))),
        ("Miel", teso([0, 0, 9, 4, 1, 2, 2, 7, 5, 5, 5, 3, 2, 2], vec![])),
        ("Brasa", teso([0, 1, 7, 7, 3, 2, 4, 2, 7, 7, 4, 0, 4, 3], vec![])),
        ("Luna", teso([0, 0, 4, 3, 0, 8, 6, 3, 10, 10, 1, 1, 2, 5], adorno(0))),
    ]
});

/// Uno de cada animal, también los que aún no se ofrecen: para la hoja de revisión y las pruebas.
pub static ANIMALES: LazyLock<[Teso; 5]> = LazyLock::new(|| {
    let teso = |partes, adornos| Teso::new(partes, adornos).expect("Teso en rango");
    let adorno = |tipo| vec![Adorno::de_tipo(tipo).expect("adorno conocido")];
    [
        Teso::default(),
        teso([1, 0, 2, 5, 2, 7, 2, 1, 0, 0, 3, 0, 1, 1], adorno(10)),
        teso([2, 1, 5, 6, 0, 0, 0, 0, 1, 1, 6, 2, 3, 4], adorno(3)),
        teso([3, 0, 7, 1, 0, 1, 0, 1, 2, 2, 1, 2, 2, 3], vec![]),
        teso([4, 1, 2, 7, 0, 7, 0, 0, 7, 7, 4, 0, 4, 2], vec![]),
    ]
});

/// Dos gatos más para que ocho asientos tengan ocho Tesos.
static EXTRA: LazyLock<[Teso; 2]> = LazyLock::new(|| {
    let teso = |partes| Teso::new(partes, Vec::new()).expect("Teso en rango");
    [
        teso([0, 2, 3, 0, 4, 0, 5, 0, 3, 3, 2, 3, 3, 7]),
        teso([0, 3, 6, 0, 2, 4, 0, 0, 8, 8, 1, 2, 0, 6]),
    ]
});

/// El asiento 0 es el del usuario; los demás llevan siempre el mismo, distinto de todos.
pub fn de_asiento(asiento: usize, propio: &Teso) -> &Teso {
    let asiento = asiento % 8;
    if asiento == 0 {
        return propio;
    }
    let fijo = |i: usize| LISTOS.get(i).map_or_else(|| &EXTRA[i - LISTOS.len()], |t| &t.1);
    let suyo = fijo(asiento);
    // El usuario puede haber elegido justo ese: queda libre el predeterminado.
    if suyo.se_ve_como(propio) { fijo(0) } else { suyo }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_options_and_rejects_the_next_one() {
        let base = Teso::default();
        for (i, parte) in Parte::TODAS.into_iter().enumerate() {
            assert_eq!(parte as usize, i);
            assert!(parte.cantidad() >= 4);
            let mut partes = base.partes();
            partes[i] = parte.cantidad() - 1;
            assert!(Teso::new(partes, vec![]).is_some());
            partes[i] += 1;
            assert!(Teso::new(partes, vec![]).is_none());
        }
    }

    #[test]
    fn eight_seats_have_eight_different_tesos() {
        let mut propios: Vec<Teso> = LISTOS.iter().map(|t| t.1.clone()).collect();
        propios.extend(EXTRA.iter().cloned());
        propios.push(Teso::default().con(Parte::Boca, 3));
        propios.extend(ANIMALES.iter().cloned());
        for propio in &propios {
            assert_eq!(de_asiento(0, propio), propio);
            for a in 0..8 {
                assert!(a == 0 || de_asiento(a, propio).parte(Parte::Especie) == 0);
                for b in 0..a {
                    assert_ne!(de_asiento(a, propio), de_asiento(b, propio), "{a} {b}");
                }
            }
        }
    }

    #[test]
    fn seats_differ_in_what_can_be_seen() {
        use crate::teso::{dibujo::svg, Vista};
        let fijos: Vec<Teso> =
            LISTOS.iter().map(|t| t.1.clone()).chain(EXTRA.iter().cloned()).collect();
        let mut ocultos = 0;
        for base in &fijos {
            for parte in [Parte::ColorPelo, Parte::ColorManchas] {
                for color in 0..parte.cantidad() {
                    let propio = base.con(parte, color);
                    let dibujo = svg(&propio, Vista::Busto, 64);
                    ocultos += usize::from(propio != *base && dibujo == svg(base, Vista::Busto, 64));
                    for asiento in 1..8 {
                        let otro = de_asiento(asiento, &propio);
                        assert!(!otro.se_ve_como(&propio), "{asiento} {propio:?}");
                        assert_ne!(svg(otro, Vista::Busto, 64), dibujo, "{asiento} {propio:?}");
                    }
                }
            }
        }
        assert!(ocultos > 0);

        // Manchas del color del pelaje: hay manchas, pero no se ven.
        let liso = &EXTRA[1];
        let camuflado = liso
            .con(Parte::Manchas, 2)
            .con(Parte::ColorManchas, liso.parte(Parte::Color));
        assert!(camuflado.se_ve_como(liso));
        assert!((1..8).all(|asiento| !de_asiento(asiento, &camuflado).se_ve_como(&camuflado)));
        // Un color que sí se ve distingue.
        assert!(!liso.se_ve_como(&liso.con(Parte::ColorPelo, 1)));
    }

    #[test]
    fn the_review_set_has_one_of_each_animal() {
        assert_eq!(ANIMALES.len(), usize::from(Parte::Especie.cantidad()));
        for (especie, teso) in ANIMALES.iter().enumerate() {
            assert_eq!(usize::from(teso.parte(Parte::Especie)), especie);
        }
    }

    #[test]
    fn ready_ones_and_seats_are_clearly_different_cats() {
        assert_eq!(LISTOS[0].0, "Nube");
        assert_eq!(LISTOS[0].1.partes(), [0, 0, 0, 0, 0, 2, 0, 3, 1, 1, 1, 1, 5, 0]);
        assert!(LISTOS[0].1.adornos().is_empty());
        let gatos: Vec<&Teso> = LISTOS.iter().map(|t| &t.1).chain(EXTRA.iter()).collect();
        // Solo lo que se ve siempre: un color de pelo sin pelo no distingue a nadie.
        let visibles = [
            Parte::Pelaje,
            Parte::Orejas,
            Parte::Pelo,
            Parte::Manchas,
            Parte::OjoIzquierdo,
            Parte::Boca,
            Parte::Mejillas,
            Parte::Fondo,
        ];
        for (i, a) in gatos.iter().enumerate() {
            assert_eq!(a.parte(Parte::Especie), 0);
            for b in &gatos[..i] {
                assert_ne!(a.parte(Parte::Color), b.parte(Parte::Color));
                assert_ne!(a.parte(Parte::ColorFondo), b.parte(Parte::ColorFondo));
                let distintas = visibles.iter().filter(|p| a.parte(**p) != b.parte(**p)).count();
                assert!(distintas >= 4, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn random_tesos_are_always_valid() {
        for _ in 0..500 {
            let teso = Teso::al_azar(&mut rand::thread_rng());
            for parte in Parte::TODAS {
                assert!(teso.parte(parte) < parte.ofrecidas());
            }
            assert_eq!(Teso::new(teso.partes(), teso.adornos().to_vec()), Some(teso));
        }
    }

    #[test]
    fn add_ons_stop_at_twelve_and_stay_in_range() {
        let mut teso = Teso::default();
        for i in 0..MAX_ADORNOS {
            assert!(teso.poner_adorno(Adorno::de_tipo(i as u8).unwrap()));
        }
        assert!(!teso.poner_adorno(Adorno::de_tipo(0).unwrap()));
        assert_eq!(teso.adornos().len(), MAX_ADORNOS);

        let adorno = teso.adorno_mut(0).unwrap();
        adorno.mover_a(1e9, -1e9);
        adorno.poner_tamano(9999);
        adorno.poner_giro(-9999);
        adorno.poner_color(200);
        assert_eq!(adorno.posicion(), (RANGO_X.1, RANGO_Y.0));
        assert_eq!((adorno.tamano(), adorno.giro(), adorno.color()), (220, -180, 7));
    }

    #[test]
    fn clicking_finds_the_top_add_on_even_when_turned() {
        let mut teso = Teso::default();
        teso.poner_adorno(Adorno::new(8, (0, 0), 100, 90, 0, false).unwrap());
        // Los lentes son anchos; girados 90° quedan altos.
        assert_eq!(teso.adorno_en(0., 40.), Some(0));
        assert_eq!(teso.adorno_en(40., 0.), None);
        teso.poner_adorno(Adorno::new(11, (0, 0), 100, 0, 0, false).unwrap());
        assert_eq!(teso.adorno_en(0., 0.), Some(1));
        assert_eq!(teso.adorno_en(70., 50.), None);
    }
}
