//! Tesos en pantalla: el retrato de cada asiento, el editor «Tu Teso» y la hoja de revisión.

mod perfiles;

use std::{cell::Cell, rc::Rc};

use gpui_kit::{prelude::FluentBuilder, *};

use crate::{
    idioma::{Idioma, Par, tablero, teso as i18n},
    state::AppStores,
    teso::{
        adornos::ADORNOS,
        de_asiento,
        dibujo::ESQUINA,
        editor::Editor,
        imagenes::{pedir, Dibujo},
        modelo::{ANIMALES, ANIMALES_OFRECIDOS, COLORES, MAX_ADORNOS, RANGO_GIRO, RANGO_TAMANO},
        Adorno, Mando, Parte, Teso, Vista, LISTOS,
    },
    StartupView,
};

use super::sofa::{self, SofaTarget};
use super::{
    artwork::line_icon, color_alpha, modes_modal::PLAYER_COLORS, sections::scroll_indicator,
    theme::ThemePalette,
};

pub(crate) use perfiles::DIALOGOS;

/// Por debajo de este tamaño las patas y el mando no se distinguen: se enseña solo el busto.
const MIN_CON_MANDO: f32 = 40.;
const RANURA_LIENZO: u32 = 0;

fn imagen(dibujo: Dibujo, size: f32, ranura: Option<u32>) -> Div {
    // Al doble, como el resto de dibujos, para pantallas densas.
    let lado = (size * 2.).round() as u32;
    div()
        .flex_shrink_0()
        .size(px(size))
        .when_some(pedir(dibujo, lado, ranura), |el, imagen| {
            el.child(img(imagen).size_full().object_fit(ObjectFit::Fill))
        })
}

fn retrato(teso: &Teso, vista: Vista, size: f32, ranura: Option<u32>) -> Div {
    imagen(Dibujo::Teso(teso.clone(), vista), size, ranura)
}

/// Teso de un asiento con el borde de su color. Cuál le toca lo dice `AppStores::tesos`.
pub(super) fn asiento(asiento: usize, size: f32, teso: &Teso, mando: Option<Mando>) -> Div {
    let vista = mando
        .filter(|_| size >= MIN_CON_MANDO)
        .map_or(Vista::Busto, Vista::Mando);
    let borde = if size >= MIN_CON_MANDO { 2. } else { 1. };
    div()
        .relative()
        .flex_shrink_0()
        .size(px(size))
        .child(retrato(teso, vista, size, None))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(size * ESQUINA))
                .border(px(borde))
                .border_color(rgb(PLAYER_COLORS[asiento % 8])),
        )
}

/// Busto dentro de un borde: `size` es el lado total y las esquinas son concéntricas.
pub(super) fn con_marco(teso: &Teso, size: f32, borde: f32, color: Rgba) -> Div {
    let lado = size - 2. * borde;
    div()
        .flex_shrink_0()
        .size(px(size))
        .rounded(px(lado * ESQUINA + borde))
        .border(px(borde))
        .border_color(color)
        .child(retrato(teso, Vista::Busto, lado, None))
}

/// Cómo se llama cada pestaña en `--vista=teso-…`, en el orden de `Pestana::TODAS`.
pub(crate) const PESTANAS: [&str; Pestana::TODAS.len()] = [
    "listos", "orejas", "pelaje", "pelo", "manchas", "ojos", "boca", "mejillas", "fondo", "adornos",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pestana {
    Partes(Par, &'static [Parte]),
    Adornos,
    Listos,
}

impl Pestana {
    const TODAS: [Self; 10] = [
        Self::Listos,
        Self::orejas(ANIMALES_OFRECIDOS),
        Self::Partes(i18n::TAB_PELAJE, &[Parte::Color, Parte::Pelaje]),
        Self::Partes(i18n::TAB_PELO, &[Parte::ColorPelo, Parte::Pelo]),
        Self::Partes(i18n::TAB_MANCHAS, &[Parte::ColorManchas, Parte::Manchas]),
        Self::Partes(i18n::TAB_OJOS, &[Parte::OjoIzquierdo, Parte::OjoDerecho]),
        Self::Partes(i18n::TAB_BOCA, &[Parte::Boca]),
        Self::Partes(i18n::TAB_MEJILLAS, &[Parte::Mejillas]),
        Self::Partes(i18n::TAB_FONDO, &[Parte::ColorFondo, Parte::Fondo]),
        Self::Adornos,
    ];

    /// Con un solo animal no hay nada que elegir: quedan las orejas.
    const fn orejas(animales: u8) -> Self {
        if animales > 1 {
            Self::Partes(i18n::TAB_ANIMAL, &[Parte::Especie, Parte::Orejas])
        } else {
            Self::Partes(i18n::TAB_OREJAS, &[Parte::Orejas])
        }
    }

    fn nombre(self, idioma: Idioma) -> &'static str {
        match self {
            Self::Partes(nombre, _) => nombre.get(idioma),
            Self::Adornos => i18n::TAB_ADORNOS.get(idioma),
            Self::Listos => i18n::TAB_LISTOS.get(idioma),
        }
    }
}

fn titulo_de(parte: Parte, idioma: Idioma) -> &'static str {
    match parte {
        Parte::Especie => i18n::PARTE_ANIMAL.get(idioma),
        Parte::Pelaje => i18n::PARTE_TIPO_PELAJE.get(idioma),
        Parte::Color => i18n::PARTE_COLOR_PELAJE.get(idioma),
        Parte::Orejas => i18n::PARTE_OREJAS.get(idioma),
        Parte::Pelo => i18n::PARTE_PEINADO.get(idioma),
        Parte::ColorPelo => i18n::PARTE_COLOR_PELO.get(idioma),
        Parte::Manchas => i18n::PARTE_MANCHAS.get(idioma),
        Parte::ColorManchas => i18n::PARTE_COLOR_MANCHAS.get(idioma),
        Parte::OjoIzquierdo => i18n::PARTE_OJO_IZQ.get(idioma),
        Parte::OjoDerecho => i18n::PARTE_OJO_DER.get(idioma),
        Parte::Boca => i18n::PARTE_BOCA.get(idioma),
        Parte::Mejillas => i18n::PARTE_MEJILLAS.get(idioma),
        Parte::Fondo => i18n::PARTE_DIBUJO_FONDO.get(idioma),
        Parte::ColorFondo => i18n::PARTE_COLOR_FONDO.get(idioma),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    Cerrado,
    Editor,
    Perfiles,
    Hoja,
}

/// Lo que se arrastra con el mouse.
#[derive(Clone, Copy)]
enum Arrastre {
    /// Distancia del puntero al centro del adorno.
    Adorno(f32, f32),
    Tamano,
    Giro,
}

/// Si se escribe un nombre y qué diálogo hay.
type Encima = (bool, Option<std::mem::Discriminant<crate::perfiles::Dialogo>>);
type Medida = Rc<Cell<Option<Bounds<Pixels>>>>;

pub struct TesoView {
    stores: AppStores,
    modo: Modo,
    editor: Editor,
    /// De qué perfil es el Teso que se edita. `None` si salió de los ajustes.
    editando: Option<String>,
    /// El Teso que se está escribiendo en su perfil y el número de ese pedido.
    guardando: Option<(u64, Teso)>,
    /// Ya se guardó: se cierra en el próximo dibujado, que es quien puede mover el foco.
    guardado: bool,
    /// Lo que hay en el editor no se pudo guardar: al volver a abrirlo sigue ahí.
    sin_guardar: bool,
    /// El perfil cuyos datos se miran.
    mirado: Option<String>,
    /// El perfil al que se le escribe un nombre y lo escrito.
    nombre: Option<(String, String)>,
    foco_nombre: FocusHandle,
    /// Lo que tapaba la lista de perfiles en el último dibujado.
    encima: Encima,
    scroll_perfiles: ScrollHandle,
    pestana: Pestana,
    /// Mensaje y si es un error.
    aviso: Option<(String, bool)>,
    arrastre: Option<Arrastre>,
    lienzo: Medida,
    barras: [Medida; 2],
    foco: FocusHandle,
    /// Falta tomar el foco al abrir.
    enfocar: bool,
    /// Adonde vuelve el teclado al cerrar.
    foco_previo: Option<FocusHandle>,
    scroll: ScrollHandle,
    scroll_izquierda: ScrollHandle,
}

impl TesoView {
    pub fn new(stores: AppStores, inicio: StartupView, cx: &mut Context<Self>) -> Self {
        cx.observe(&stores.theme_atmosphere, |_, _, cx| cx.notify())
            .detach();
        cx.observe(&stores.perfiles, |este, _, cx| {
            este.seguir_guardado(cx);
            este.seguir_perfil(cx);
            cx.notify();
        })
        .detach();
        let modo = match inicio {
            StartupView::Teso(_) => Modo::Editor,
            StartupView::TesoHoja => Modo::Hoja,
            StartupView::Perfiles(_) => Modo::Perfiles,
            _ => Modo::Cerrado,
        };
        let teso = stores.mi_teso(cx);
        let editando = stores.perfiles.read(cx).activo().map(|p| p.id.clone());
        Self {
            stores,
            modo,
            editor: Editor::new(teso),
            editando,
            guardando: None,
            guardado: false,
            sin_guardar: false,
            mirado: None,
            nombre: None,
            foco_nombre: cx.focus_handle().tab_index(0).tab_stop(true),
            encima: (false, None),
            scroll_perfiles: ScrollHandle::new(),
            pestana: match inicio {
                StartupView::Teso(i) => Pestana::TODAS[usize::from(i)],
                _ => Pestana::TODAS[0],
            },
            aviso: None,
            arrastre: None,
            lienzo: Medida::default(),
            barras: Default::default(),
            foco: cx.focus_handle(),
            enfocar: modo != Modo::Cerrado,
            foco_previo: None,
            scroll: ScrollHandle::new(),
            scroll_izquierda: ScrollHandle::new(),
        }
    }

    /// Botón de la barra lateral.
    pub fn boton(vista: &Entity<Self>, p: ThemePalette, cx: &App) -> Stateful<Div> {
        let este = vista.read(cx);
        let idioma = este.stores.idioma(cx);
        let tip = i18n::TU_TESO.get(idioma);
        let abierto = matches!(este.modo, Modo::Editor | Modo::Perfiles);
        let teso = &este.stores.mi_teso(cx);
        let vista = vista.clone();
        div()
            .id("navrail-teso")
            .sofa()
            .p(px(2.))
            .rounded(px(13.))
            .border_2()
            .border_color(if abierto { rgb(p.accent) } else { rgba(0) })
            .cursor_pointer()
            .tab_index(0)
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .tooltip(move |_, cx| super::theme::hint(tip, cx))
            .child(retrato(teso, Vista::Busto, 42., None))
            .on_click(move |_, _, cx| vista.update(cx, |este, cx| este.abrir(cx)))
    }

    fn abrir(&mut self, cx: &mut Context<Self>) {
        // Uno que no se guardó, o que aún se está guardando, sigue como estaba: no hay otra copia.
        if self.guardando.is_none() && !std::mem::take(&mut self.sin_guardar) {
            self.cargar_editor(cx);
        }
        self.modo = Modo::Editor;
        self.aviso = None;
        self.enfocar = true;
        cx.notify();
    }

    fn cargar_editor(&mut self, cx: &App) {
        self.editor = Editor::new(self.stores.mi_teso(cx));
        self.editando = self.stores.perfiles.read(cx).activo().map(|p| p.id.clone());
        self.arrastre = None;
    }

    /// Si cambió el perfil del usuario, el editor pasa al suyo. Lo que esté a medias no se pierde:
    /// se guardará en el perfil del que salió.
    fn seguir_perfil(&mut self, cx: &App) {
        let activo = self.stores.perfiles.read(cx).activo().map(|p| &p.id);
        let mismo = activo == self.editando.as_ref();
        // Mientras se guarda no se sabe todavía contra qué comparar: se mira al terminar.
        if self.guardando.is_none()
            && !self.editor.cambiado()
            && !self.editor.en_gesto()
            && perfiles::otro_teso(self.editor.actual(), &self.stores.mi_teso(cx), mismo)
        {
            self.cargar_editor(cx);
        }
    }

    /// «Volver» del modo sofá: suelta el adorno elegido o cierra sin guardar, como Escape.
    pub(super) fn volver(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.modo == Modo::Cerrado {
            return false;
        }
        if self.modo == Modo::Perfiles {
            self.volver_perfiles(window, cx);
        } else if self.modo == Modo::Editor && self.editor.elegido().is_some() {
            self.editar(cx, |e| e.elegir(None));
        } else {
            self.cerrar(window, cx);
        }
        true
    }

    /// Distinto en cada una de sus pantallas.
    pub(super) fn pantalla(&self) -> u8 {
        self.modo as u8
    }

    /// Hay algo que se perdería al cerrar la app.
    pub(super) fn a_medias(&self) -> bool {
        self.abierto() || self.sin_guardar || self.guardando.is_some()
    }

    pub(super) fn abierto(&self) -> bool {
        self.modo != Modo::Cerrado
    }

    fn cerrar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modo = Modo::Cerrado;
        self.guardado = false;
        self.sin_guardar = false;
        self.arrastre = None;
        self.nombre = None;
        self.stores.perfiles.update(cx, |perfiles, _| {
            perfiles.dialogo = None;
            perfiles.mensaje = None;
        });
        if let Some(foco) = self.foco_previo.take() {
            foco.focus(window, cx);
        }
        cx.notify();
    }

    fn guardar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.terminar_gesto();
        let teso = self.editor.actual().clone();
        if self
            .guardando
            .as_ref()
            .is_some_and(|(_, suyo)| *suyo == teso)
        {
            return;
        }
        let idioma = self.stores.idioma(cx);
        match self
            .stores
            .guardar_teso(self.editando.as_deref(), teso.clone(), cx)
        {
            Ok(None) => self.cerrar(window, cx),
            Ok(Some(turno)) => {
                self.guardando = Some((turno, teso));
                self.aviso = Some((i18n::GUARDANDO.get(idioma).to_owned(), false));
                cx.notify();
            }
            Err(motivo) => {
                self.aviso = Some((motivo, true));
                cx.notify();
            }
        }
    }

    /// Cierra el editor cuando su Teso ya está en disco. Si no se pudo guardar, sigue ahí con el
    /// perfil del que salió, para volver a intentarlo.
    fn seguir_guardado(&mut self, cx: &App) {
        let Some((turno, _)) = &self.guardando else {
            return;
        };
        let Some(resultado) = self.stores.perfiles.read(cx).como_quedo(*turno) else {
            return;
        };
        let Some((_, teso)) = self.guardando.take() else {
            return;
        };
        match resultado {
            Ok(()) => {
                self.editor.marcar_guardado(teso);
                self.aviso = None;
                // Lo que se cambió mientras se guardaba todavía no está guardado, y en «Perfiles» no
                // hay editor que cerrar.
                self.guardado = self.modo == Modo::Editor && !self.editor.cambiado();
            }
            Err(error) => {
                let idioma = self.stores.idioma(cx);
                self.sin_guardar = true;
                self.aviso = Some((i18n::teso_no_se_guardo(idioma, &error), true));
            }
        }
    }

    /// Todo cambio pasa por aquí: limpia el aviso y repinta. Si terminó el gesto en curso, el mouse
    /// suelta lo que arrastraba.
    fn editar<T>(&mut self, cx: &mut Context<Self>, cambio: impl FnOnce(&mut Editor) -> T) -> T {
        self.aviso = None;
        cx.notify();
        let resultado = cambio(&mut self.editor);
        if !self.editor.en_gesto() {
            self.arrastre = None;
        }
        resultado
    }

    fn sumar(&mut self, cx: &mut Context<Self>, cambio: impl FnOnce(&mut Editor) -> bool) {
        if !self.editar(cx, cambio) {
            let idioma = self.stores.idioma(cx);
            self.aviso = Some((i18n::LIMITE_ADORNOS.get(idioma).to_owned(), true));
        }
    }

    fn azar(&mut self, cx: &mut Context<Self>) {
        self.editar(cx, |e| e.poner(Teso::al_azar(&mut rand::thread_rng())));
    }

    fn copiar(&mut self, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        cx.write_to_clipboard(ClipboardItem::new_string(self.editor.actual().codigo()));
        self.aviso = Some((i18n::CODIGO_COPIADO.get(idioma).to_owned(), false));
        cx.notify();
    }

    fn pegar(&mut self, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let texto = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        self.aviso = Some(match Teso::desde_codigo(&texto) {
            Ok(teso) => {
                self.editar(cx, |e| e.poner(teso));
                (i18n::TESO_CARGADO_CODIGO.get(idioma).to_owned(), false)
            }
            Err(error) => (error.mensaje(idioma), true),
        });
        cx.notify();
    }

    // ---- Mouse ----

    /// Pasa un punto de la ventana a unidades del lienzo.
    fn en_lienzo(&self, punto: Point<Pixels>) -> Option<(f32, f32)> {
        let b = self.lienzo.get()?;
        let (x, y, lado) = Vista::Editor(None).marco();
        let ancho = f32::from(b.size.width).max(1.);
        Some((
            x + f32::from(punto.x - b.origin.x) / ancho * lado,
            y + f32::from(punto.y - b.origin.y) / ancho * lado,
        ))
    }

    fn pulsar_lienzo(&mut self, punto: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((x, y)) = self.en_lienzo(punto) else {
            return;
        };
        let tocado = self.editor.actual().adorno_en(x, y);
        self.editar(cx, |e| e.elegir(tocado));
        if let Some(adorno) = self.editor.adorno_elegido() {
            let (ax, ay) = adorno.posicion();
            self.arrastre = Some(Arrastre::Adorno(f32::from(ax) - x, f32::from(ay) - y));
            self.pestana = Pestana::Adornos;
            self.editor.empezar_gesto();
        }
    }

    fn mover_mouse(&mut self, punto: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(arrastre) = self.arrastre else {
            return;
        };
        match arrastre {
            Arrastre::Adorno(dx, dy) => {
                if let Some((x, y)) = self.en_lienzo(punto) {
                    self.editor.cambiar_adorno(|a| a.mover_a(x + dx, y + dy));
                }
            }
            Arrastre::Tamano => {
                if let Some(valor) = en_barra(&self.barras[0], punto, RANGO_TAMANO) {
                    self.editor.cambiar_adorno(|a| a.poner_tamano(valor));
                }
            }
            Arrastre::Giro => {
                if let Some(valor) = en_barra(&self.barras[1], punto, RANGO_GIRO) {
                    self.editor.cambiar_adorno(|a| a.poner_giro(valor));
                }
            }
        }
        cx.notify();
    }

    fn soltar(&mut self, cx: &mut Context<Self>) {
        if self.arrastre.take().is_some() {
            self.editor.terminar_gesto();
            cx.notify();
        }
    }

    // ---- Teclado ----

    fn tecla(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Con esto abierto, nada llega a la búsqueda ni al tablero.
        cx.stop_propagation();
        let tecla = &ev.keystroke;
        if self.modo == Modo::Perfiles {
            self.tecla_perfiles(tecla, window, cx);
            return;
        }
        let mayus = tecla.modifiers.shift;
        if self.modo == Modo::Hoja {
            if tecla.key == "escape" {
                self.cerrar(window, cx);
            }
            return;
        }
        if tecla.modifiers.control || tecla.modifiers.platform {
            match tecla.key.as_str() {
                "z" if mayus => self.editar(cx, Editor::rehacer),
                "z" => self.editar(cx, Editor::deshacer),
                "y" => self.editar(cx, Editor::rehacer),
                "s" => self.guardar(window, cx),
                "c" => self.copiar(cx),
                "v" => self.pegar(cx),
                _ => {}
            }
            return;
        }
        let paso = if mayus { 10 } else { 2 };
        match tecla.key.as_str() {
            "escape" if self.editor.elegido().is_some() => self.editar(cx, |e| e.elegir(None)),
            "escape" => self.cerrar(window, cx),
            "pagedown" => self.elegir_vecino(1, cx),
            "pageup" => self.elegir_vecino(-1, cx),
            _ if self.editor.elegido().is_none() => {}
            "left" => self.editar(cx, |e| e.mover(-paso, 0)),
            "right" => self.editar(cx, |e| e.mover(paso, 0)),
            "up" => self.editar(cx, |e| e.mover(0, -paso)),
            "down" => self.editar(cx, |e| e.mover(0, paso)),
            "+" | "=" => self.editar(cx, |e| e.cambiar_adorno(|a| a.poner_tamano(a.tamano() + 5))),
            "-" => self.editar(cx, |e| e.cambiar_adorno(|a| a.poner_tamano(a.tamano() - 5))),
            "r" => self.editar(cx, |e| e.girar(if mayus { -15 } else { 15 })),
            "v" => self.editar(cx, |e| e.cambiar_adorno(Adorno::voltear)),
            "f" => self.editar(cx, Editor::al_frente),
            "d" => self.sumar(cx, Editor::duplicar),
            "delete" | "backspace" => self.editar(cx, Editor::quitar),
            _ => {}
        }
    }

    fn elegir_vecino(&mut self, paso: isize, cx: &mut Context<Self>) {
        self.editar(cx, |e| e.elegir_vecino(paso));
        if self.editor.elegido().is_some() {
            self.pestana = Pestana::Adornos;
        }
    }

    // ---- Piezas ----

    fn accion(
        &self,
        p: ThemePalette,
        id: &'static str,
        texto: &'static str,
        activa: bool,
        cx: &mut Context<Self>,
        hacer: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        boton(p, id)
            .flex_1()
            .child(texto)
            .when(!activa, |el| el.opacity(0.4).cursor_not_allowed())
            .when(activa, |el| {
                el.on_click(cx.listener(move |este, _, window, cx| hacer(este, window, cx)))
            })
    }

    fn ficha(
        &self,
        p: ThemePalette,
        id: impl Into<ElementId>,
        elegida: bool,
        dibujo: Div,
        nombre: &'static str,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .sofa()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .w(px(86.))
            .p(px(6.))
            .rounded(px(p.radio(10.)))
            .border_2()
            .border_color(rgb(if elegida { p.accent } else { p.surface_2 }))
            .bg(rgb(p.surface_2))
            .text_size(px(11.5))
            .line_height(px(14.))
            .text_center()
            .font_weight(if elegida {
                FontWeight::BOLD
            } else {
                FontWeight::MEDIUM
            })
            .cursor_pointer()
            .tab_index(0)
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .child(dibujo)
            .child(nombre)
    }

    fn formas(&self, p: ThemePalette, parte: Parte, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let teso = self.editor.actual();
        let base = teso.sin_adornos();
        let actual = teso.parte(parte);
        let ofrecidas = parte.formas().iter().take(parte.ofrecidas().into());
        rejilla().children(ofrecidas.enumerate().map(|(i, nombre)| {
            let valor = i as u8;
            let ranura = 1 + parte as u32 * 32 + i as u32;
            let dibujo = retrato(&base.con(parte, valor), Vista::Busto, 64., Some(ranura));
            let id = SharedString::from(format!("teso-{parte:?}-{i}"));
            self.ficha(p, id, actual == valor, dibujo, nombre.get(idioma))
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.editar(cx, |e| e.cambiar_parte(parte, valor));
                }))
        }))
    }

    fn colores(
        &self,
        p: ThemePalette,
        id: &'static str,
        colores: &'static [(u32, Par)],
        actual: u8,
        cx: &mut Context<Self>,
        hacer: impl Fn(&mut Editor, u8) + Copy + 'static,
    ) -> Div {
        let idioma = self.stores.idioma(cx);
        let botones = colores.iter().enumerate().map(|(i, &(color, nombre))| {
            let elegido = usize::from(actual) == i;
            let tip = nombre.get(idioma);
            div()
                .id((id, i))
                .sofa()
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(if elegido { rgb(p.ink) } else { rgba(0) })
                .cursor_pointer()
                .tab_index(0)
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
                .focus_visible(move |s| s.border_color(rgb(p.warn)))
                .tooltip(move |_, cx| super::theme::hint(tip, cx))
                .child(
                    div()
                        .size(px(22.))
                        .rounded_full()
                        .border_1()
                        .border_color(color_alpha(p.ink, 90))
                        .bg(rgb(color)),
                )
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.editar(cx, |e| hacer(e, i as u8));
                }))
        });
        div().flex().flex_wrap().gap(px(4.)).children(botones)
    }

    fn panel(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let mut panel = columna().gap(px(10.));
        match self.pestana {
            Pestana::Partes(_, partes) => {
                for &parte in partes {
                    panel = panel.child(rotulo(p, titulo_de(parte, idioma)));
                    panel = panel.child(match parte.colores() {
                        Some(colores) => {
                            let actual = self.editor.actual().parte(parte);
                            let id = match parte {
                                Parte::Color => "teso-col-pelaje",
                                Parte::ColorPelo => "teso-col-pelo",
                                Parte::ColorManchas => "teso-col-manchas",
                                _ => "teso-col-fondo",
                            };
                            self.colores(p, id, colores, actual, cx, move |e, v| {
                                e.cambiar_parte(parte, v)
                            })
                        }
                        None => self.formas(p, parte, cx),
                    });
                }
                panel
            }
            Pestana::Listos => panel
                .child(rotulo(p, i18n::ELIGE_UNO_Y_CAMBIALO.get(idioma)))
                .child(
                    rejilla().children(LISTOS.iter().enumerate().map(|(i, (nombre, teso))| {
                        let elegido = self.editor.actual() == teso;
                        let dibujo = retrato(teso, Vista::Busto, 96., None);
                        self.ficha(p, ("teso-listo", i), elegido, dibujo, nombre.get(idioma))
                            .w(px(118.))
                            .on_click(cx.listener(move |este, _, _, cx| {
                                este.editar(cx, |e| e.poner(LISTOS[i].1.clone()));
                            }))
                    })),
                ),
            Pestana::Adornos => {
                let puestos = self.editor.actual().adornos();
                let elegido = self.editor.elegido();
                panel
                    .when(!puestos.is_empty(), |el| {
                        el.child(rotulo(
                            p,
                            i18n::en_tu_teso(idioma, puestos.len(), MAX_ADORNOS),
                        ))
                        .child(div().flex().flex_wrap().gap(px(6.)).children(
                            puestos.iter().enumerate().map(|(i, adorno)| {
                                boton(p, ("teso-puesto", i))
                                    .when(elegido == Some(i), |el| marcado(el, p))
                                    .child(adorno.nombre(idioma))
                                    .on_click(cx.listener(move |este, _, _, cx| {
                                        este.editar(cx, |e| e.elegir(Some(i)));
                                    }))
                            }),
                        ))
                    })
                    .child(rotulo(p, i18n::ANADE_Y_ARRASTRA.get(idioma)))
                    .child(rejilla().children(ADORNOS.iter().enumerate().map(|(i, info)| {
                        // Sobre crema se ven todos los contornos, también en temas oscuros.
                        let dibujo = div()
                            .p(px(6.))
                            .rounded(px(p.radio(14.)))
                            .bg(rgb(COLORES[7].0))
                            .child(imagen(Dibujo::Adorno(i as u8), 52., None));
                        self.ficha(p, ("teso-adorno", i), false, dibujo, info.nombre.get(idioma))
                            .on_click(cx.listener(move |este, _, _, cx| {
                                if let Some(adorno) = Adorno::de_tipo(i as u8) {
                                    este.sumar(cx, |e| e.agregar(adorno));
                                }
                            }))
                    })))
            }
        }
    }

    fn barra(
        &self,
        p: ThemePalette,
        cual: usize,
        valor: i16,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let idioma = self.stores.idioma(cx);
        let (id, texto, rango, unidad, arrastre) = [
            ("teso-tamano", i18n::TAMANO.get(idioma), RANGO_TAMANO, "%", Arrastre::Tamano),
            ("teso-giro", i18n::GIRO.get(idioma), RANGO_GIRO, "°", Arrastre::Giro),
        ][cual];
        let medida = self.barras[cual].clone();
        let parte = f32::from(valor - rango.0) / f32::from(rango.1 - rango.0);
        let nudo = move |este: &mut Self, delta: i16, cx: &mut Context<Self>| {
            este.editar(cx, |e| {
                e.cambiar_adorno(|a| match arrastre {
                    Arrastre::Giro => a.poner_giro(a.giro() + delta),
                    _ => a.poner_tamano(a.tamano() + delta),
                })
            });
        };
        columna()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(rgb(p.ink_muted))
                    .child(texto)
                    .child(format!("{valor}{unidad}")),
            )
            .child(
                div()
                    .on_children_prepainted(move |hijos, _, _| medida.set(hijos.first().copied()))
                    .id(id)
                    .px(px(8.))
                    // La barra mide 18; lo demás es sitio para atinarle.
                    .py(px(5. + super::sofa::margen(18.)))
                    .my(px(-super::sofa::margen(18.)))
                    .rounded_full()
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(move |s| s.bg(color_alpha(p.accent, 90)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |este, ev: &MouseDownEvent, _, cx| {
                            este.editor.empezar_gesto();
                            este.arrastre = Some(arrastre);
                            este.mover_mouse(ev.position, cx);
                        }),
                    )
                    .on_key_down(cx.listener(move |este, ev: &KeyDownEvent, _, cx| {
                        let delta = match ev.keystroke.key.as_str() {
                            "left" | "down" => -5,
                            "right" | "up" => 5,
                            _ => return,
                        };
                        nudo(este, delta, cx);
                        cx.stop_propagation();
                    }))
                    .child(
                        div()
                            .relative()
                            .h(px(8.))
                            .rounded_full()
                            .bg(rgb(p.surface_2))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(parte))
                                    .bg(rgb(p.accent)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top(px(-4.))
                                    .left(relative(parte))
                                    .ml(px(-8.))
                                    .size(px(16.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(rgb(p.ink))
                                    .bg(rgb(p.accent)),
                            ),
                    ),
            )
    }

    /// Ajustes del adorno elegido.
    fn ajustes(&self, p: ThemePalette, cx: &mut Context<Self>) -> Option<Div> {
        let idioma = self.stores.idioma(cx);
        let adorno = *self.editor.adorno_elegido()?;
        let fila = || div().flex().gap(px(6.));
        Some(
            caja(p)
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(adorno.nombre(idioma)),
                )
                .child(self.barra(p, 0, adorno.tamano(), cx))
                .child(self.barra(p, 1, adorno.giro(), cx))
                .child(self.colores(
                    p,
                    "teso-adorno-color",
                    &COLORES,
                    adorno.color(),
                    cx,
                    |e, v| e.cambiar_adorno(|a| a.poner_color(v)),
                ))
                .child(
                    fila()
                        .child(self.accion(p, "teso-voltear", i18n::VOLTEAR.get(idioma), true, cx, |este, _, cx| {
                            este.editar(cx, |e| e.cambiar_adorno(Adorno::voltear))
                        }))
                        .child(self.accion(p, "teso-frente", i18n::AL_FRENTE.get(idioma), true, cx, |este, _, cx| {
                            este.editar(cx, Editor::al_frente)
                        })),
                )
                .child(
                    fila()
                        .child(self.accion(p, "teso-duplicar", i18n::DUPLICAR.get(idioma), true, cx, |este, _, cx| {
                            este.sumar(cx, Editor::duplicar)
                        }))
                        .child(self.accion(p, "teso-quitar", i18n::QUITAR.get(idioma), true, cx, |este, _, cx| {
                            este.editar(cx, Editor::quitar)
                        })),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(15.))
                        .text_color(rgb(p.ink_muted))
                        .child(i18n::AYUDA_TECLAS_ADORNOS.get(idioma)),
                ),
        )
    }

    fn compartir(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        caja(p)
            .child(rotulo(p, i18n::CODIGO_PARA_COMPARTIR.get(idioma)))
            .child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(p.radio(6.)))
                    .bg(rgb(p.surface_2))
                    .text_size(px(12.))
                    .truncate()
                    .child(self.editor.actual().codigo()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(self.accion(p, "teso-copiar", i18n::COPIAR.get(idioma), true, cx, |este, _, cx| {
                        este.copiar(cx)
                    }))
                    .child(self.accion(p, "teso-pegar", i18n::PEGAR.get(idioma), true, cx, |este, _, cx| {
                        este.pegar(cx)
                    })),
            )
    }

    fn lienzo(&self, size: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let vista = Vista::Editor(self.editor.elegido());
        let medida = self.lienzo.clone();
        div()
            .on_children_prepainted(move |hijos, _, _| medida.set(hijos.first().copied()))
            .id("teso-lienzo")
            .flex_shrink_0()
            .when(!self.editor.actual().adornos().is_empty(), |el| {
                el.cursor_grab()
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|este, ev: &MouseDownEvent, _, cx| {
                    este.pulsar_lienzo(ev.position, cx);
                }),
            )
            .child(retrato(self.editor.actual(), vista, size, Some(RANURA_LIENZO)))
    }

    fn editor(&self, p: ThemePalette, area: Size<Pixels>, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let ancho = f32::from(area.width).min(984.) - 24.;
        let alto = f32::from(area.height).min(784.) - 24.;
        let angosto = ancho < 660.;
        // La vista grande cede sitio antes que los controles.
        let lado = if angosto { 200. } else { (alto - 390.).clamp(200., 320.) };
        let (atras, adelante) = (self.editor.puede_deshacer(), self.editor.puede_rehacer());
        let cambiado = self.editor.cambiado();
        let historial = div()
            .flex()
            .gap(px(6.))
            .child(self.accion(p, "teso-deshacer", i18n::DESHACER.get(idioma), atras, cx, |este, _, cx| {
                este.editar(cx, Editor::deshacer)
            }))
            .child(self.accion(p, "teso-rehacer", i18n::REHACER.get(idioma), adelante, cx, |este, _, cx| {
                este.editar(cx, Editor::rehacer)
            }));
        let suerte = div()
            .flex()
            .gap(px(6.))
            .child(self.accion(p, "teso-azar", i18n::AL_AZAR.get(idioma), true, cx, |este, _, cx| {
                este.azar(cx)
            }))
            .child(self.accion(
                p,
                "teso-restablecer",
                i18n::RESTABLECER.get(idioma),
                cambiado,
                cx,
                |este, _, cx| este.editar(cx, Editor::restablecer),
            ));
        let izquierda = columna()
            .id("teso-izquierda")
            .gap(px(8.))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_izquierda)
            .pr(px(14.))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .flex_shrink_0()
                    .child(self.lienzo(lado, cx)),
            )
            .child(historial.flex_shrink_0())
            .child(suerte.flex_shrink_0())
            .children(self.ajustes(p, cx).map(Div::flex_shrink_0))
            .child(self.compartir(p, cx).flex_shrink_0());
        let izquierda = div()
            .relative()
            .flex_shrink_0()
            .w(px(if angosto { 230. } else { 342. }))
            .h_full()
            .child(izquierda)
            .child(scroll_indicator(&self.scroll_izquierda, p.border));
        let pestanas = div().flex().flex_wrap().gap(px(6.)).children(
            Pestana::TODAS.into_iter().enumerate().map(|(i, pestana)| {
                boton(p, ("teso-pestana", i))
                    .when(self.pestana == pestana, |el| marcado(el, p))
                    .child(pestana.nombre(idioma))
                    .on_click(cx.listener(move |este, _, _, cx| {
                        este.pestana = pestana;
                        este.scroll.set_offset(Default::default());
                        cx.notify();
                    }))
            }),
        );
        let derecha = columna()
            .flex_1()
            .h_full()
            .gap(px(12.))
            .child(pestanas)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("teso-opciones")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .pr(px(14.))
                            .child(self.panel(p, cx)),
                    )
                    .child(scroll_indicator(&self.scroll, p.border)),
            );
        let aviso = self.aviso.as_ref().map(|(texto, error)| {
            div()
                .text_color(rgb(if *error { p.danger } else { p.ok }))
                .font_weight(FontWeight::SEMIBOLD)
                .child(if *error {
                    tablero::error_con_mensaje(idioma, texto)
                } else {
                    texto.clone()
                })
        });
        let pie = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w(px(0.)).children(aviso))
            .child(
                boton(p, "teso-cancelar")
                    .px(px(16.))
                    .child(i18n::CANCELAR.get(idioma))
                    .on_click(cx.listener(|este, _, window, cx| este.cerrar(window, cx))),
            )
            .child(
                boton(p, "teso-guardar")
                    .px(px(20.))
                    .bg(rgb(0xD92C54))
                    .border_color(color_alpha(0xFFFFFF, 215))
                    .text_color(rgb(0xFFFFFF))
                    .child(i18n::GUARDAR.get(idioma))
                    .on_click(cx.listener(|este, _, window, cx| este.guardar(window, cx))),
            );
        ventana(p, ancho, alto)
            .child(self.secciones(p, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .gap(px(16.))
                    .child(izquierda)
                    .child(derecha),
            )
            .child(pie)
    }

    /// Todos los animales, mandos y tamaños juntos, para revisarlos de un vistazo.
    fn hoja(&self, p: ThemePalette, area: Size<Pixels>, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.stores.idioma(cx);
        let animales = |vista: Vista, size: f32| {
            ANIMALES
                .iter()
                .map(move |teso| retrato(teso, vista, size, None))
        };
        let mut hoja = columna().gap(px(12.)).child(rotulo(p, i18n::TAB_LISTOS.get(idioma))).child(
            rejilla().children(
                LISTOS
                    .iter()
                    .map(|(_, teso)| retrato(teso, Vista::Busto, 96., None)),
            ),
        );
        for size in [24., 48., 96., 256.] {
            hoja = hoja
                .child(rotulo(p, i18n::animales_a_px(idioma, size as u32)))
                .child(rejilla().children(animales(Vista::Busto, size)));
        }
        for mando in Mando::TODOS {
            hoja = hoja
                .child(rotulo(p, mando.nombre(idioma)))
                .child(rejilla().children(animales(Vista::Mando(mando), 120.)))
                .child(
                    rejilla().items_end().children(
                        [24., 48., 72., 96.]
                            .into_iter()
                            .map(|size| retrato(&LISTOS[0].1, Vista::Mando(mando), size, None)),
                    ),
                );
        }
        hoja = hoja
            .child(rotulo(p, i18n::LOS_OCHO_ASIENTOS.get(idioma)))
            .child(rejilla().children(
                (0..8).map(|i| asiento(i, 72., de_asiento(i, &LISTOS[0].1), Some(Mando::TODOS[i % 6]))),
            ));
        ventana(p, f32::from(area.width) - 24., f32::from(area.height) - 24.)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(titulo(i18n::HOJA_DE_TESOS.get(idioma)))
                    .child(
                        boton(p, "teso-hoja-cerrar")
                            .mr(px(140.))
                            .child(line_icon(r#"<path d="M5 5l14 14M5 19L19 5"/>"#, p.ink, 14))
                            .child(i18n::CERRAR.get(idioma))
                            .on_click(cx.listener(|este, _, window, cx| este.cerrar(window, cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("teso-hoja")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(hoja),
                    )
                    .child(scroll_indicator(&self.scroll, p.border)),
            )
    }
}

fn en_barra(medida: &Medida, punto: Point<Pixels>, (min, max): (i16, i16)) -> Option<i16> {
    let b = medida.get()?;
    let parte = f32::from(punto.x - b.origin.x) / f32::from(b.size.width).max(1.);
    let valor = f32::from(min) + parte.clamp(0., 1.) * f32::from(max - min);
    Some(valor.round() as i16)
}

fn columna() -> Div {
    div().flex().flex_col().min_w(px(0.))
}

fn rejilla() -> Div {
    div().flex().flex_wrap().gap(px(8.))
}

fn rotulo(p: ThemePalette, texto: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(p.ink_muted))
        .child(texto.into())
}

fn titulo(texto: &'static str) -> Div {
    div()
        .text_size(px(20.))
        .font_weight(FontWeight::BOLD)
        .child(texto)
}

fn caja(p: ThemePalette) -> Div {
    columna()
        .gap(px(8.))
        .p(px(10.))
        .rounded(px(p.radio(10.)))
        .border_1()
        .border_color(rgb(p.border))
}

fn boton(p: ThemePalette, id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .sofa()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(super::sofa::zona(32.)))
        .px(px(10.))
        .rounded(px(p.radio(6.)))
        .border_1()
        .border_color(rgb(p.border))
        .bg(rgb(p.surface))
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .hover(move |s| s.border_color(rgb(p.ink_muted)))
        .focus_visible(move |s| s.border_color(rgb(p.warn)))
}

fn marcado(el: Stateful<Div>, p: ThemePalette) -> Stateful<Div> {
    el.border_color(rgb(p.accent))
        .bg(color_alpha(p.accent, 46))
        .text_color(rgb(p.accent_text))
}

fn ventana(p: ThemePalette, ancho: f32, alto: f32) -> Stateful<Div> {
    columna()
        .id("teso-ventana")
        .tab_group()
        .w(px(ancho.max(1.)))
        .h(px(alto.max(1.)))
        .gap(px(12.))
        .p(px(18.))
        .rounded(px(p.radio(12.)))
        .border_1()
        .border_color(rgb(p.border))
        .bg(rgb(p.surface))
        .text_color(rgb(p.ink))
        .text_size(px(13.))
        .overflow_hidden()
        .child(super::ambiente::panel(p, p.surface, p.radio(12.)))
}

impl Render for TesoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.modo == Modo::Cerrado {
            return div().absolute().into_any_element();
        }
        if std::mem::take(&mut self.guardado) {
            self.cerrar(window, cx);
            return div().absolute().into_any_element();
        }
        if self.enfocar {
            self.enfocar = false;
            if self.foco_previo.is_none() {
                self.foco_previo = window.focused(cx);
            }
            self.foco.focus(window, cx);
        }
        let dialogo = self.stores.perfiles.read(cx).dialogo.as_ref().map(std::mem::discriminant);
        let encima = (self.nombre.is_some(), dialogo);
        if self.encima != encima {
            // El botón que tenía el foco ya no se dibuja.
            self.encima = encima;
            let foco = if encima.0 { &self.foco_nombre } else { &self.foco };
            foco.focus(window, cx);
            self.scroll_perfiles.set_offset(Default::default());
        }
        let tema = self.stores.theme_atmosphere.read(cx);
        let p = tema.palette();
        let area = window.viewport_size();
        let contenido = match self.modo {
            Modo::Hoja => self.hoja(p, area, cx),
            Modo::Perfiles => self.perfiles(p, area, window, cx),
            _ => self.editor(p, area, cx),
        };
        div()
            .id("teso-fondo")
            .track_focus(&self.foco)
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x06080CE0))
            .child(sofa::only_from_here())
            .on_key_down(cx.listener(Self::tecla))
            .on_mouse_move(cx.listener(|este, ev: &MouseMoveEvent, _, cx| {
                if ev.dragging() {
                    este.mover_mouse(ev.position, cx);
                } else {
                    // Se soltó fuera de la ventana.
                    este.soltar(cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|este, _, _, cx| este.soltar(cx)),
            )
            .child(contenido)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_editor_reaches_every_part_exactly_once() {
        let mut vistas: Vec<usize> = Pestana::TODAS
            .iter()
            .flat_map(|pestana| match pestana {
                Pestana::Partes(_, partes) => partes.iter().map(|p| *p as usize).collect(),
                _ => Vec::new(),
            })
            .collect();
        vistas.sort_unstable();
        // El animal solo se elige si hay más de uno.
        let primera = usize::from(ANIMALES_OFRECIDOS == 1);
        assert_eq!(vistas, (primera..Parte::TODAS.len()).collect::<Vec<_>>());
    }

    #[::core::prelude::v1::test]
    fn the_animal_tab_only_appears_when_there_is_a_choice() {
        assert_eq!(Pestana::orejas(1), Pestana::Partes(i18n::TAB_OREJAS, &[Parte::Orejas]));
        for animales in 2..=5 {
            let pestana = Pestana::orejas(animales);
            assert_eq!(
                pestana,
                Pestana::Partes(i18n::TAB_ANIMAL, &[Parte::Especie, Parte::Orejas])
            );
        }
        assert_eq!(Pestana::TODAS[1], Pestana::orejas(ANIMALES_OFRECIDOS));
    }

    #[::core::prelude::v1::test]
    fn sliders_cover_their_whole_range() {
        let medida = Medida::default();
        assert_eq!(en_barra(&medida, point(px(5.), px(0.)), RANGO_GIRO), None);
        medida.set(Some(Bounds::new(
            point(px(100.), px(0.)),
            size(px(200.), px(8.)),
        )));
        for (x, valor) in [(0., -180), (100., -180), (200., 0), (300., 180), (900., 180)] {
            let punto = point(px(x), px(3.));
            assert_eq!(en_barra(&medida, punto, RANGO_GIRO), Some(valor));
        }
    }
}
