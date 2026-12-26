#![forbid(unsafe_code)]

mod cover;

use std::collections::HashMap;

use super::{
    artwork::{line_icon, vector},
    color_alpha,
    sofa::SofaTarget,
};
use gpui_kit::{prelude::FluentBuilder, *};
use std::{cell::Cell, fmt::Write as _, rc::Rc};

use crate::idioma::{Idioma, mandos as i18n};
use crate::state::{AppStores, CambioBoton, DeviceKind, GlyphScheme, Remaps};
use crate::views::theme::{ThemePalette, shape};
use tessel_input::{controller_profiles::NormalizedPadState, gamepad::{RumbleStatus, stick_position}};

const QUICK_ACTIONS: [&str; 7] = [
    "Confirmar",
    "Cancelar",
    "Acción 1",
    "Acción 2",
    "Menú",
    "Disparo",
    "Pausa",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputLayout {
    Controller,
    KeyboardMouse,
    Mobile,
    Generic,
}

/// Cómo se dibuja un dispositivo. Sin dispositivo se enseña un mando tipo Xbox.
fn look(kind: Option<DeviceKind>) -> (InputLayout, GlyphScheme, PadBody) {
    use InputLayout::Controller;
    match kind {
        None | Some(DeviceKind::Xbox) => (Controller, GlyphScheme::Xbox, PadBody::Standard),
        Some(DeviceKind::PlayStation) => (Controller, GlyphScheme::PlayStation, PadBody::Standard),
        Some(DeviceKind::Nintendo) => (Controller, GlyphScheme::Nintendo, PadBody::Standard),
        Some(DeviceKind::JoyConLeft) => (Controller, GlyphScheme::Nintendo, PadBody::Left),
        Some(DeviceKind::JoyConRight) => (Controller, GlyphScheme::Nintendo, PadBody::Right),
        Some(DeviceKind::JoyConPair) => (Controller, GlyphScheme::Nintendo, PadBody::Pair),
        Some(DeviceKind::Handheld) => (Controller, GlyphScheme::Xbox, PadBody::Handheld),
        Some(DeviceKind::KeyboardMouse) => {
            (InputLayout::KeyboardMouse, GlyphScheme::Xbox, PadBody::Standard)
        }
        Some(DeviceKind::Phone) => (InputLayout::Mobile, GlyphScheme::Xbox, PadBody::Standard),
        Some(DeviceKind::Generic) => {
            (InputLayout::Generic, GlyphScheme::Generic, PadBody::Standard)
        }
    }
}

/// Lo que se mueve en el dibujo de un control.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Live {
    Button(bool),
    /// De 0 a 1.
    Trigger(f32),
    /// De -1 a 1 con `y` hacia abajo, y si está hundida.
    Stick(f32, f32, bool),
}

impl Live {
    fn active(self) -> bool {
        match self {
            Self::Button(on) => on,
            Self::Trigger(depth) => depth > 0.1,
            Self::Stick(x, y, down) => down || x != 0. || y != 0.,
        }
    }
}

fn live_control(pad: &NormalizedPadState, id: &str) -> Option<Live> {
    let stick = |x, y, down| {
        let (x, y) = stick_position(x, y);
        Live::Stick(x, -y, down)
    };
    Some(match id {
        "A" => Live::Button(pad.south),
        "B" => Live::Button(pad.east),
        "X" => Live::Button(pad.west),
        "Y" => Live::Button(pad.north),
        "LB" => Live::Button(pad.lb),
        "RB" => Live::Button(pad.rb),
        "View" => Live::Button(pad.back),
        "Menu" => Live::Button(pad.start),
        "DPad Up" => Live::Button(pad.dpad_up),
        "DPad Down" => Live::Button(pad.dpad_down),
        "DPad Left" => Live::Button(pad.dpad_left),
        "DPad Right" => Live::Button(pad.dpad_right),
        "LT" => Live::Trigger(f32::from(pad.left_trigger) / 255.),
        "RT" => Live::Trigger(f32::from(pad.right_trigger) / 255.),
        "LS" => stick(pad.thumb_lx, pad.thumb_ly, pad.l3),
        "RS" => stick(pad.thumb_rx, pad.thumb_ry, pad.r3),
        _ => return None,
    })
}

/// Las letras por posición. En un mando de Nintendo, `swap_abxy` enseña las que trae impresas; sin
/// él, las que tendría uno de Xbox. Solo cambia lo que se muestra: el botón es el mismo.
pub fn face_button_labels(scheme: GlyphScheme, swap_abxy: bool) -> Vec<String> {
    let labels = match scheme {
        GlyphScheme::Xbox => ["A", "B", "X", "Y"],
        GlyphScheme::PlayStation => ["✕", "○", "□", "△"],
        GlyphScheme::Nintendo if swap_abxy => ["B", "A", "Y", "X"],
        GlyphScheme::Nintendo => ["A", "B", "X", "Y"],
        GlyphScheme::Generic => ["1", "2", "3", "4"],
    };

    labels.iter().map(|label| (*label).to_owned()).collect()
}

pub fn reset_remaps(remaps: &mut HashMap<String, String>) {
    remaps.clear();
}

fn default_remap(button: &str) -> &'static str {
    match button {
        "A" => "Confirmar",
        "B" => "Cancelar",
        "X" => "Acción 1",
        "Y" => "Acción 2",
        "DPad Up" => "Menú",
        "DPad Down" => "Pausa",
        "RT" | "L" => "Disparo",
        "LT" | "R" => "Apuntar",
        "View" | "Esc" => "Menú",
        "Menu" => "Pausa",
        "LS" => "Movimiento",
        "RS" | "Touch" => "Cámara",
        "DPad Left" | "KeyA" => "Izquierda",
        "DPad Right" | "D" => "Derecha",
        "W" => "Avanzar",
        "S" => "Retroceder",
        "Shift" => "Correr",
        "Space" => "Saltar",
        "E" => "Interactuar",
        "Wheel" => "Desplazar",
        "RB" => "Acción 2",
        _ => "Acción 1",
    }
}

fn button_title(button: &str, idioma: Idioma) -> String {
    match button {
        "A" => i18n::BTN_A.get(idioma).to_owned(),
        "B" => i18n::BTN_B.get(idioma).to_owned(),
        "X" => i18n::BTN_X.get(idioma).to_owned(),
        "Y" => i18n::BTN_Y.get(idioma).to_owned(),
        "LS" => i18n::BTN_LS.get(idioma).to_owned(),
        "RS" => i18n::BTN_RS.get(idioma).to_owned(),
        "DPad Up" => i18n::BTN_DPAD_UP.get(idioma).to_owned(),
        "DPad Down" => i18n::BTN_DPAD_DOWN.get(idioma).to_owned(),
        "DPad Left" => i18n::BTN_DPAD_LEFT.get(idioma).to_owned(),
        "DPad Right" => i18n::BTN_DPAD_RIGHT.get(idioma).to_owned(),
        "LT" => i18n::BTN_LT.get(idioma).to_owned(),
        "LB" => i18n::BTN_LB.get(idioma).to_owned(),
        "RB" => i18n::BTN_RB.get(idioma).to_owned(),
        "RT" => i18n::BTN_RT.get(idioma).to_owned(),
        "View" => i18n::BTN_VIEW.get(idioma).to_owned(),
        "Menu" => i18n::BTN_MENU.get(idioma).to_owned(),
        "KeyA" => i18n::BTN_KEY_A.get(idioma).to_owned(),
        "Shift" => i18n::BTN_SHIFT.get(idioma).to_owned(),
        "Esc" => i18n::BTN_ESC.get(idioma).to_owned(),
        "Touch" => i18n::BTN_TOUCH.get(idioma).to_owned(),
        "Wheel" => i18n::BTN_WHEEL.get(idioma).to_owned(),
        "L" => i18n::BTN_L_CLICK.get(idioma).to_owned(),
        "R" => i18n::BTN_R_CLICK.get(idioma).to_owned(),
        _ => i18n::boton_generico(idioma, button),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PadBody {
    Standard,
    Pair,
    /// Un Joy-Con suelto, de lado.
    Left,
    Right,
    Handheld,
}

impl PadBody {
    fn single(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Copy)]
struct Geometry {
    shell: &'static str,
    left: (i32, i32),
    cross: (i32, i32),
    right: (i32, i32),
    face: (i32, i32),
    menu: (i32, i32),
    shoulder: (i32, i32),
    size: f32,
}

// Local 500 × 340 drawing space. All input targets and leaders use these
// same anchors, including when the board rail changes the available width.
fn geometry(body: PadBody, scheme: &GlyphScheme) -> Geometry {
    match (body, scheme) {
        (PadBody::Pair, _) => Geometry {
            shell: r##"<g id="half"><path fill="#111a24" stroke-width="2.1" d="M205 23H151C106 23 81 53 81 98V246C81 292 110 316 151 316H205Q213 316 213 308V31Q213 23 205 23Z"/>
            <path d="M198 24V315M205 41V295M81 98Q85 39 151 39H197M213 96h4v36h-4m0 48h4v36h-4"/>
            <path stroke-width="2" d="M91 60Q105 15 153 15H190V23"/>
            <rect x="148" y="254" width="19" height="19" rx="4"/><circle cx="157.5" cy="263.5" r="6"/></g>
            <use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#half" transform="translate(500 0) scale(-1 1)"/>"##,
            left: (144, 106),
            cross: (145, 199),
            right: (355, 199),
            face: (356, 106),
            menu: (182, 55),
            shoulder: (139, 25),
            size: 0.87,
        },
        (PadBody::Left | PadBody::Right, _) => Geometry {
            shell: r##"<rect fill="#111a24" stroke-width="2.1" x="60" y="95" width="380" height="150" rx="62"/>
            <path d="M118 103H382M118 111H382M84 214Q104 236 140 237H360Q396 236 416 214"/>"##,
            left: (190, 175),
            cross: (0, 0),
            right: (0, 0),
            face: (320, 172),
            menu: (100, 134),
            shoulder: (170, 84),
            size: 0.87,
        },
        (PadBody::Handheld, _) => Geometry {
            shell: r##"<path fill="#111a24" stroke-width="2.1" d="M61 63H439Q492 63 492 116V224Q492 277 439 277H61Q8 277 8 224V116Q8 63 61 63Z"/>
            <path d="M97 63V277M403 63V277M25 79Q39 55 64 55H91V63M475 79Q461 55 436 55H409V63M188 63v-5h23v5"/>
            <rect x="106" y="73" width="288" height="194" rx="6" fill="#090e15"/>
            <rect x="117" y="84" width="266" height="172" rx="2" stroke="#354557"/>
            <path d="M33 237h34m-34 5h34m-34 5h34m366 -10h34m-34 5h34m-34 5h34"/>"##,
            left: (52, 121),
            cross: (52, 199),
            right: (448, 199),
            face: (448, 121),
            menu: (77, 80),
            shoulder: (61, 64),
            size: 0.73,
        },
        (_, GlyphScheme::PlayStation) => Geometry {
            shell: r##"<path fill="#111a24" stroke-width="2.1" d="M98 40Q250 12 402 40C444 47 457 92 468 136C486 204 502 300 469 318C429 340 401 258 365 231Q350 220 326 220H174Q150 220 135 231C99 258 71 340 31 318C-2 300 14 204 32 136C43 92 56 47 98 40Z"/>
            <path d="M59 63Q68 23 133 21L148 33M441 63Q432 23 367 21L352 33M39 113Q22 183 93 196L124 204M461 113Q478 183 407 196L376 204"/>
            <path d="M167 44Q250 35 333 44L322 111Q321 121 309 121H191Q179 121 178 111Z" fill="#19232e" stroke-width="1.6"/>
            <path d="M177 49Q250 42 323 49M234 135h32m-28 5h24m-20 5h16M241 198h18" stroke-width="2"/>
            <circle cx="250" cy="171" r="10"/>"##,
            left: (165, 182),
            cross: (99, 115),
            right: (335, 182),
            face: (401, 115),
            menu: (149, 70),
            shoulder: (106, 32),
            size: 1.,
        },
        (_, GlyphScheme::Nintendo) => Geometry {
            shell: r##"<path fill="#111a24" stroke-width="2.1" d="M48 85C56 49 117 31 169 31H331C383 31 444 49 452 85C472 160 490 251 485 283C478 332 423 341 399 303L365 242Q356 229 343 229H157Q144 229 135 242L101 303C77 341 22 332 15 283C10 251 28 160 48 85Z"/>
            <path d="M60 65Q66 28 150 23L169 31M440 65Q434 28 350 23L331 31M48 85C77 18 423 18 452 85M37 130Q54 163 143 232M463 130Q446 163 357 232"/>
            <rect x="213" y="115" width="15" height="15" rx="3"/><circle cx="220.5" cy="122.5" r="5"/><circle cx="280" cy="122" r="10"/><circle cx="280" cy="122" r="7"/>"##,
            left: (113, 114),
            cross: (174, 181),
            right: (318, 181),
            face: (387, 114),
            menu: (191, 85),
            shoulder: (108, 36),
            size: 1.,
        },
        (_, GlyphScheme::Generic) => Geometry {
            shell: r##"<path fill="#111a24" stroke-width="2.1" d="M106 51H394C457 51 491 97 475 163L445 273C436 305 397 307 379 280L350 240Q336 225 315 225H185Q164 225 150 240L121 280C103 307 64 305 55 273L25 163C9 97 43 51 106 51Z"/>
            <path d="M56 67Q70 40 99 40H158L166 51M444 67Q430 40 401 40H342L334 51M41 173Q72 205 126 193M459 173Q428 205 374 193M222 146h56m-50 6h44"/>
            <rect x="223" y="74" width="54" height="7" rx="3.5"/>"##,
            left: (178, 183),
            cross: (104, 125),
            right: (322, 183),
            face: (396, 125),
            menu: (210, 111),
            shoulder: (110, 49),
            size: 1.,
        },
        (_, GlyphScheme::Xbox) => Geometry {
            shell: r##"<path fill="#111a24" stroke-width="2.1" d="M78 53C101 40 128 30 151 36Q164 41 181 41H319Q336 41 349 36C372 30 399 40 422 53C450 70 474 172 485 231C495 287 483 318 442 322C412 326 401 304 381 275C355 238 342 232 310 232H190C158 232 145 238 119 275C99 304 88 326 58 322C17 318 5 287 15 231C26 172 50 70 78 53Z"/>
            <path d="M78 53Q83 33 122 23Q149 15 165 26L181 32H319L335 26Q351 15 378 23Q417 33 422 53" stroke-width="1.9"/>
            <path d="M82 51C177 3 151 88 220 88H280C349 88 323 3 418 51M22 207Q32 283 62 316M478 207Q468 283 438 316"/>
            <circle cx="250" cy="63" r="14"/><circle cx="250" cy="63" r="10" stroke-width="1.6"/>
            <rect x="237" y="140" width="26" height="13" rx="6.5"/><path d="M246 146h8m-4-4v8"/>"##,
            left: (122, 111),
            cross: (181, 186),
            right: (314, 182),
            face: (378, 111),
            menu: (214, 112),
            shoulder: (124, 32),
            size: 1.,
        },
    }
}

const DIRECTIONS: [&str; 4] = ["DPad Up", "DPad Left", "DPad Right", "DPad Down"];
const FACES: [&str; 4] = ["A", "B", "X", "Y"];
const ARROWS: [&str; 4] = ["↑", "←", "→", "↓"];

struct Diagram {
    svg: String,
    hits: Vec<(&'static str, f32, f32, f32, f32)>,
}

impl Diagram {
    fn new(shell: &str) -> Self {
        let svg = format!(
            r##"<g transform="translate(250 0)" fill="none" stroke="#738398" stroke-width="1.1" stroke-linecap="round" stroke-linejoin="round">{shell}"##
        );
        Self {
            svg,
            hits: Vec::new(),
        }
    }

    fn stick(&mut self, id: &'static str, (x, y): (i32, i32), k: f32) {
        let _ = write!(
            self.svg,
            r##"<g transform="translate({x} {y}) scale({k})">
        <circle r="36" fill="#0d141d" stroke="#485568"/><circle r="29"/><circle r="21" stroke-width="1.8" fill="#16202c"/><circle r="16" stroke="#465569"/></g>"##
        );
        self.hits.push((id, x as f32, y as f32, 60. * k, 60. * k));
    }

    fn dpad(&mut self, (x, y): (i32, i32), k: f32) {
        let _ = write!(
            self.svg,
            r##"<g transform="translate({x} {y}) scale({k})">
        <circle r="38" stroke="#3d4c5d" fill="#0d141d"/>
        <path d="M-8 -31H8Q11 -31 11 -28V-11H28Q31 -11 31 -8V8Q31 11 28 11H11V28Q11 31 8 31H-8Q-11 31 -11 28V11H-28Q-31 11 -31 8V-8Q-31 -11 -28 -11H-11V-28Q-11 -31 -8 -31Z" fill="#182330" stroke-width="1.4"/>
        <path d="M0 -25l4 6h-8ZM-25 0l6 -4v8ZM25 0l-6 -4v8ZM0 25l-4 -6h8Z" fill="#aab7c8" stroke="none"/></g>"##
        );
        for (id, (dx, dy)) in
            DIRECTIONS
                .into_iter()
                .zip([(0., -21.), (-21., 0.), (21., 0.), (0., 21.)])
        {
            self.hits
                .push((id, x as f32 + dx * k, y as f32 + dy * k, 21. * k, 21. * k));
        }
    }

    fn buttons(&mut self, (x, y): (i32, i32), k: f32, labels: &[String]) {
        for (i, (dx, dy)) in [(0., 33.), (33., 0.), (-33., 0.), (0., -33.)]
            .into_iter()
            .enumerate()
        {
            let (x, y) = (x as f32 + dx * k, y as f32 + dy * k);
            let label = &labels[i];
            let _ = write!(
                self.svg,
                r##"<g transform="translate({x} {y}) scale({k})"><circle r="15" fill="#0c131d" stroke-width="1.4"/><g stroke="#bfccdd" stroke-width="1.9">"##
            );
            match label.as_str() {
                "✕" => self.svg.push_str(r#"<path d="M-6 -6L6 6M6 -6L-6 6"/>"#),
                "○" => self.svg.push_str(r#"<circle r="7"/>"#),
                "□" => self
                    .svg
                    .push_str(r#"<rect x="-6" y="-6" width="12" height="12"/>"#),
                "△" => self.svg.push_str(r#"<path d="M0 -8L8 6H-8Z"/>"#),
                _ => {
                    let _ = write!(
                        self.svg,
                        r##"<text y="6" text-anchor="middle" fill="#c1cddb" font-weight="bold" font-size="17" stroke="none">{label}</text>"##
                    );
                }
            }
            self.svg.push_str("</g></g>");
            self.hits.push((FACES[i], x, y, 30. * k, 30. * k));
        }
    }
}

/// Un Joy-Con suelto solo tiene una palanca, cuatro botones, SL, SR y el de menú.
fn single_joy_con(art: &mut Diagram, geo: &Geometry, left: bool, labels: &[String]) {
    art.stick("LS", geo.left, geo.size);
    art.buttons(geo.face, geo.size, labels);
    let (x, y) = geo.menu;
    let (x, mark) = if left { (x, "M-5 0H5") } else { (500 - x, "M-5 0H5M0 -5V5") };
    let _ = write!(
        art.svg,
        r##"<g transform="translate({x} {y})"><circle r="10" fill="#0b1119"/><path d="{mark}" stroke="#bdc8d5" stroke-width="1.5"/></g>"##
    );
    art.hits.push(("Menu", x as f32, y as f32, 22., 22.));
    let (sx, sy) = geo.shoulder;
    for (id, sx) in [("LB", sx), ("RB", 500 - sx)] {
        let _ = write!(
            art.svg,
            r##"<rect x="{}" y="{}" width="58" height="13" rx="5" fill="#182330"/>"##,
            sx - 29,
            sy + 4
        );
        art.hits.push((id, sx as f32, (sy + 10) as f32, 58., 20.));
    }
}

/// «Volver al tablero».
pub struct BackToBoard;

impl EventEmitter<BackToBoard> for ControllerLabView {}

/// La sección Mandos: la portada, o el Controller Lab de un asiento.
pub struct ControllerLabView {
    stores: AppStores,
    /// Asiento abierto. `None`: la portada.
    seat: Option<usize>,
    palette: ThemePalette,
    glyph_scheme: GlyphScheme,
    /// Copiado de la sesión en cada dibujado, como el mapeo.
    swap_abxy: bool,
    selected_button: Option<String>,
    /// Mapeo del asiento abierto, copiado en cada dibujado.
    remaps: Remaps,
    live: Option<NormalizedPadState>,
    layout: InputLayout,
    kind: DeviceKind,
    body: PadBody,
    scale: f32,
    available_width: Rc<Cell<Option<f32>>>,
}

impl ControllerLabView {
    pub fn new(stores: AppStores, palette: ThemePalette, cx: &mut Context<Self>) -> Self {
        cx.observe(&stores.controller, |this, _, cx| {
            // La portada no enseña nada que cambie a cada lectura.
            if this.seat.is_some() {
                cx.notify();
            }
        })
        .detach();
        cx.observe(&stores.session, |_, _, cx| cx.notify()).detach();
        cx.observe(&stores.theme_atmosphere, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&stores.perfiles, |_, _, cx| cx.notify()).detach();
        Self {
            stores,
            seat: None,
            palette,
            glyph_scheme: GlyphScheme::Xbox,
            swap_abxy: true,
            selected_button: None,
            remaps: Remaps::new(),
            live: None,
            layout: InputLayout::Controller,
            kind: DeviceKind::Xbox,
            body: PadBody::Standard,
            scale: 1.,
            available_width: Rc::new(Cell::new(None)),
        }
    }

    pub fn set_palette(&mut self, palette: ThemePalette, cx: &mut Context<Self>) {
        self.palette = palette;
        cx.notify();
    }

    fn open_seat(&mut self, seat: usize, cx: &mut Context<Self>) {
        self.seat = Some(seat);
        self.selected_button = None;
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        self.seat.is_some()
    }

    /// Vuelve a la portada. Falso si ya estaba en ella.
    pub fn close_seat(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        self.seat.take().is_some()
    }

    /// El dibujo, el mapeo y lo que está pulsado salen del dispositivo de ese asiento.
    fn follow_seat(&mut self, seat: usize, cx: &App) {
        let device = self.stores.session.read(cx).device(seat);
        let (layout, scheme, body) = look(device.map(|device| device.kind));
        if self.layout != layout {
            // El control elegido puede no existir en el otro dibujo.
            self.selected_button = None;
        }
        if self.body.single() != body.single() {
            self.selected_button = None;
        }
        (self.layout, self.glyph_scheme, self.body) = (layout, scheme, body);
        self.kind = device.map_or(DeviceKind::Xbox, |device| device.kind);
        self.swap_abxy = self.stores.session.read(cx).swap_abxy;
        self.remaps = self
            .stores
            .mapeo(seat, cx)
            .remaps(layout == InputLayout::KeyboardMouse)
            .clone();
        self.live = device
            .filter(|device| device.connected)
            .and_then(|device| self.stores.controller.read(cx).live[device.pad?]);
    }

    fn change_remaps(&self, change: CambioBoton, cx: &mut Context<Self>) {
        let Some(seat) = self.seat else {
            return;
        };
        let keyboard = self.layout == InputLayout::KeyboardMouse;
        self.stores.cambiar_mapeo(seat, keyboard, change, cx);
    }

    fn test_rumble(&self, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let device = self.seat.and_then(|seat| self.stores.session.read(cx).device(seat));
        self.stores.controller.update(cx, |controller, cx| {
            if controller.rumble_blocked(device, idioma).is_none()
                && let Some(pad) = device.and_then(|device| device.pad)
            {
                let sent = controller.reader.as_ref().is_some_and(|reader| reader.rumble(pad));
                controller.rumble[pad] = (!sent).then_some(RumbleStatus::Failed);
            }
            cx.notify();
        });
    }

    fn select_button(&mut self, button: &str, cx: &mut Context<Self>) {
        self.selected_button = Some(button.to_owned());
        cx.notify();
    }

    fn remap_selected(&mut self, action: &str, cx: &mut Context<Self>) {
        let (boton, accion) = (self.selected().to_owned(), action.to_owned());
        self.change_remaps(CambioBoton::Asignar { boton, accion }, cx);
    }

    fn reset_selected(&mut self, cx: &mut Context<Self>) {
        self.change_remaps(CambioBoton::Quitar(self.selected().to_owned()), cx);
    }

    fn selected(&self) -> &str {
        self.selected_button.as_deref().unwrap_or(
            if self.layout == InputLayout::KeyboardMouse {
                "W"
            } else {
                "A"
            },
        )
    }

    fn action(&self, key: &str) -> &str {
        self.remaps
            .get(key)
            .map(String::as_str)
            .unwrap_or_else(|| default_remap(key))
    }

    fn control_button(
        &self,
        button: &str,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let selected = self.selected() == button;
        let name = button.to_owned();
        let accent = p.accent_text;
        div()
            .id(SharedString::from(format!("controller-layer-{button}")))
            .sofa()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(width))
            .h(px(height))
            .rounded(px(4.))
            .cursor_pointer()
            .when(selected, |e| {
                e.bg(color_alpha(p.accent, 100))
                    .border_1()
                    .border_color(rgb(accent))
            })
            .hover(move |s| s.bg(color_alpha(accent, 75)))
            .on_click(cx.listener(move |this, _, _, cx| this.select_button(&name, cx)))
    }

    fn circle_control(
        &self,
        button: &str,
        left: f32,
        top: f32,
        size: f32,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.control_button(button, left, top, size, size, p, cx)
            .rounded_full()
    }

    fn pill(id: String, label: &str, active: bool, p: &ThemePalette) -> Stateful<Div> {
        let border = p.ink_muted;
        div()
            .id(SharedString::from(id))
            .sofa()
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(34.))
            .px(px(12.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(if active { p.accent } else { p.surface }))
            .border_2()
            .border_color(rgb(if active { p.accent } else { p.border }))
            .cursor_pointer()
            .hover(move |s| s.border_color(rgb(border)))
            .text_size(px(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if active { p.on_accent() } else { p.ink_muted }))
            .child(label.to_owned())
    }

    fn render_header(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let seat = self.seat.unwrap_or(0);
        let device = self.stores.session.read(cx).device(seat);
        let (status, alert) = self.seat_status(seat, cx);
        let row = || div().flex().items_center().flex_wrap().gap(px(7.));
        let mut options = None;
        if self.glyph_scheme == GlyphScheme::Nintendo && !self.body.single() {
            options = Some(
                Self::pill(
                    "controller-lab-swap".into(),
                    i18n::LAB_INTERCAMBIAR_ABXY.get(idioma),
                    self.swap_abxy,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stores.session.update(cx, |session, cx| {
                        session.swap_abxy = !session.swap_abxy;
                        cx.notify();
                    });
                })),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(12.))
            .px(px(18.))
            .py(px(13.))
            .border_b_2()
            .border_color(rgb(p.border))
            .child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .gap(px(14.))
                            .child(
                                Self::pill(
                                    "controller-lab-back".into(),
                                    i18n::LAB_VOLVER_TABLERO.get(idioma),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(BackToBoard))),
                            )
                            .child(
                                Self::pill(
                                    "controller-lab-cover".into(),
                                    i18n::LAB_TODOS_MANDOS.get(idioma),
                                    false,
                                    p,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_seat(cx);
                                })),
                            )
                            .child(
                                div()
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(i18n::lab_titulo(idioma, seat + 1)),
                            ),
                    )
                    .child(
                        row()
                            .gap(px(10.))
                            .when_some(device, |el, device| {
                                el.child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(device.kind.label(idioma)),
                                )
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(match device {
                                        None => p.ink_muted,
                                        Some(_) if alert => p.warn,
                                        Some(_) => p.ok,
                                    }))
                                    .child(status),
                            )
                            .child(self.device_buttons(seat, p, cx)),
                    ),
            )
            .children(options.map(|options| row().justify_center().child(options)))
    }

    fn key_cap(
        &self,
        label: &str,
        action: &str,
        selected: bool,
        right: bool,
        p: &ThemePalette,
    ) -> Div {
        let chip = div()
            .min_w(px(22.))
            .px(px(4.))
            .h(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .rounded(px(p.radio(5.)))
            .bg(rgb(if selected { p.accent } else { p.surface_2 }))
            .font_weight(FontWeight::BOLD)
            .text_size(px(11.))
            .text_color(rgb(if selected { p.on_accent() } else { p.ink }))
            .child(label.to_owned());
        let text = div()
            .min_w(px(0.))
            .truncate()
            .text_size(px(12.5))
            .text_color(rgb(p.ink))
            .child(action.to_owned());
        let row = div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(8.))
            .px(px(6.))
            .when(selected, |e| e.bg(color_alpha(p.accent, 60)))
            .rounded(px(p.radio(5.)));
        if right {
            row.child(chip).child(text)
        } else {
            row.justify_end().child(text).child(chip)
        }
    }

    fn key_cap_interactive(
        &self,
        button: &str,
        label: &str,
        action: &str,
        right: bool,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = button.to_owned();
        let hover = p.surface_2;
        div()
            .id(SharedString::from(format!("layout-key-{button}")))
            .sofa()
            .h(px(27.))
            .rounded(px(p.radio(5.)))
            .cursor_pointer()
            .hover(move |s| s.bg(rgb(hover)))
            .child(self.key_cap(label, action, self.selected() == button || self.pressed(button), right, p))
            .on_click(cx.listener(move |this, _, _, cx| this.select_button(&name, cx)))
    }

    fn side_label(
        &self,
        button: &str,
        label: &str,
        x: f32,
        y: f32,
        right: bool,
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let k = self.scale;
        let action = self
            .remaps
            .get(button)
            .map(|act| i18n::etiqueta_accion(idioma, act).to_owned())
            .unwrap_or_else(|| {
                if self.layout != InputLayout::Controller {
                    return i18n::etiqueta_accion(idioma, default_remap(button)).to_owned();
                }
                if FACES.contains(&button) {
                    return i18n::boton_generico(idioma, label);
                }
                button_title(button, idioma)
                    .split(" · ")
                    .next()
                    .unwrap_or(button)
                    .to_owned()
            });
        let compact = k < 0.70;
        let action = if compact {
            i18n::etiqueta_accion(idioma, self.action(button))
        } else {
            &action
        };
        self.key_cap_interactive(button, label, action, right, p, cx)
            .absolute()
            .left(px(x * k))
            .top(px(y * k - if compact { 12. } else { 17. }))
            .w(px(202. * k))
            .h(px(if compact { 24. } else { 34. }))
    }

    fn live_control(&self, button: &str) -> Option<Live> {
        live_control(self.live.as_ref()?, button)
    }

    fn pressed(&self, button: &str) -> bool {
        self.live_control(button).is_some_and(Live::active)
    }

    /// Lo que el mando mueve encima del dibujo fijo.
    fn live_mark(&self, id: &str, width: f32, round: bool, p: &ThemePalette) -> Option<Div> {
        let accent = color_alpha(p.accent, 170);
        match self.live_control(id)? {
            Live::Button(false) => None,
            Live::Button(true) => Some(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(4.))
                    .when(round, |el| el.rounded_full())
                    .bg(accent),
            ),
            Live::Trigger(depth) => (depth > 0.).then(|| {
                div()
                    .absolute()
                    .left_0()
                    .bottom_0()
                    .w_full()
                    .h(relative(depth))
                    .rounded(px(4.))
                    .bg(accent)
            }),
            Live::Stick(x, y, down) => {
                // Un disco tapa la palanca dibujada y otro es la que se mueve.
                let disc = |size: f32, dx: f32, dy: f32| {
                    div()
                        .absolute()
                        .left(px((width - size) / 2. + dx))
                        .top(px((width - size) / 2. + dy))
                        .size(px(size))
                        .rounded_full()
                };
                let (cap, reach) = (width * 0.7, width * 0.2);
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(disc(width * 0.9, 0., 0.).bg(rgb(0x0d141d)))
                        .child(
                            disc(cap, x * reach, y * reach)
                                .border_2()
                                .border_color(rgb(if x != 0. || y != 0. || down {
                                    p.accent_text
                                } else {
                                    0x738398
                                }))
                                .bg(rgb(if down { p.accent } else { 0x16202c })),
                        ),
                )
            }
        }
    }

    fn labels(&self) -> Vec<String> {
        if self.body.single() {
            return self.kind.face_labels().map(str::to_owned).to_vec();
        }
        let scheme = match self.layout {
            InputLayout::Controller => self.glyph_scheme.clone(),
            InputLayout::Generic => GlyphScheme::Generic,
            _ => GlyphScheme::Xbox,
        };
        face_button_labels(scheme, self.swap_abxy)
    }

    fn diagram(
        &self,
        mut art: Diagram,
        sides: [[(&'static str, &str); 3]; 2],
        p: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let k = self.scale;
        let w = (1000. * k).round() as u32;
        let h = (340. * k).ceil() as u32;
        let mut stage = div()
            .id("diagram-labels")
            .relative()
            .flex_shrink_0()
            .w(px(w as f32))
            .h(px(h as f32));
        for (i, side) in sides.into_iter().enumerate() {
            for (j, (key, label)) in side.into_iter().enumerate() {
                let Some(&(_, x, y, ww, hh)) = art.hits.iter().find(|hit| hit.0 == key) else {
                    continue;
                };
                let right = i == 1;
                let (start, sign) = if right { (534., -1.) } else { (-34., 1.) };
                let pad = self.layout == InputLayout::Controller;
                let row = if pad {
                    52. + j as f32 * 53.
                } else {
                    88. + j as f32 * 66.
                };
                let end = if pad && j < 2 { x } else { x - sign * ww * 0.5 };
                let edge = if right { 516. } else { -16. };
                let tip = if !pad && j == 2 { y + hh * 0.35 } else { y };
                // Route View/Menu above the stick and face buttons.
                let via = if pad && j == 2 && !self.body.single() {
                    let (bend, level) = match self.body {
                        PadBody::Pair => (120., 55.),
                        PadBody::Handheld => (49., 80.),
                        PadBody::Standard
                            if self.glyph_scheme == GlyphScheme::Generic =>
                        {
                            (98., 68.)
                        }
                        _ => (103., 57.),
                    };
                    let bend = if right { 500. - bend } else { bend };
                    let turn = end - 20. * sign;
                    let approach = match self.body {
                        PadBody::Pair => {
                            if right {
                                "L413 63"
                            } else {
                                "L87 63"
                            }
                        }
                        PadBody::Handheld => {
                            if right {
                                "L472 85"
                            } else {
                                "L28 85"
                            }
                        }
                        PadBody::Standard
                            if self.glyph_scheme == GlyphScheme::PlayStation =>
                        {
                            if right { "L443 72" } else { "L57 72" }
                        }
                        _ => "",
                    };
                    format!("{approach}L{bend} {level}H{turn}")
                } else if key == "Touch" {
                    "H138".to_owned()
                } else {
                    String::new()
                };
                let color = if key == self.selected() {
                    p.accent_text
                } else {
                    0x64748a
                };
                let _ = write!(
                    art.svg,
                    r##"<path stroke="#{color:06x}" stroke-width="1" d="M{start} {row}H{edge}{via}L{end} {tip}"/><circle cx="{end}" cy="{tip}" r="2.4" stroke="none" fill="#{color:06x}"/>"##
                );
                stage = stage.child(self.side_label(
                    key,
                    label,
                    if right { 792. } else { 6. },
                    row,
                    right,
                    p,
                    cx,
                ));
            }
        }
        let svg = format!(r#"<g transform="scale({k})">{}</g></g>"#, art.svg);
        stage = stage.child(div().absolute().inset_0().child(vector(w, h, svg)));
        for (id, x, y, width, height) in art.hits {
            let (left, top) = ((250. + x - width * 0.5) * k, (y - height * 0.5) * k);
            let round = width == height
                && !id.starts_with("DPad")
                && self.layout != InputLayout::KeyboardMouse;
            let control = if round {
                self.circle_control(id, left, top, width * k, p, cx)
            } else {
                self.control_button(id, left, top, width * k, height * k, p, cx)
            };
            stage = stage.child(control.children(self.live_mark(id, width * k, round, p)));
        }
        div().flex_shrink_0().child(stage)
    }

    fn render_controller(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let scheme = &self.glyph_scheme;
        let geo = geometry(self.body, scheme);
        let mut art = Diagram::new(geo.shell);
        if self.body.single() {
            let labels = self.labels();
            let left = self.body == PadBody::Left;
            single_joy_con(&mut art, &geo, left, &labels);
            // El botón de menú está a la izquierda en uno y a la derecha en el otro.
            let menu = ("Menu", if left { "−" } else { "+" });
            let face = |i: usize| (FACES[i], labels[i].as_str());
            let (near, far) = if left { (menu, face(1)) } else { (face(2), menu) };
            return self.diagram(
                art,
                [[("LB", "SL"), near, ("LS", "LS")], [("RB", "SR"), far, face(0)]],
                p,
                cx,
            );
        }
        art.stick("LS", geo.left, geo.size);
        art.stick("RS", geo.right, geo.size);
        art.dpad(geo.cross, geo.size);
        art.buttons(geo.face, geo.size, &self.labels());
        let (x, y) = geo.menu;
        let (sx, sy) = geo.shoulder;
        for (right, trigger, bumper, mid) in
            [(false, "LT", "LB", "View"), (true, "RT", "RB", "Menu")]
        {
            let mirror = |x: i32| if right { 500 - x } else { x };
            let x = mirror(x);
            let sx = mirror(sx);
            let mark = match (scheme, right) {
                (GlyphScheme::Nintendo, true) => "M-5 0H5M0 -5V5",
                (GlyphScheme::Nintendo, false) => "M-5 0H5",
                (_, true) => "M-5 -4H5M-5 0H5M-5 4H5",
                (_, false) => "M-5 -1V-5H3V-2M-2 -2H6V5H-2Z",
            };
            let _ = write!(
                art.svg,
                r##"<g transform="translate({x} {y})"><circle r="10" fill="#0b1119"/><path d="{mark}" stroke="#bdc8d5" stroke-width="1.5"/></g>"##
            );
            art.hits.push((mid, x as f32, y as f32, 22., 22.));
            art.hits
                .push((trigger, sx as f32, (sy - 9) as f32, 44., 18.));
            art.hits
                .push((bumper, sx as f32, (sy + 10) as f32, 58., 20.));
        }
        let idioma = self.stores.idioma(cx);
        let chips = match scheme {
            GlyphScheme::Nintendo => ["ZL", "L", "−", "ZR", "R", "+"],
            GlyphScheme::PlayStation => [
                "L2",
                "L1",
                i18n::LAB_CREAR.get(idioma),
                "R2",
                "R1",
                i18n::LAB_OPC.get(idioma),
            ],
            _ => ["LT", "LB", "View", "RT", "RB", i18n::LAB_MENU.get(idioma)],
        };
        self.diagram(
            art,
            [
                [("LT", chips[0]), ("LB", chips[1]), ("View", chips[2])],
                [("RT", chips[3]), ("RB", chips[4]), ("Menu", chips[5])],
            ],
            p,
            cx,
        )
    }

    fn render_keyboard_mouse(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let mut art = Diagram::new(
            r##"<rect x="-9" y="80" width="400" height="182" rx="14" fill="#111a24" stroke-width="2"/>
            <rect x="-4" y="85" width="390" height="172" rx="10" stroke="#354657"/>
            <path d="M450 94C408 94 408 132 408 183C408 243 492 243 492 183C492 132 492 94 450 94Z" stroke-width="2" fill="#111a24"/>
            <path d="M450 94V151M408 155Q450 145 492 155M417 174Q420 213 450 214Q480 213 483 174"/>
            <rect x="443" y="110" width="14" height="29" rx="7" fill="#263443"/><path d="M447 119h6m-6 5h6m-6 5h6"/>"##,
        );
        art.hits.extend([
            ("L", 426., 125., 30., 49.),
            ("R", 474., 125., 30., 49.),
            ("Wheel", 450., 125., 15., 30.),
        ]);
        for (i, row) in [
            "Esc 1 2 3 4 5 6 7 8 9 0 Del",
            "Tab Q W E R T Y U I O P Enter",
            "Caps A S D F G H J K L Ñ",
            "Shift Z X C V B N M ↑ Shift",
            "Ctrl Alt Space Alt ← ↓ →",
        ]
        .into_iter()
        .enumerate()
        {
            let mut x = 3;
            let y = 93 + i as i32 * 32;
            for key in row.split_whitespace() {
                let width = match key {
                    "Caps" => 60,
                    "Shift" => 60,
                    "Ctrl" => 44,
                    "Alt" => 44,
                    "Space" => 132,
                    _ => 28,
                };
                let mid = x + width / 2;
                let id = match key {
                    "A" => "KeyA",
                    "L" => "KeyL",
                    "R" => "KeyR",
                    _ => key,
                };
                let active = matches!(
                    id,
                    "W" | "KeyA" | "S" | "D" | "E" | "Shift" | "Esc" | "Space"
                );
                let (fill, color) = if active {
                    ("#2d3847", "#d9e2ee")
                } else {
                    ("#131d28", "#8191a6")
                };
                let _ = write!(
                    art.svg,
                    r##"<rect x="{x}" y="{y}" width="{width}" height="27" rx="4" stroke="#465569" fill="{fill}"/><text x="{mid}" y="{}" font-size="11" text-anchor="middle" fill="{color}" stroke="none">{key}</text>"##,
                    y + 18
                );
                if active && !art.hits.iter().any(|h| h.0 == id) {
                    art.hits
                        .push((id, mid as f32, y as f32 + 13.5, width as f32, 27.));
                }
                x += 32 + (width - 28);
            }
        }
        self.diagram(
            art,
            [
                [("Esc", "Esc"), ("KeyA", "A"), ("Shift", "Shift")],
                [("R", "R"), ("Wheel", "↕"), ("L", "L")],
            ],
            p,
            cx,
        )
    }

    fn render_mobile(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let mut art = Diagram::new(
            r##"<rect x="5" y="51" width="490" height="238" rx="41" fill="#111a24" stroke-width="2.5"/>
            <rect x="13" y="59" width="474" height="222" rx="34" fill="#0b121b"/>
            <path d="M95 51v-4h42v4m11 0v-4h42v4M219 271h62" stroke-width="3"/>
            <circle cx="25" cy="170" r="5"/><rect x="177" y="104" width="146" height="102" rx="14" stroke-dasharray="5 5"/>
            <path d="M227 160h46m-8-8 8 8-8 8m-30 0-8-8 8-8M250 137v46m-8-8 8 8 8-8m-16-30 8-8 8 8"/>
            <rect x="60" y="76" width="67" height="22" rx="11"/><rect x="373" y="76" width="67" height="22" rx="11"/>
            <g font-size="12" fill="#b6c4d4" text-anchor="middle" stroke="none"><text x="93" y="91">LT</text><text x="407" y="91">RT</text></g>
            <path d="M156 81h16m-16 6h16m-16 6h16m156-6h16m-8-8v16"/>"##,
        );
        art.stick("LS", (105, 175), 1.25);
        art.buttons((395, 175), 1.15, &self.labels());
        art.hits.extend([
            ("LT", 93., 87., 67., 22.),
            ("RT", 407., 87., 67., 22.),
            ("View", 164., 87., 24., 23.),
            ("Menu", 336., 87., 24., 23.),
            ("Touch", 250., 155., 146., 102.),
        ]);
        self.diagram(
            art,
            [
                [("LT", "LT"), ("LS", "LS"), ("Touch", "↔")],
                [("RT", "RT"), ("B", "B"), ("A", "A")],
            ],
            p,
            cx,
        )
    }

    fn render_generic_layout(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let mut art = Diagram::new(
            r##"<rect x="36" y="64" width="428" height="212" rx="24" fill="#111a24" stroke-width="2"/>
        <rect x="45" y="73" width="410" height="194" rx="17"/>
        <path d="M46 120H454M203 158h94m-94 8h94m-94 8h94m-94 8h94m-94 8h94m-94 8h94" stroke="#405066"/>
        <g fill="#0b131c"><rect x="73" y="87" width="64" height="20" rx="10"/><rect x="363" y="87" width="64" height="20" rx="10"/>
        <rect x="162" y="87" width="40" height="20" rx="10"/><rect x="298" y="87" width="40" height="20" rx="10"/></g>
        <g font-size="12" fill="#b6c4d4" text-anchor="middle" stroke="none"><text x="105" y="101">L</text><text x="395" y="101">R</text></g>
        <path d="M175 97h14m122 0h14m-7-7v14"/><circle cx="250" cy="96" r="4" fill="#93a4b7"/>"##,
        );
        art.dpad((121, 190), 1.35);
        art.buttons((379, 190), 1.23, &self.labels());
        art.hits.extend([
            ("LB", 105., 97., 64., 20.),
            ("RB", 395., 97., 64., 20.),
            ("View", 182., 97., 40., 20.),
            ("Menu", 318., 97., 40., 20.),
        ]);
        self.diagram(
            art,
            [
                [("LB", "L"), ("DPad Left", "←"), ("DPad Down", "↓")],
                [("RB", "R"), ("B", "2"), ("A", "1")],
            ],
            p,
            cx,
        )
    }

    fn render_input_stage(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let layout = self.layout;
        let drawing = match layout {
            InputLayout::Controller => self.render_controller(p, cx),
            InputLayout::KeyboardMouse => self.render_keyboard_mouse(p, cx),
            InputLayout::Mobile => self.render_mobile(p, cx),
            InputLayout::Generic => self.render_generic_layout(p, cx),
        };
        let labels = self.labels();
        let mut columns = div()
            .flex()
            .w_full()
            .items_start()
            .justify_between()
            .gap(px(8.))
            .flex_wrap();
        let mut column = |title: &str, rows: &[(&str, &str)]| {
            let mut group = div()
                .flex_1()
                .min_w(px(125.))
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .px(px(6.))
                        .mb(px(5.))
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(11.))
                        .text_color(rgb(p.ink_muted))
                        .child(title.to_owned()),
                );
            for &(key, chip) in rows {
                let shown_action = i18n::etiqueta_accion(idioma, self.action(key));
                group =
                    group.child(self.key_cap_interactive(key, chip, shown_action, true, p, cx));
            }
            group
        };
        if layout == InputLayout::KeyboardMouse {
            columns = columns
                .child(column(
                    i18n::LAB_GRP_MOVIMIENTO.get(idioma),
                    &[("W", "W"), ("KeyA", "A"), ("S", "S"), ("D", "D")],
                ))
                .child(column(
                    i18n::LAB_GRP_ACCIONES.get(idioma),
                    &[
                        ("Shift", "Shift"),
                        ("Space", i18n::LAB_ESPACIO.get(idioma)),
                        ("E", "E"),
                    ],
                ))
                .child(column(i18n::LAB_GRP_SISTEMA.get(idioma), &[("Esc", "Esc")]))
                .child(column(
                    i18n::LAB_GRP_RATON.get(idioma),
                    &[("L", "L"), ("R", "R"), ("Wheel", "↕")],
                ));
        } else {
            if matches!(layout, InputLayout::Controller | InputLayout::Mobile) {
                columns = columns.child(column(i18n::LAB_GRP_STICK_IZQ.get(idioma), &[("LS", "LS")]));
            }
            if layout != InputLayout::Mobile && !self.body.single() {
                let rows: Vec<_> = DIRECTIONS.into_iter().zip(ARROWS).collect();
                columns = columns.child(column(i18n::LAB_GRP_CRUCETA.get(idioma), &rows));
            }
            if layout != InputLayout::Controller {
                columns = columns.child(column(
                    i18n::LAB_GRP_SISTEMA.get(idioma),
                    &[("View", "−"), ("Menu", "+")],
                ));
            }
            if layout == InputLayout::Controller && !self.body.single() {
                columns = columns.child(column(i18n::LAB_GRP_STICK_DER.get(idioma), &[("RS", "RS")]));
            } else if layout == InputLayout::Mobile {
                columns = columns.child(column(i18n::LAB_GRP_TACTIL.get(idioma), &[("Touch", "↔")]));
            }
            let faces: Vec<_> = FACES
                .into_iter()
                .zip(labels.iter().map(String::as_str))
                .collect();
            columns = columns.child(column(i18n::LAB_GRP_FRONTALES.get(idioma), &faces));
        }
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .child(drawing)
            .child(columns)
    }

    /// Ayuda al pie del Controller Lab, con los botones del modo sofá si es mando.
    fn footer_help(&self, idioma: Idioma) -> String {
        if matches!(self.layout, InputLayout::Controller | InputLayout::Generic) {
            let labels = self.labels();
            i18n::lab_ayuda_sofa(idioma, self.body.single(), &labels[0], &labels[1])
        } else {
            i18n::lab_ayuda_simple(idioma).to_owned()
        }
    }

    fn render_inspector(&self, p: &ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let selected = self.selected();
        let current = self.action(selected);
        let mut actions = div().flex().flex_col().gap(px(3.));
        for action in QUICK_ACTIONS {
            let active = current == action;
            let hover = p.surface_2;
            actions = actions.child(
                div()
                    .id(SharedString::from(format!("remap-action-{action}")))
                    .sofa()
                    .h(px(super::sofa::zona(30.)))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .rounded(px(p.radio(shape::CHIP)))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(hover)))
                    .when(active, |e| {
                        e.bg(color_alpha(p.accent, 55))
                            .text_color(rgb(p.accent_text))
                            .font_weight(FontWeight::BOLD)
                    })
                    .child(i18n::etiqueta_accion(idioma, action))
                    .when(active, |e| {
                        e.child(line_icon(
                            r#"<path d="m5 12 5 5 9-10"/>"#,
                            p.accent_text,
                            14,
                        ))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.remap_selected(action, cx))),
            );
        }
        let title = if let Some(i) = FACES.iter().position(|&key| key == selected) {
            i18n::boton_generico(idioma, &self.labels()[i])
        } else {
            button_title(selected, idioma)
                .split(" · ")
                .next()
                .unwrap_or(selected)
                .to_owned()
        };
        let device = self.seat.and_then(|seat| self.stores.session.read(cx).device(seat));
        let controller = self.stores.controller.read(cx);
        let can_rumble = controller.rumble_blocked(device, idioma).is_none();
        let unsure = self.seat.and_then(|seat| self.stores.session.read(cx).unsure_pad(seat));
        let feedback = match unsure {
            Some(_) => i18n::LAB_CONFIRMA_MISMO_MANDO.get(idioma),
            None => controller.rumble_text(device, idioma),
        };
        let label = |s: &'static str| {
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.))
                .text_color(rgb(p.ink_muted))
                .child(s)
        };
        div()
            .w(px(248.))
            .max_w(relative(1.))
            .flex_shrink_0()
            .p(px(15.))
            .rounded(px(p.radio(shape::CARD)))
            .bg(rgb(p.surface))
            .border_2()
            .border_color(rgb(p.border))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .child(i18n::LAB_INSPECTOR_REMAPEO.get(idioma)),
            )
            .child(
                div()
                    .bg(rgb(p.surface_2))
                    .rounded(px(p.radio(shape::CONTROL)))
                    .p(px(10.))
                    .child(div().text_color(rgb(p.ink_muted)).child(title))
                    .child(
                        div()
                            .mt(px(3.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(i18n::etiqueta_accion(idioma, current).to_owned()),
                    ),
            )
            .child(label(i18n::LAB_ACCIONES_RAPIDAS.get(idioma)))
            .child(actions)
            .child(
                Self::pill(
                    "controller-reset-remap".into(),
                    i18n::LAB_RESTABLECER.get(idioma),
                    false,
                    p,
                )
                .justify_center()
                .on_click(cx.listener(|this, _, _, cx| this.reset_selected(cx))),
            )
            .child(
                Self::pill(
                    "controller-test-haptics".into(),
                    i18n::LAB_PROBAR_VIBRACION.get(idioma),
                    can_rumble,
                    p,
                )
                .justify_center()
                .when(!can_rumble, |el| el.opacity(0.6))
                .on_click(cx.listener(|this, _, _, cx| this.test_rumble(cx))),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .text_color(rgb(p.ink_muted))
                    .child(feedback),
            )
    }
}

impl Render for ControllerLabView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette;
        let idioma = self.stores.idioma(cx);
        if let Some(seat) = self.seat {
            self.follow_seat(seat, cx);
        }
        let measured = self.available_width.clone();
        let width = measured
            .get()
            .unwrap_or_else(|| f32::from(window.viewport_size().width) - 176.);
        let stacked = width < 1020.;
        let available = width - 36. - if stacked { 0. } else { 266. };
        self.scale = (available / 1000.).clamp(0.28, 1.1);
        div().size_full().rounded(px(p.radio(shape::PANEL))).bg(rgb(p.bg)).border_2().border_color(rgb(p.border)).overflow_hidden()
            .child(super::ambiente::panel(p, p.bg, p.radio(shape::PANEL)))
            .font_family(crate::fonts::family()).text_size(px(13.)).text_color(rgb(p.ink))
            .on_children_prepainted(move |bounds,window,_|{
                if let Some(rect)=bounds.first() {
                    let width=f32::from(rect.size.width).floor();
                    if width>0. && measured.replace(Some(width))!=Some(width) {
                        window.request_animation_frame();
                    }
                }
            })
            .child(if self.seat.is_none() { self.render_cover(&p,cx) } else { div().id("controller-lab-scroll").size_full().overflow_y_scroll()
                .child(self.render_header(&p,cx))
                .child(div().flex().p(px(18.)).gap(px(18.)).items_center()
                    .when(stacked,|e|e.flex_col().items_stretch())
                    .child(self.render_input_stage(&p,cx).when(stacked,|e|e.flex_none().w_full()))
                    .child(self.render_inspector(&p,cx).when(stacked,|e|e.w_full())))
                .child(div().px(px(18.)).py(px(9.)).border_t_2().border_color(rgb(p.border))
                    .text_size(px(12.)).text_color(rgb(p.ink_muted))
                    .child(self.footer_help(idioma))) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn pad_art_is_valid_and_targets_fit_the_viewbox() {
        for (body, scheme) in [
            (PadBody::Standard, GlyphScheme::Xbox),
            (PadBody::Standard, GlyphScheme::PlayStation),
            (PadBody::Standard, GlyphScheme::Nintendo),
            (PadBody::Standard, GlyphScheme::Generic),
            (PadBody::Handheld, GlyphScheme::Xbox),
            (PadBody::Pair, GlyphScheme::Nintendo),
        ] {
            let g = geometry(body, &scheme);
            let mut art = Diagram::new(g.shell);
            art.stick("LS", g.left, g.size);
            art.stick("RS", g.right, g.size);
            art.dpad(g.cross, g.size);
            art.buttons(g.face, g.size, &face_button_labels(scheme, false));
            assert_eq!(art.hits.len(), 10);
            for (id, x, y, w, h) in art.hits {
                assert!(
                    x >= w / 2. && x + w / 2. <= 500. && y >= h / 2. && y + h / 2. <= 340.,
                    "{body:?} {id}"
                );
            }
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="340">{}</g></svg>"#,
                art.svg
            );
            assert!(resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).is_ok());
        }
    }

    #[::core::prelude::v1::test]
    fn a_single_joy_con_only_draws_what_it_has() {
        for (kind, left) in [(DeviceKind::JoyConLeft, true), (DeviceKind::JoyConRight, false)] {
            let geo = geometry(look(Some(kind)).2, &GlyphScheme::Nintendo);
            let mut art = Diagram::new(geo.shell);
            single_joy_con(&mut art, &geo, left, &kind.face_labels().map(str::to_owned));
            let mut ids: Vec<_> = art.hits.iter().map(|hit| hit.0).collect();
            ids.sort_unstable();
            assert_eq!(ids, ["A", "B", "LB", "LS", "Menu", "RB", "X", "Y"]);
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{}</g></svg>"#, art.svg);
            assert!(resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).is_ok());
        }
    }

    #[::core::prelude::v1::test]
    fn the_letters_shown_at_first_are_the_printed_ones() {
        for kind in [
            DeviceKind::Xbox,
            DeviceKind::PlayStation,
            DeviceKind::Nintendo,
            DeviceKind::JoyConPair,
            DeviceKind::Generic,
        ] {
            assert_eq!(face_button_labels(look(Some(kind)).1, true), kind.face_labels(), "{kind:?}");
        }
    }

    #[::core::prelude::v1::test]
    fn the_drawing_follows_the_detected_device() {
        let pad = InputLayout::Controller;
        let standard = PadBody::Standard;
        for (kind, expected) in [
            (None, (pad, GlyphScheme::Xbox, standard)),
            (Some(DeviceKind::Xbox), (pad, GlyphScheme::Xbox, standard)),
            (Some(DeviceKind::PlayStation), (pad, GlyphScheme::PlayStation, standard)),
            (Some(DeviceKind::Nintendo), (pad, GlyphScheme::Nintendo, standard)),
            (Some(DeviceKind::JoyConPair), (pad, GlyphScheme::Nintendo, PadBody::Pair)),
            (Some(DeviceKind::JoyConLeft), (pad, GlyphScheme::Nintendo, PadBody::Left)),
            (Some(DeviceKind::JoyConRight), (pad, GlyphScheme::Nintendo, PadBody::Right)),
            (Some(DeviceKind::Handheld), (pad, GlyphScheme::Xbox, PadBody::Handheld)),
            (
                Some(DeviceKind::KeyboardMouse),
                (InputLayout::KeyboardMouse, GlyphScheme::Xbox, standard),
            ),
            (Some(DeviceKind::Phone), (InputLayout::Mobile, GlyphScheme::Xbox, standard)),
            (Some(DeviceKind::Generic), (InputLayout::Generic, GlyphScheme::Generic, standard)),
        ] {
            assert_eq!(look(kind), expected, "{kind:?}");
        }
    }

    #[::core::prelude::v1::test]
    fn every_control_of_the_pad_moves_on_its_own() {
        let controls = [
            "A", "B", "X", "Y", "LB", "RB", "View", "Menu", "DPad Up", "DPad Down", "DPad Left",
            "DPad Right", "LT", "RT", "LS", "RS",
        ];
        let rest = NormalizedPadState::default();
        for id in controls {
            assert!(!live_control(&rest, id).unwrap().active(), "{id}");
        }
        assert_eq!(live_control(&rest, "W"), None);
        let bits = [
            0x1000, 0x2000, 0x4000, 0x8000, 0x0100, 0x0200, 0x0020, 0x0010, 0x0001, 0x0002, 0x0004,
            0x0008,
        ];
        for (bit, id) in bits.into_iter().zip(controls) {
            let pad = NormalizedPadState::from_xinput(bit, (0, 0), (0, 0), (0, 0));
            for other in controls {
                assert_eq!(live_control(&pad, other).unwrap().active(), other == id, "{id} {other}");
            }
        }
        // En pantalla la palanca hacia arriba sube, y la deriva no la mueve.
        let pad = NormalizedPadState::from_xinput(0, (255, 0), (0, i16::MAX), (900, -700));
        assert_eq!(live_control(&pad, "LT"), Some(Live::Trigger(1.)));
        assert_eq!(live_control(&pad, "LS"), Some(Live::Stick(0., -1., false)));
        assert_eq!(live_control(&pad, "RS"), Some(Live::Stick(0., 0., false)));
    }

    #[::core::prelude::v1::test]
    fn face_labels_cover_all_schemes_and_nintendo_swap() {
        assert_eq!(
            face_button_labels(GlyphScheme::Xbox, false),
            vec!["A", "B", "X", "Y"]
        );
        assert_eq!(
            face_button_labels(GlyphScheme::PlayStation, false),
            vec!["✕", "○", "□", "△"]
        );
        assert_eq!(
            face_button_labels(GlyphScheme::Nintendo, false),
            vec!["A", "B", "X", "Y"]
        );
        assert_eq!(
            face_button_labels(GlyphScheme::Nintendo, true),
            vec!["B", "A", "Y", "X"]
        );
        assert_eq!(
            face_button_labels(GlyphScheme::Generic, false),
            vec!["1", "2", "3", "4"]
        );
    }

    #[::core::prelude::v1::test]
    fn reset_remaps_clears_every_assignment() {
        let mut remaps = HashMap::from([
            ("A".to_owned(), "Confirmar".to_owned()),
            ("B".to_owned(), "Cancelar".to_owned()),
        ]);

        reset_remaps(&mut remaps);

        assert!(remaps.is_empty());
    }
}
