//! Varios teclados y ratones en la misma PC, cada uno como un mando.
//!
//! Windows junta todos los teclados en uno. Esta ventana los distingue, pero solo mientras tiene el foco: en
//! las demás no se mira ni una tecla. Como el foco está aquí, ningún juego recibe las teclas de los otros
//! jugadores; cada juego lee su mando.

use std::collections::BTreeMap;
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};
use std::io;

use crate::{viewer::keys_as_pad, xinput::XInputPad};

/// Los mandos que caben en Windows.
const MAX: usize = 4;
/// Cuánto hay que mover el ratón en una mirada para llevar la palanca al tope.
const FULL: f32 = 40.;
/// Al dejar de mover el ratón, la palanca vuelve poco a poco.
const FADE: f32 = 0.6;

/// Un teclado o un ratón, como lo nombra Windows.
pub type Device = isize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Key { device: Device, key: u8, down: bool },
    /// Izquierdo 0, derecho 1.
    Button { device: Device, button: u8, down: bool },
    Move { device: Device, x: i32, y: i32 },
}

struct Seat {
    keyboard: Device,
    mouse: Option<Device>,
    keys: [bool; 256],
    buttons: [bool; 2],
    moved: (f32, f32),
}

/// Quién juega con qué. El primero que pulsa Espacio es el primer jugador, y el siguiente ratón que hace clic
/// es el del último teclado que entró.
#[derive(Default)]
pub struct Table {
    seats: Vec<Seat>,
}

impl Table {
    pub fn take(&mut self, input: Input) {
        match input {
            Input::Key { device, key, down } => {
                let at = self.seats.iter().position(|seat| seat.keyboard == device);
                match at {
                    Some(at) => self.seats[at].keys[usize::from(key)] = down,
                    None if key == 0x20 && down && self.seats.len() < MAX => self.seats.push(Seat {
                        keyboard: device,
                        mouse: None,
                        keys: [false; 256],
                        buttons: [false; 2],
                        moved: (0., 0.),
                    }),
                    None => {}
                }
            }
            Input::Button { device, button, down } => {
                let known = self.seats.iter().any(|seat| seat.mouse == Some(device));
                if !known && down {
                    // Quien ya tiene ratón no pierde el suyo.
                    if let Some(seat) = self.seats.last_mut().filter(|seat| seat.mouse.is_none()) {
                        seat.mouse = Some(device);
                    }
                    return;
                }
                if let Some(seat) = self.mouse(device)
                    && let Some(state) = seat.buttons.get_mut(usize::from(button))
                {
                    *state = down;
                }
            }
            Input::Move { device, x, y } => {
                if let Some(seat) = self.mouse(device) {
                    seat.moved.0 += x as f32;
                    seat.moved.1 += y as f32;
                }
            }
        }
    }

    fn mouse(&mut self, device: Device) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|seat| seat.mouse == Some(device))
    }

    /// Todo suelto, con los mismos jugadores: la ventana perdió el foco y no se sabrá qué se soltó.
    pub fn let_go(&mut self) {
        for seat in &mut self.seats {
            (seat.keys, seat.buttons, seat.moved) = ([false; 256], [false; 2], (0., 0.));
        }
    }

    pub fn players(&self) -> usize {
        self.seats.len()
    }

    /// Los jugadores que ya tienen ratón.
    pub fn with_mouse(&self) -> Vec<bool> {
        self.seats.iter().map(|seat| seat.mouse.is_some()).collect()
    }

    /// El mando de cada uno en este momento. Se llama a un ritmo fijo.
    pub fn pads(&mut self) -> Vec<XInputPad> {
        self.seats.iter_mut().map(|seat| {
            let mut pad = keys_as_pad(|key| usize::from(key) < 256 && seat.keys[usize::from(key)]);
            if seat.mouse.is_some() {
                let stick = |moved: f32| ((moved / FULL).clamp(-1., 1.) * f32::from(i16::MAX)) as i16;
                pad.right = (stick(seat.moved.0), stick(-seat.moved.1));
                let trigger = |down: bool| if down { 255 } else { 0 };
                pad.triggers.0 = pad.triggers.0.max(trigger(seat.buttons[1]));
                pad.triggers.1 = pad.triggers.1.max(trigger(seat.buttons[0]));
                let fade = |moved: f32| if (moved * FADE).abs() < 1. { 0. } else { moved.clamp(-FULL, FULL) * FADE };
                seat.moved = (fade(seat.moved.0), fade(seat.moved.1));
            }
            pad
        }).collect()
    }
}

/// Lo que cambió en los mandos desde la última vez, por jugador.
pub fn changed(before: &BTreeMap<usize, XInputPad>, now: Vec<XInputPad>) -> Vec<(usize, XInputPad)> {
    now.into_iter()
        .enumerate()
        .filter(|(player, pad)| before.get(player) != Some(pad))
        .collect()
}

#[cfg(any(windows, test))]
#[derive(Default)]
struct Delivery {
    before: BTreeMap<usize, XInputPad>,
    retry: BTreeMap<usize, Instant>,
    errors: BTreeMap<usize, String>,
}

#[cfg(any(windows, test))]
impl Delivery {
    fn update<P>(
        &mut self,
        now: Instant,
        states: Vec<XInputPad>,
        pads: &mut BTreeMap<usize, P>,
        plug: impl Fn() -> io::Result<P>,
        set: impl Fn(&mut P, &XInputPad) -> io::Result<()>,
    ) -> Option<String> {
        use std::collections::btree_map::Entry;

        // Si volvió al último estado enviado, ya no queda nada pendiente de ese mando.
        self.errors.retain(|player, _| self.before.get(player) != states.get(*player));
        for (player, state) in changed(&self.before, states) {
            if self.retry.get(&player).is_some_and(|next| now < *next) {
                continue;
            }
            let pad = match pads.entry(player) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => match plug() {
                    Ok(pad) => entry.insert(pad),
                    Err(error) => {
                        self.retry.insert(player, now + Duration::from_secs(2));
                        self.errors.insert(player, error.to_string());
                        continue;
                    }
                },
            };
            self.retry.remove(&player);
            match set(pad, &state) {
                Ok(()) => {
                    self.before.insert(player, state);
                    self.errors.remove(&player);
                }
                Err(error) => {
                    self.errors.insert(player, error.to_string());
                }
            }
        }
        self.errors.values().next().cloned()
    }
}

#[cfg(windows)]
mod native {
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeMap,
        io,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread::JoinHandle,
    };

    use windows::{
        Win32::{
            Foundation::*,
            Graphics::Gdi::*,
            System::LibraryLoader::GetModuleHandleW,
            UI::{Input::*, WindowsAndMessaging::*},
        },
        core::{HSTRING, w},
    };

    use super::{Delivery, Input, Instant, Table};
    use crate::virtual_pad::VirtualPad;

    /// Lo que dice la ventana, en el idioma de la aplicación.
    #[derive(Clone, Debug)]
    pub struct Words {
        pub title: String,
        pub guide: String,
        /// «Jugador» y, si ya tiene, «con ratón».
        pub player: String,
        pub with_mouse: String,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Status {
        pub players: usize,
        /// Un mando no se pudo conectar.
        pub error: Option<String>,
    }

    #[derive(Default)]
    struct Shared {
        status: Mutex<Status>,
        closed: AtomicBool,
    }

    /// La ventana de los teclados. Al soltarla se cierra y se desconectan sus mandos.
    pub struct Keyboards {
        window: isize,
        shared: Arc<Shared>,
        thread: Option<JoinHandle<()>>,
    }

    impl Keyboards {
        /// Falla si falta el controlador de mandos virtuales.
        pub fn open(words: Words) -> io::Result<Self> {
            if !crate::virtual_pad::available() {
                return Err(io::ErrorKind::NotFound.into());
            }
            Self::begin(words)
        }

        fn begin(words: Words) -> io::Result<Self> {
            let shared = Arc::new(Shared::default());
            let (tx, opened) = mpsc::channel();
            let state = shared.clone();
            let thread = std::thread::Builder::new().name("tessel-teclados".into()).spawn(move || run(words, &state, &tx))?;
            let window = opened.recv().map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))??;
            Ok(Self { window, shared, thread: Some(thread) })
        }

        pub fn status(&self) -> Status {
            self.shared.status.lock().unwrap_or_else(PoisonError::into_inner).clone()
        }

        pub fn closed(&self) -> bool {
            self.shared.closed.load(Ordering::SeqCst)
        }
    }

    impl Drop for Keyboards {
        fn drop(&mut self) {
            if !self.closed() {
                // SAFETY: solo deja un mensaje; el hilo de la ventana la cierra.
                let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    struct Room {
        table: Table,
        delivery: Delivery,
        pads: BTreeMap<usize, VirtualPad>,
        words: Words,
        shared: Arc<Shared>,
    }

    thread_local! {
        static CLIPPED: Cell<bool> = const { Cell::new(false) };
        /// La ventana y su mesa viven en el mismo hilo.
        static ROOM: RefCell<Option<Room>> = const { RefCell::new(None) };
    }

    const TICK: usize = 1;

    fn run(words: Words, shared: &Arc<Shared>, opened: &mpsc::Sender<windows::core::Result<isize>>) {
        let title = HSTRING::from(&words.title);
        ROOM.set(Some(Room { table: Table::default(), delivery: Delivery::default(), pads: BTreeMap::new(), words, shared: shared.clone() }));
        // SAFETY: la ventana es de este hilo y sus datos también.
        unsafe {
            let made = (|| {
                let module = GetModuleHandleW(None)?;
                let class = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(procedure),
                    hInstance: module.into(),
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                    lpszClassName: w!("TesselGGTeclados"),
                    ..Default::default()
                };
                RegisterClassW(&class);
                let window = CreateWindowExW(
                    WS_EX_TOPMOST, w!("TesselGGTeclados"), &title, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                    20, 20, 460, 240, None, None, Some(module.into()), None,
                )?;
                // Sin `RIDEV_INPUTSINK`: solo llega lo que se pulsa con esta ventana delante.
                let device = |usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: RAWINPUTDEVICE_FLAGS(0), hwndTarget: window };
                RegisterRawInputDevices(&[device(6), device(2)], size_of::<RAWINPUTDEVICE>() as u32)?;
                SetTimer(Some(window), TICK, 8, None);
                let _ = ShowWindow(window, SW_SHOW);
                let _ = SetForegroundWindow(window);
                Ok(window.0 as isize)
            })();
            let failed = made.is_err();
            let _ = opened.send(made);
            if !failed {
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
            }
        }
        release_cursor();
        ROOM.set(None);
        shared.closed.store(true, Ordering::SeqCst);
    }

    /// Lo que trae un aviso de Windows: hasta dos botones y un movimiento.
    unsafe fn read(handle: HRAWINPUT) -> Vec<Input> {
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: `size` dice cuánto cabe; se mira solo la parte que dice el tipo.
        unsafe {
            let header = size_of::<RAWINPUTHEADER>() as u32;
            let got = GetRawInputData(handle, RID_INPUT, Some((&raw mut raw).cast()), &mut size, header);
            if got == u32::MAX || got < header {
                return Vec::new();
            }
            let device = raw.header.hDevice.0 as isize;
            if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                let key = raw.data.keyboard;
                // 255 no es una tecla: es parte de otra.
                let Ok(code) = u8::try_from(key.VKey) else { return Vec::new() };
                if code == 255 {
                    return Vec::new();
                }
                return vec![Input::Key { device, key: code, down: key.Flags & RI_KEY_BREAK as u16 == 0 }];
            }
            if raw.header.dwType != RIM_TYPEMOUSE.0 {
                return Vec::new();
            }
            let mouse = raw.data.mouse;
            let flags = u32::from(mouse.Anonymous.Anonymous.usButtonFlags);
            let mut all = Vec::new();
            for (flag, button, down) in [
                (RI_MOUSE_LEFT_BUTTON_DOWN, 0, true),
                (RI_MOUSE_LEFT_BUTTON_UP, 0, false),
                (RI_MOUSE_RIGHT_BUTTON_DOWN, 1, true),
                (RI_MOUSE_RIGHT_BUTTON_UP, 1, false),
            ] {
                if flags & flag != 0 {
                    all.push(Input::Button { device, button, down });
                }
            }
            // Un puntero absoluto, como el de una pantalla táctil, no dice cuánto se movió.
            if mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 == 0 && (mouse.lLastX, mouse.lLastY) != (0, 0) {
                all.push(Input::Move { device, x: mouse.lLastX, y: mouse.lLastY });
            }
            all
        }
    }

    impl Room {
        /// Pasa a los mandos lo que cambió. Cierto si hay que dibujar otra vez.
        fn tick(&mut self) -> bool {
            let error = self.delivery.update(Instant::now(), self.table.pads(), &mut self.pads, VirtualPad::plug, VirtualPad::set);
            let mut status = self.shared.status.lock().unwrap_or_else(PoisonError::into_inner);
            status.error = error;
            std::mem::replace(&mut status.players, self.table.players()) != self.table.players()
        }

        fn text(&self) -> String {
            let mut text = self.words.guide.clone();
            for (n, mouse) in self.table.with_mouse().into_iter().enumerate() {
                let mouse = if mouse { format!(" {}", self.words.with_mouse) } else { String::new() };
                text += &format!("\n{} {}{mouse}", self.words.player, n + 1);
            }
            text
        }
    }

    fn release_cursor() {
        if CLIPPED.replace(false) {
            // SAFETY: sin rectángulo, Windows vuelve a dejar libre el puntero.
            let _ = unsafe { ClipCursor(None) };
        }
    }

    fn clip_cursor(window: HWND) {
        let mut area = RECT::default();
        let mut origin = POINT::default();
        let mut current = RECT::default();
        // SAFETY: la ventana pertenece al hilo y las coordenadas se pasan a la pantalla.
        unsafe {
            if GetClientRect(window, &mut area).is_err() || !ClientToScreen(window, &mut origin).as_bool()
                || area.right <= 0 || area.bottom <= 0
            {
                return;
            }
            area.left = origin.x;
            area.top = origin.y;
            area.right += origin.x;
            area.bottom += origin.y;
            if CLIPPED.get() && (GetClipCursor(&mut current).is_err() || current == area) {
                return;
            }
            if ClipCursor(Some(&area)).is_ok() {
                CLIPPED.set(true);
            }
        }
    }

    unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // Se suelta antes de llamar a Windows, que puede volver a entrar aquí.
        let with = |act: &mut dyn FnMut(&mut Room)| ROOM.with(|room| {
            if let Ok(mut room) = room.try_borrow_mut()
                && let Some(room) = room.as_mut()
            {
                act(room);
            }
        });
        // SAFETY: todo lo que se usa es de esta ventana o de este mensaje.
        unsafe {
            match message {
                WM_INPUT => {
                    let inputs = read(HRAWINPUT(l.0 as _));
                    let mut mice = Vec::new();
                    with(&mut |room| {
                        let before = room.table.with_mouse();
                        for input in &inputs {
                            room.table.take(*input);
                        }
                        if room.table.with_mouse() != before {
                            mice.push(());
                        }
                    });
                    if !mice.is_empty() {
                        let _ = InvalidateRect(Some(window), None, true);
                    }
                    // Windows pide pasarlo también a su procedimiento.
                    DefWindowProcW(window, message, w, l)
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    clip_cursor(window);
                    LRESULT(0)
                }
                WM_TIMER => {
                    if CLIPPED.get() {
                        clip_cursor(window);
                    }
                    let mut draw = false;
                    with(&mut |room| draw = room.tick());
                    if draw {
                        let _ = InvalidateRect(Some(window), None, true);
                    }
                    LRESULT(0)
                }
                WM_ACTIVATE if w.0 & 0xFFFF == 0 => {
                    release_cursor();
                    with(&mut |room| room.table.let_go());
                    LRESULT(0)
                }
                WM_PAINT => {
                    let mut text = String::new();
                    with(&mut |room| text = room.text());
                    let mut paint = PAINTSTRUCT::default();
                    let device = BeginPaint(window, &mut paint);
                    let mut area = RECT::default();
                    let _ = GetClientRect(window, &mut area);
                    let mut area = RECT { left: 16, top: 14, right: area.right - 16, bottom: area.bottom - 10 };
                    SelectObject(device, GetStockObject(DEFAULT_GUI_FONT));
                    SetBkMode(device, TRANSPARENT);
                    SetTextColor(device, COLORREF(0x00FF_FFFF));
                    let mut text: Vec<u16> = text.encode_utf16().collect();
                    DrawTextW(device, &mut text, &mut area, DT_WORDBREAK | DT_NOPREFIX);
                    let _ = EndPaint(window, &paint);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    release_cursor();
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(window, message, w, l),
            }
        }
    }
}
#[cfg(windows)]
pub use native::{Keyboards, Status, Words};

#[cfg(not(windows))]
mod other {
    use super::io;

    #[derive(Clone, Debug)]
    pub struct Words {
        pub title: String,
        pub guide: String,
        pub player: String,
        pub with_mouse: String,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Status {
        pub players: usize,
        pub error: Option<String>,
    }

    pub struct Keyboards(std::convert::Infallible);
    impl Keyboards {
        pub fn open(_words: Words) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn status(&self) -> Status {
            match self.0 {}
        }
        pub fn closed(&self) -> bool {
            match self.0 {}
        }
    }
}
#[cfg(not(windows))]
pub use other::{Keyboards, Status, Words};

#[cfg(test)]
mod tests {
    use super::*;

    fn key(device: Device, key: u8, down: bool) -> Input {
        Input::Key { device, key, down }
    }

    #[test]
    fn a_failed_release_is_repeated_and_plugging_waits() {
        let mut delivery = Delivery::default();
        let mut pads = BTreeMap::new();
        let now = Instant::now();
        let down = XInputPad { buttons: 1, ..Default::default() };
        let up = XInputPad::default();
        let ok = |_: &mut (), _: &XInputPad| Ok(());
        let fail = || Err(io::Error::other("falló"));
        assert!(delivery.update(now, vec![down], &mut pads, fail, ok).is_some());
        assert!(delivery.update(now + Duration::from_secs(1), vec![down], &mut pads, || panic!(), ok).is_some());
        let later = now + Duration::from_secs(2);
        assert!(delivery.update(later, vec![down], &mut pads, || Ok(()), ok).is_none());
        assert!(delivery.update(later, vec![up], &mut pads, || panic!(), |_, _| fail()).is_some());
        assert_eq!(delivery.before[&0], down);
        assert!(delivery.update(later, vec![up], &mut pads, || panic!(), ok).is_none());
        assert_eq!(delivery.before[&0], up);
    }

    #[test]
    fn each_keyboard_is_its_own_pad() {
        let mut table = Table::default();
        table.take(key(7, 0x41, true));
        assert_eq!(table.players(), 0);
        for device in [7, 9, 7] {
            table.take(key(device, 0x20, true));
            table.take(key(device, 0x20, false));
        }
        assert_eq!(table.players(), 2);
        table.take(key(7, 0x44, true));
        table.take(key(9, 0x41, true));
        table.take(key(8, 0x41, true));
        let pads = table.pads();
        assert_eq!((pads[0].left.0, pads[1].left.0), (i16::MAX, -i16::MAX));
        let before: BTreeMap<_, _> = changed(&BTreeMap::new(), pads).into_iter().collect();
        assert_eq!(before.len(), 2);
        table.take(key(9, 0x41, false));
        assert_eq!(changed(&before, table.pads()), [(1, XInputPad::default())]);
        table.let_go();
        assert!(table.players() == 2 && table.pads().iter().all(|pad| *pad == XInputPad::default()));
        for device in 20..30 {
            table.take(key(device, 0x20, true));
        }
        assert_eq!(table.players(), MAX);
    }

    #[test]
    fn a_mouse_belongs_to_the_last_keyboard_that_joined() {
        let mut table = Table::default();
        let click = |device, down| Input::Button { device, button: 0, down };
        // Sin nadie, un clic no es de nadie.
        table.take(click(1, true));
        table.take(key(7, 0x20, true));
        table.take(click(1, true));
        table.take(click(2, true));
        table.take(key(9, 0x20, true));
        table.take(click(2, true));
        assert_eq!(table.with_mouse(), [true, true]);
        table.take(Input::Move { device: 1, x: 500, y: 20 });
        table.take(click(2, true));
        let pads = table.pads();
        assert_eq!((pads[0].right.0, pads[1].right), (i16::MAX, (0, 0)));
        assert!(pads[0].right.1 < 0);
        assert_eq!((pads[0].triggers.1, pads[1].triggers.1), (0, 255));
        // Quieto, la palanca vuelve sola.
        for _ in 0..20 {
            table.pads();
        }
        assert_eq!(table.pads()[0].right, (0, 0));
    }
}
