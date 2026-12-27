//! Qué hacer con la ventana cuando cambia el juego. No toca la ventana: solo decide.

use super::Estado;
use crate::state::OnLaunch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orden {
    Nada,
    /// Poner el ícono y, si se pudo, esconder la ventana.
    PonerIcono,
    Minimizar,
    Volver,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Ventana {
    #[default]
    Visible,
    /// Sigue a la vista mientras se pone el ícono.
    PoniendoIcono,
    ConIcono,
    Minimizada,
}

#[derive(Debug, Default)]
pub struct Control {
    /// El lanzamiento actual. Los avisos de otros no cuentan.
    turno: u64,
    ventana: Ventana,
    /// Ya se quitó de en medio una vez por este juego: si el usuario la abre, no se vuelve a esconder.
    hecho: bool,
}

impl Control {
    pub fn lanzar(&mut self) -> u64 {
        self.turno += 1;
        self.hecho = false;
        if self.ventana == Ventana::PoniendoIcono {
            self.ventana = Ventana::Visible;
        }
        self.turno
    }

    pub fn turno(&self) -> u64 {
        self.turno
    }

    /// Si sigue escondida junto al reloj por el juego de ese turno.
    pub fn con_icono(&self, turno: u64) -> bool {
        turno == self.turno && self.ventana == Ventana::ConIcono
    }

    pub fn aviso(&mut self, turno: u64, estado: Estado, ajuste: OnLaunch) -> Orden {
        if turno != self.turno {
            return Orden::Nada;
        }
        match (estado, self.ventana) {
            (Estado::Jugando, Ventana::Visible) if !self.hecho => {
                self.hecho = true;
                match ajuste {
                    OnLaunch::Hide => {
                        self.ventana = Ventana::PoniendoIcono;
                        Orden::PonerIcono
                    }
                    OnLaunch::Minimize => {
                        self.ventana = Ventana::Minimizada;
                        Orden::Minimizar
                    }
                    OnLaunch::Keep => Orden::Nada,
                }
            }
            (Estado::Terminado, Ventana::ConIcono | Ventana::Minimizada) => {
                self.ventana = Ventana::Visible;
                Orden::Volver
            }
            (Estado::Terminado, Ventana::PoniendoIcono) => {
                self.ventana = Ventana::Visible;
                Orden::Nada
            }
            _ => Orden::Nada,
        }
    }

    /// Si el ícono que se pidió en ese turno todavía hace falta.
    pub fn espera_icono(&self, turno: u64) -> bool {
        turno == self.turno && self.ventana == Ventana::PoniendoIcono
    }

    /// Terminó de ponerse el ícono. Sin él o sin poder esconderla, la ventana queda minimizada.
    pub fn icono_puesto(&mut self, escondida: bool) {
        self.ventana = if escondida { Ventana::ConIcono } else { Ventana::Minimizada };
    }

    /// El ícono desapareció. Verdadero si la ventana dependía de él y hay que minimizarla.
    pub fn icono_perdido(&mut self) -> bool {
        let dependia = self.ventana == Ventana::ConIcono;
        if dependia {
            self.ventana = Ventana::Minimizada;
        }
        dependia
    }

    /// Si la app la quitó de en medio, escondida o minimizada.
    pub fn oculta(&self) -> bool {
        matches!(self.ventana, Ventana::ConIcono | Ventana::Minimizada)
    }

    /// Alguien pidió verla. Si todavía se estaba poniendo el ícono, ya no se esconde. Verdadero si no
    /// se veía.
    pub fn pedir_vista(&mut self) -> bool {
        if self.ventana == Ventana::PoniendoIcono {
            self.ventana = Ventana::Visible;
        }
        self.a_la_vista()
    }

    /// La ventana volvió a verse. Verdadero si antes no se veía.
    pub fn a_la_vista(&mut self) -> bool {
        let oculta = self.oculta();
        if oculta {
            self.ventana = Ventana::Visible;
        }
        oculta
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Estado::{Desconocido, Jugando, NoEmpezo, Terminado};

    fn escondido() -> (Control, u64) {
        let mut control = Control::default();
        let turno = control.lanzar();
        assert_eq!(control.aviso(turno, Jugando, OnLaunch::Hide), Orden::PonerIcono);
        assert!(control.espera_icono(turno));
        control.icono_puesto(true);
        (control, turno)
    }

    #[test]
    fn the_window_hides_with_the_game_and_comes_back_after_it() {
        let (mut control, turno) = escondido();
        assert!(control.con_icono(turno) && !control.con_icono(turno + 1));
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Volver);
        assert!(!control.con_icono(turno));
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Nada);
        assert!(!control.a_la_vista());
    }

    #[test]
    fn each_choice_does_what_it_says() {
        for (ajuste, al_abrir, al_terminar) in [
            (OnLaunch::Hide, Orden::PonerIcono, Orden::Nada),
            (OnLaunch::Minimize, Orden::Minimizar, Orden::Volver),
            (OnLaunch::Keep, Orden::Nada, Orden::Nada),
        ] {
            let mut control = Control::default();
            let turno = control.lanzar();
            assert_eq!(control.aviso(turno, Jugando, ajuste), al_abrir);
            // Con «Esconder», el juego terminó antes de que el ícono estuviera puesto.
            assert_eq!(control.aviso(turno, Terminado, ajuste), al_terminar);
            assert!(!control.espera_icono(turno));
        }
    }

    #[test]
    fn a_failed_launch_or_a_game_that_never_starts_leaves_the_window() {
        let mut control = Control::default();
        // Falló al lanzar: no llega ningún aviso, y los del anterior ya no valen.
        let anterior = control.lanzar();
        let fallido = control.lanzar();
        assert_eq!(control.aviso(anterior, Jugando, OnLaunch::Hide), Orden::Nada);
        for estado in [NoEmpezo, Desconocido, Terminado] {
            assert_eq!(control.aviso(fallido, estado, OnLaunch::Hide), Orden::Nada);
        }
        assert!(!control.a_la_vista());
    }

    #[test]
    fn asking_for_the_window_cancels_a_hide_in_progress() {
        let mut control = Control::default();
        let turno = control.lanzar();
        control.aviso(turno, Jugando, OnLaunch::Hide);
        // Que la ventana avise de que se ve no es pedirla: el ícono sigue en camino.
        assert!(!control.a_la_vista() && control.espera_icono(turno));
        assert!(!control.pedir_vista() && !control.espera_icono(turno));
        // Y no se vuelve a esconder por el mismo juego.
        assert_eq!(control.aviso(turno, Jugando, OnLaunch::Hide), Orden::Nada);
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Nada);
        // Ya escondida o minimizada, vuelve como siempre.
        assert!(escondido().0.pedir_vista());
        let mut control = Control::default();
        let turno = control.lanzar();
        control.aviso(turno, Jugando, OnLaunch::Minimize);
        assert!(control.pedir_vista() && !control.oculta());
    }

    #[test]
    fn late_news_of_the_previous_game_do_not_move_the_window() {
        let (mut control, primero) = escondido();
        // El usuario abre la ventana desde el ícono y lanza otro.
        assert!(control.a_la_vista());
        let segundo = control.lanzar();
        assert_eq!(control.aviso(primero, Terminado, OnLaunch::Hide), Orden::Nada);
        assert_eq!(control.aviso(segundo, Jugando, OnLaunch::Hide), Orden::PonerIcono);
        control.icono_puesto(true);
        for tarde in [Terminado, Jugando, NoEmpezo] {
            assert_eq!(control.aviso(primero, tarde, OnLaunch::Hide), Orden::Nada);
        }
        assert_eq!(control.aviso(segundo, Terminado, OnLaunch::Hide), Orden::Volver);

        // El ícono del primero llega cuando ya se lanzó otro.
        let tercero = control.lanzar();
        assert_eq!(control.aviso(tercero, Jugando, OnLaunch::Hide), Orden::PonerIcono);
        let cuarto = control.lanzar();
        assert!(!control.espera_icono(tercero) && !control.espera_icono(cuarto));
        assert!(!control.oculta());
    }

    #[test]
    fn without_an_icon_the_window_is_minimized_and_still_comes_back() {
        let mut control = Control::default();
        let turno = control.lanzar();
        control.aviso(turno, Jugando, OnLaunch::Hide);
        control.icono_puesto(false);
        assert!(!control.icono_perdido());
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Volver);
        // Estaba puesto y el Explorador ya no lo acepta.
        let (mut control, turno) = escondido();
        assert!(control.icono_perdido() && !control.icono_perdido());
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Volver);
    }

    #[test]
    fn a_window_opened_by_the_user_stays_open() {
        let (mut control, turno) = escondido();
        assert_eq!(control.aviso(turno, Desconocido, OnLaunch::Hide), Orden::Nada);
        assert!(control.a_la_vista());
        // Se volvió a saber del juego, y luego terminó.
        assert_eq!(control.aviso(turno, Jugando, OnLaunch::Hide), Orden::Nada);
        assert_eq!(control.aviso(turno, Terminado, OnLaunch::Hide), Orden::Nada);
    }
}
