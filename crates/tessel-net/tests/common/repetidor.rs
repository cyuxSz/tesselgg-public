//! Un repetidor entre el invitado y la sala que imita una mala red. No pierde paquetes: en TCP una pérdida
//! no borra nada, retrasa lo que viene detrás. Por eso cada sentido tarda 40 ms más una variación y, en cerca
//! del 2 % de los trozos, otros 200 ms, como al volver a enviar uno. Todo llega entero y en orden hasta el corte.

use std::{
    future::pending,
    net::{Ipv4Addr, SocketAddrV4},
    time::Duration,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpListener, TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    runtime::{Builder, Runtime},
    sync::{mpsc, watch},
    time::{Instant, sleep_until},
};

pub struct Relay {
    /// El de la sala, con la dirección del repetidor.
    pub code: String,
    cut: watch::Sender<bool>,
    /// Al soltarlo se cierran las conexiones.
    _runtime: Runtime,
}

impl Relay {
    pub fn open(ip: Ipv4Addr, code: &str) -> Self {
        Self::start(ip, code, None)
    }

    /// Sin pausas, pero por aquí solo caben `limit` bytes por segundo en cada sentido.
    pub fn narrow(ip: Ipv4Addr, code: &str, limit: u32) -> Self {
        Self::start(ip, code, Some(limit))
    }

    fn start(ip: Ipv4Addr, code: &str, limit: Option<u32>) -> Self {
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let listener = runtime.block_on(TcpListener::bind((ip, 0))).unwrap();
        let (target, code) = redirect(ip, code, listener.local_addr().unwrap().port());
        let (cut, is_cut) = watch::channel(false);
        runtime.spawn(async move {
            let mut seed = 1;
            while let Ok((guest, _)) = listener.accept().await {
                let host = TcpStream::connect(target).await.unwrap();
                guest.set_nodelay(true).unwrap();
                host.set_nodelay(true).unwrap();
                let (from_guest, to_guest) = guest.into_split();
                let (from_host, to_host) = host.into_split();
                tokio::spawn(pipe(from_guest, to_host, seed, limit, is_cut.clone()));
                tokio::spawn(pipe(from_host, to_guest, seed + 1, limit, is_cut.clone()));
                seed += 2;
            }
        });
        Self { code, cut, _runtime: runtime }
    }

    /// Deja de pasar datos sin cerrar nada, como un cable desconectado: cada lado lo nota por el silencio.
    pub fn cut(&self) {
        self.cut.send(true).unwrap();
    }
}

async fn pipe(
    mut from: OwnedReadHalf,
    mut to: OwnedWriteHalf,
    mut seed: u32,
    limit: Option<u32>,
    mut is_cut: watch::Receiver<bool>,
) {
    // Lo que va en camino: la espera de un trozo no frena la lectura del siguiente.
    let (tx, mut rx) = mpsc::channel::<(Instant, Vec<u8>)>(256);
    let read = async move {
        let mut due = Instant::now();
        loop {
            let mut data = vec![0; 4096];
            let len = from.read(&mut data).await.unwrap_or(0);
            if len == 0 {
                return;
            }
            data.truncate(len);
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let again = if limit.is_none() && (seed >> 16) % 50 == 0 { 200 } else { 0 };
            let delay = Duration::from_millis(40 + u64::from((seed >> 8) % 21) + again);
            // Nada adelanta a lo que salió antes.
            due = due.max(Instant::now() + delay);
            if let Some(limit) = limit {
                due += Duration::from_secs_f64(len as f64 / f64::from(limit));
            }
            if tx.send((due, data)).await.is_err() {
                return;
            }
        }
    };
    let write = async move {
        while let Some((due, data)) = rx.recv().await {
            sleep_until(due).await;
            if to.write_all(&data).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    };
    let both = async { tokio::join!(read, write) };
    tokio::pin!(both);
    let cut = async { _ = is_cut.wait_for(|cut| *cut).await };
    tokio::select! {
        _ = &mut both => {}
        // `both` sigue vivo, y con él las conexiones.
        () = cut => pending::<()>().await,
    }
}

/// Las diez primeras letras del código son dos bits en cero, la IP y el puerto. Solo cambia el puerto: así no
/// hace falta abrir el codificador de la sala para una prueba.
fn redirect(ip: Ipv4Addr, code: &str, port: u16) -> (SocketAddrV4, String) {
    const LETTERS: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut letters: Vec<u8> = code.bytes().filter(|&letter| letter != b'-').collect();
    assert_eq!(letters.len(), 26);
    let mut address = letters[..10].iter().fold(0_u64, |bits, letter| {
        bits << 5 | LETTERS.iter().position(|known| known == letter).unwrap() as u64
    });
    assert_eq!(address >> 16, u64::from(u32::from(ip)));
    let target = SocketAddrV4::new(ip, address as u16);
    address = address & !0xffff | u64::from(port);
    for letter in letters[..10].iter_mut().rev() {
        *letter = LETTERS[(address & 31) as usize];
        address >>= 5;
    }
    (target, String::from_utf8(letters).unwrap())
}
