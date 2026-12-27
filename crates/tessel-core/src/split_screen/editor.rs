//! Los cambios de una edición, con su historial.

use super::{Axis, BorderId, FULL, Layout, Side, Template};

const MAX_HISTORY: usize = 100;
/// A qué distancia de una guía se pega un borde que se arrastra.
const SNAP: i32 = FULL / 60;

/// Cómo quedó un borde mientras se arrastra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drag {
    pub axis: Axis,
    pub place: i32,
    /// La guía a la que se pegó, para dibujarla.
    pub guide: Option<i32>,
}

/// Edita un acomodo sin tocar el guardado. Cada cambio devuelve si se hizo.
#[derive(Clone, Debug)]
pub struct LayoutEditor {
    saved: Layout,
    current: Layout,
    undo: Vec<Layout>,
    redo: Vec<Layout>,
    /// Como estaba al empezar el arrastre: todo él se deshace de una vez.
    dragging: Option<Layout>,
}

impl LayoutEditor {
    pub fn new(layout: Layout) -> Self {
        Self {
            saved: layout.clone(),
            current: layout,
            undo: Vec::new(),
            redo: Vec::new(),
            dragging: None,
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.current
    }

    pub fn changed(&self) -> bool {
        self.current != self.saved
    }

    /// Ese acomodo ya está en disco: desde ahora solo cuenta como cambio lo que se aparte de él.
    pub fn mark_saved(&mut self, layout: Layout) {
        self.saved = layout;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Hace un cambio y lo apunta solo si de verdad cambió algo.
    fn change(&mut self, change: impl FnOnce(&mut Layout) -> bool) -> bool {
        self.end_drag();
        let before = self.current.clone();
        change(&mut self.current) && self.remember(before)
    }

    fn remember(&mut self, before: Layout) -> bool {
        if before == self.current {
            return false;
        }
        if self.undo.len() == MAX_HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
        true
    }

    pub fn undo(&mut self) -> bool {
        self.end_drag();
        let Some(before) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.current, before));
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_drag();
        let Some(after) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.current, after));
        true
    }

    /// «Restablecer»: partes iguales en el monitor principal. También se puede deshacer.
    pub fn reset(&mut self) -> bool {
        self.change(|layout| {
            let monitors: Vec<_> = layout.monitors().cloned().collect();
            let equal = Layout::equal(&monitors, layout.players());
            equal.map(|equal| *layout = equal).is_some()
        })
    }

    pub fn swap(&mut self, a: u8, b: u8) -> bool {
        self.change(|layout| layout.swap(a, b))
    }

    /// Ver [`Layout::move_to_monitor`].
    pub fn move_to_monitor(&mut self, player: u8, monitor: usize) -> bool {
        self.change(|layout| layout.move_to_monitor(player, monitor))
    }

    /// Ver [`Layout::place_beside`].
    pub fn place_beside(&mut self, player: u8, neighbor: u8, side: Side) -> bool {
        self.change(|layout| layout.place_beside(player, neighbor, side))
    }

    /// Ver [`Layout::apply`].
    pub fn apply(&mut self, template: Template, monitor: usize) -> bool {
        self.change(|layout| layout.apply(template, monitor))
    }

    /// El mouse lleva un borde a `place`, en partes de [`FULL`] de su monitor. Con `snap` se pega a la
    /// guía más cercana. El arrastre dura hasta [`Self::end_drag`] o [`Self::cancel_drag`].
    pub fn drag_border(&mut self, id: &BorderId, place: i32, snap: bool) -> Option<Drag> {
        // Siempre desde donde empezó: ir y volver deja todo igual.
        let start = self.dragging.get_or_insert_with(|| self.current.clone());
        let border = start.border(id)?;
        let guides = if snap { start.guides(id) } else { Vec::new() };
        let distance = |guide: &i32| (i64::from(*guide) - i64::from(place)).abs();
        let guide =
            guides.into_iter().min_by_key(distance).filter(|guide| distance(guide) <= SNAP.into());
        self.current = start.clone();
        self.current.move_border(id, guide.unwrap_or(place));
        let place = self.current.border(id)?.place();
        Some(Drag { axis: border.axis, place, guide })
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    /// Suelta el borde donde está.
    pub fn end_drag(&mut self) -> bool {
        self.dragging.take().is_some_and(|before| self.remember(before))
    }

    /// Lo devuelve a donde estaba.
    pub fn cancel_drag(&mut self) -> bool {
        self.dragging.take().map(|before| self.current = before).is_some()
    }

    /// Un paso con el teclado o el mando, sin pegarse a nada.
    pub fn nudge_border(&mut self, id: &BorderId, by: i32) -> bool {
        self.change(|layout| {
            let place = layout.border(id).map(|border| border.place().saturating_add(by));
            place.is_some_and(|place| layout.move_border(id, place))
        })
    }

    /// Salta a la guía siguiente o a la anterior.
    pub fn border_to_guide(&mut self, id: &BorderId, forward: bool) -> bool {
        self.change(|layout| {
            let Some(place) = layout.border(id).map(|border| border.place()) else { return false };
            let guides = layout.guides(id);
            let next = if forward {
                guides.into_iter().find(|&guide| guide > place)
            } else {
                guides.into_iter().rfind(|&guide| guide < place)
            };
            next.is_some_and(|guide| layout.move_border(id, guide))
        })
    }
}
