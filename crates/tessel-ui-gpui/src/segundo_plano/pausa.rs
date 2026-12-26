//! Mientras la ventana está escondida, los hilos que preparan imágenes esperan aquí.

use std::sync::{Condvar, Mutex, PoisonError};

#[derive(Default)]
struct Pausa {
    activa: Mutex<bool>,
    cambio: Condvar,
}

static PAUSA: Pausa = Pausa::nueva();

impl Pausa {
    const fn nueva() -> Self {
        Self { activa: Mutex::new(false), cambio: Condvar::new() }
    }

    fn poner(&self, activa: bool) {
        *self.activa.lock().unwrap_or_else(PoisonError::into_inner) = activa;
        self.cambio.notify_all();
    }

    fn activa(&self) -> bool {
        *self.activa.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn esperar(&self) {
        let activa = self.activa.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.cambio.wait_while(activa, |activa| *activa));
    }
}

pub(super) fn poner(activa: bool) {
    PAUSA.poner(activa);
}

pub fn activa() -> bool {
    PAUSA.activa()
}

/// Espera, dormido, a que la ventana vuelva. Nunca se llama desde el hilo de la interfaz.
pub fn esperar() {
    PAUSA.esperar();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread, time::Duration};

    #[test]
    fn work_waits_until_the_window_comes_back() {
        // Una propia: la de la app detendría a las demás pruebas.
        let pausa = Arc::new(Pausa::nueva());
        pausa.esperar();
        pausa.poner(true);
        assert!(pausa.activa());
        let (tx, rx) = flume::unbounded();
        let suya = Arc::clone(&pausa);
        let hilo = thread::spawn(move || {
            suya.esperar();
            tx.send(()).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_millis(80)).is_err());
        pausa.poner(false);
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
        hilo.join().unwrap();
    }
}
