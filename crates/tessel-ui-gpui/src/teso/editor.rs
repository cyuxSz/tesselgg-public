//! Estado del editor, sin nada de interfaz: cambios, historial y adorno elegido.

use super::modelo::{Adorno, Parte, Teso, RANGO_GIRO};

const MAX_HISTORIAL: usize = 60;

pub struct Editor {
    /// Como estaba al abrir.
    guardado: Teso,
    actual: Teso,
    atras: Vec<Teso>,
    adelante: Vec<Teso>,
    /// Estado previo al arrastre en curso: todo el arrastre se deshace de una vez.
    gesto: Option<Teso>,
    elegido: Option<usize>,
}

impl Editor {
    pub fn new(teso: Teso) -> Self {
        Self {
            guardado: teso.clone(),
            actual: teso,
            atras: Vec::new(),
            adelante: Vec::new(),
            gesto: None,
            elegido: None,
        }
    }

    pub fn actual(&self) -> &Teso {
        &self.actual
    }
    pub fn elegido(&self) -> Option<usize> {
        self.elegido
    }
    pub fn adorno_elegido(&self) -> Option<&Adorno> {
        self.actual.adornos().get(self.elegido?)
    }
    pub fn puede_deshacer(&self) -> bool {
        !self.atras.is_empty()
    }
    pub fn puede_rehacer(&self) -> bool {
        !self.adelante.is_empty()
    }
    /// Ese Teso ya está en disco: desde ahora solo cuenta como cambio lo que se aparte de él.
    pub fn marcar_guardado(&mut self, teso: Teso) {
        self.guardado = teso;
    }
    pub fn cambiado(&self) -> bool {
        self.actual != self.guardado
    }

    /// Hace un cambio y lo anota en el historial si de verdad cambió algo.
    fn cambiar<T>(&mut self, cambio: impl FnOnce(&mut Self) -> T) -> T {
        self.terminar_gesto();
        let antes = self.actual.clone();
        let resultado = cambio(self);
        self.anotar(antes);
        resultado
    }

    fn anotar(&mut self, antes: Teso) {
        if antes == self.actual {
            return;
        }
        self.atras.push(antes);
        if self.atras.len() > MAX_HISTORIAL {
            self.atras.remove(0);
        }
        self.adelante.clear();
    }

    /// Reemplaza el Teso entero: uno listo, al azar o de un código.
    pub fn poner(&mut self, teso: Teso) {
        self.cambiar(|e| {
            e.actual = teso;
            e.elegido = None;
        });
    }

    pub fn cambiar_parte(&mut self, parte: Parte, valor: u8) {
        self.cambiar(|e| e.actual = e.actual.con(parte, valor));
    }

    pub fn restablecer(&mut self) {
        self.poner(self.guardado.clone());
    }

    pub fn deshacer(&mut self) {
        self.terminar_gesto();
        if let Some(antes) = self.atras.pop() {
            self.adelante.push(std::mem::replace(&mut self.actual, antes));
            self.elegido = None;
        }
    }

    pub fn rehacer(&mut self) {
        self.terminar_gesto();
        if let Some(despues) = self.adelante.pop() {
            self.atras.push(std::mem::replace(&mut self.actual, despues));
            self.elegido = None;
        }
    }

    // ---- Adornos ----

    // Cambiar de adorno termina antes el gesto: lo que falte de él no es para el nuevo.

    pub fn elegir(&mut self, indice: Option<usize>) {
        self.terminar_gesto();
        self.elegido = indice.filter(|i| *i < self.actual.adornos().len());
    }

    /// Pasa al adorno siguiente o al anterior, dando la vuelta.
    pub fn elegir_vecino(&mut self, paso: isize) {
        self.terminar_gesto();
        let total = self.actual.adornos().len() as isize;
        if total > 0 {
            let desde = self
                .elegido
                .map_or(if paso > 0 { -1 } else { 0 }, |i| i as isize);
            self.elegido = Some((desde + paso).rem_euclid(total) as usize);
        }
    }

    fn elegir_ultimo(&mut self) {
        self.elegido = self.actual.adornos().len().checked_sub(1);
    }

    /// Falso si ya están los doce.
    pub fn agregar(&mut self, adorno: Adorno) -> bool {
        self.cambiar(|e| {
            let cupo = e.actual.poner_adorno(adorno);
            if cupo {
                e.elegir_ultimo();
            }
            cupo
        })
    }

    /// Falso si ya están los doce.
    pub fn duplicar(&mut self) -> bool {
        let Some(mut copia) = self.adorno_elegido().copied() else {
            return true;
        };
        let (x, y) = copia.posicion();
        copia.mover_a(f32::from(x) + 10., f32::from(y) + 10.);
        self.agregar(copia)
    }

    pub fn quitar(&mut self) {
        self.cambiar(|e| {
            if let Some(i) = e.elegido.take() {
                e.actual.quitar_adorno(i);
            }
        });
    }

    pub fn al_frente(&mut self) {
        self.cambiar(|e| {
            if let Some(adorno) = e.elegido.and_then(|i| e.actual.quitar_adorno(i)) {
                e.actual.poner_adorno(adorno);
                e.elegir_ultimo();
            }
        });
    }

    /// Cambia el adorno elegido. Durante un gesto no llena el historial.
    pub fn cambiar_adorno(&mut self, cambio: impl FnOnce(&mut Adorno)) {
        let antes = self.gesto.is_none().then(|| self.actual.clone());
        if let Some(adorno) = self.elegido.and_then(|i| self.actual.adorno_mut(i)) {
            cambio(adorno);
            if let Some(antes) = antes {
                self.anotar(antes);
            }
        }
    }

    pub fn mover(&mut self, dx: i16, dy: i16) {
        self.cambiar_adorno(|a| {
            let (x, y) = a.posicion();
            a.mover_a(f32::from(x + dx), f32::from(y + dy));
        });
    }

    /// Gira y da la vuelta al pasar de 180°.
    pub fn girar(&mut self, grados: i16) {
        self.cambiar_adorno(|a| {
            a.poner_giro((a.giro() + grados - RANGO_GIRO.0).rem_euclid(360) + RANGO_GIRO.0);
        });
    }

    pub fn en_gesto(&self) -> bool {
        self.gesto.is_some()
    }

    pub fn empezar_gesto(&mut self) {
        if self.gesto.is_none() {
            self.gesto = Some(self.actual.clone());
        }
    }

    pub fn terminar_gesto(&mut self) {
        if let Some(antes) = self.gesto.take() {
            self.anotar(antes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn con_adornos(n: u8) -> Editor {
        let mut editor = Editor::new(Teso::default());
        for tipo in 0..n {
            assert!(editor.agregar(Adorno::de_tipo(tipo).unwrap()));
        }
        editor
    }

    #[test]
    fn undo_and_redo_walk_the_same_path() {
        let mut editor = Editor::new(Teso::default());
        let pasos: Vec<Teso> = (1..5)
            .map(|v| {
                editor.cambiar_parte(Parte::Especie, v);
                editor.actual().clone()
            })
            .collect();
        for paso in pasos.iter().rev().skip(1) {
            editor.deshacer();
            assert_eq!(editor.actual(), paso);
        }
        editor.deshacer();
        assert!(!editor.cambiado() && !editor.puede_deshacer());
        editor.deshacer();
        for paso in &pasos {
            editor.rehacer();
            assert_eq!(editor.actual(), paso);
        }
        assert!(!editor.puede_rehacer());
        // Un cambio nuevo borra lo que se podía rehacer; uno igual no cuenta.
        editor.deshacer();
        editor.cambiar_parte(Parte::Especie, editor.actual().parte(Parte::Especie));
        assert!(editor.puede_rehacer());
        editor.cambiar_parte(Parte::Boca, 2);
        assert!(!editor.puede_rehacer());
    }

    #[test]
    fn a_whole_drag_is_one_step() {
        let mut editor = con_adornos(1);
        let antes = editor.actual().clone();
        editor.empezar_gesto();
        for x in 0..40 {
            editor.cambiar_adorno(|a| a.mover_a(x as f32, 5.));
        }
        editor.terminar_gesto();
        assert_eq!(editor.adorno_elegido().unwrap().posicion(), (39, 5));
        editor.deshacer();
        assert_eq!(editor.actual(), &antes);

        editor.elegir(Some(0));
        editor.empezar_gesto();
        editor.terminar_gesto();
        assert!(editor.puede_rehacer(), "un clic sin mover no es un cambio");
    }

    #[test]
    fn choosing_another_add_on_ends_the_drag() {
        type Cambio = fn(&mut Editor);
        let cambios: [Cambio; 7] = [
            |e| e.elegir_vecino(1),
            |e| e.elegir(Some(1)),
            |e| e.elegir(None),
            Editor::quitar,
            Editor::al_frente,
            |e| assert!(e.duplicar()),
            |e| e.cambiar_parte(Parte::Boca, 3),
        ];
        for (i, cambio) in cambios.into_iter().enumerate() {
            let mut editor = con_adornos(2);
            editor.elegir(Some(0));
            let otro = editor.actual().adornos()[1];
            let antes = editor.actual().clone();
            editor.empezar_gesto();
            editor.cambiar_adorno(|a| a.mover_a(3., 5.));
            let movido = editor.actual().clone();
            cambio(&mut editor);
            assert!(!editor.en_gesto(), "{i}");
            assert!(editor.actual().adornos().contains(&otro), "{i}");
            // El arrastre queda en el historial como un solo paso.
            if editor.actual() != &movido {
                editor.deshacer();
            }
            assert_eq!(editor.actual(), &movido, "{i}");
            editor.deshacer();
            assert_eq!(editor.actual(), &antes, "{i}");
        }
    }

    #[test]
    fn history_is_bounded() {
        let mut editor = Editor::new(Teso::default());
        for i in 0..200 {
            editor.cambiar_parte(Parte::Color, 1 + i % 2);
        }
        assert_eq!(editor.atras.len(), MAX_HISTORIAL);
    }

    #[test]
    fn add_ons_can_be_handled_without_a_mouse() {
        let mut editor = con_adornos(3);
        editor.elegir(None);
        editor.elegir_vecino(1);
        assert_eq!(editor.elegido(), Some(0));
        editor.elegir_vecino(-1);
        assert_eq!(editor.elegido(), Some(2));
        let (x, y) = editor.adorno_elegido().unwrap().posicion();
        editor.mover(-2, 8);
        let movido = editor.adorno_elegido().unwrap().posicion();
        assert_eq!(movido, (x - 2, y + 8));
        editor.girar(170);
        editor.girar(20);
        assert_eq!(editor.adorno_elegido().unwrap().giro(), -170);
        editor.elegir(Some(0));
        editor.al_frente();
        assert_eq!(editor.elegido(), Some(2));
        assert_eq!(editor.adorno_elegido().unwrap().tipo(), 0);
        assert!(editor.duplicar());
        editor.quitar();
        editor.quitar();
        assert_eq!(editor.actual().adornos().len(), 3);

        let mut llena = con_adornos(12);
        assert!(!llena.duplicar());
        assert_eq!(llena.elegido(), Some(11));
    }

    #[test]
    fn a_saved_one_is_no_longer_a_change() {
        let mut editor = con_adornos(2);
        let guardado = editor.actual().clone();
        editor.cambiar_parte(Parte::Color, 1);
        // Llega la respuesta de lo que se guardó antes del último cambio.
        editor.marcar_guardado(guardado.clone());
        assert!(editor.cambiado());
        editor.deshacer();
        assert!(!editor.cambiado());
        editor.cambiar_parte(Parte::Color, 1);
        editor.restablecer();
        assert_eq!(editor.actual(), &guardado);
    }

    #[test]
    fn reset_goes_back_to_the_saved_one_and_can_be_undone() {
        let mut editor = con_adornos(2);
        let antes = editor.actual().clone();
        editor.restablecer();
        assert!(!editor.cambiado() && editor.elegido().is_none());
        editor.deshacer();
        assert_eq!(editor.actual(), &antes);
    }
}
