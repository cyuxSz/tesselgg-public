use std::{fs, path::Path};

use super::*;

fn monitor(id: &str, x: i32, y: i32, w: i32, h: i32) -> Monitor {
    Monitor { id: id.to_owned(), x, y, w, h, primary: x == 0 && y == 0 }
}

fn one() -> Vec<Monitor> {
    vec![monitor("A", 0, 0, 1920, 1080)]
}

/// Uno vertical a la izquierda, con coordenadas negativas, el principal y uno arriba a la derecha.
fn three() -> Vec<Monitor> {
    vec![
        monitor("V", -1080, -420, 1080, 1920),
        monitor("A", 0, 0, 2560, 1440),
        monitor("B", 2560, -300, 1366, 768),
    ]
}

/// Cada jugador una vez, nada por debajo del mínimo, y cada monitor usado cubierto justo una vez,
/// tanto en partes como en píxeles.
fn check(layout: &Layout, players: u8) {
    let zones = layout.zones();
    let mut seen: Vec<u8> = zones.iter().map(|zone| zone.player).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..players).collect::<Vec<_>>());
    assert_eq!(layout.players(), players);
    let pixels = layout.desktop_zones();
    for (i, monitor) in layout.monitors().enumerate() {
        let own: Vec<_> = zones.iter().filter(|zone| zone.monitor == i).collect();
        if own.is_empty() {
            continue;
        }
        let parts: Vec<Rect> = own.iter().map(|zone| zone.rect).collect();
        assert!(parts.iter().all(|r| r.w >= MIN_ZONE && r.h >= MIN_ZONE), "{parts:?}");
        covers(Rect::FULL, &parts);
        let is_own = |player: &u8| own.iter().any(|zone| zone.player == *player);
        let real: Vec<Rect> = pixels.iter().filter(|(p, _)| is_own(p)).map(|(_, r)| *r).collect();
        covers(Rect { x: monitor.x, y: monitor.y, w: monitor.w, h: monitor.h }, &real);
    }
}

/// Todas dentro, sin tocarse, y sumando la superficie exacta: entonces no hay huecos.
fn covers(whole: Rect, parts: &[Rect]) {
    assert_eq!(parts.iter().map(|r| r.area()).sum::<i64>(), whole.area(), "{parts:?}");
    for (i, a) in parts.iter().enumerate() {
        assert!(a.w > 0 && a.h > 0 && a.x >= whole.x && a.y >= whole.y);
        assert!(a.x + a.w <= whole.x + whole.w && a.y + a.h <= whole.y + whole.h);
        for b in &parts[..i] {
            let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
            assert!(apart, "{a:?} {b:?}");
        }
    }
}

fn rects(layout: &Layout) -> Vec<(i32, i32, i32, i32)> {
    let mut zones = layout.zones();
    zones.sort_by_key(|zone| zone.player);
    zones.iter().map(|zone| (zone.rect.x, zone.rect.y, zone.rect.w, zone.rect.h)).collect()
}

#[test]
fn everyone_starts_with_the_same_share() {
    for shape in [(1920, 1080), (1080, 1920), (3440, 1440), (1366, 768), (1, 1)] {
        for players in 1..=MAX_PLAYERS {
            let layout = Layout::equal(&[monitor("A", -5, -7, shape.0, shape.1)], players).unwrap();
            if shape != (1, 1) {
                check(&layout, players);
            }
            let share = Rect::FULL.area() / i64::from(players);
            for zone in layout.zones() {
                assert_eq!(zone.rect.area(), share, "{players} en {shape:?}");
            }
        }
    }
    let half = FULL / 2;
    // Dos van lado a lado; en uno vertical, uno sobre otro.
    let wide = Layout::equal(&one(), 2).unwrap();
    assert_eq!(rects(&wide), [(0, 0, half, FULL), (half, 0, half, FULL)]);
    let tall = Layout::equal(&[monitor("V", 0, 0, 1080, 1920)], 2).unwrap();
    assert_eq!(rects(&tall), [(0, 0, FULL, half), (0, half, FULL, half)]);
    let four = Layout::equal(&one(), 4).unwrap();
    assert_eq!(
        rects(&four),
        [(0, 0, half, half), (half, 0, half, half), (0, half, half, half), (half, half, half, half)]
    );
}

#[test]
fn a_layout_needs_a_monitor_and_players_that_fit() {
    assert_eq!(Layout::equal(&[], 2), None);
    assert_eq!(Layout::equal(&[monitor("A", 0, 0, 0, 1080)], 2), None);
    assert_eq!(Layout::equal(&[monitor("A", i32::MAX, 0, 1920, 1080)], 2), None);
    assert_eq!(Layout::equal(&one(), 0), None);
    assert_eq!(Layout::equal(&one(), MAX_PLAYERS + 1), None);
}

#[test]
fn pixels_follow_the_place_of_each_monitor() {
    let mut layout = Layout::equal(&three(), 3).unwrap();
    assert!(layout.apply(Template::PerMonitor, 0));
    check(&layout, 3);
    let mut pixels = layout.desktop_zones();
    pixels.sort_by_key(|(player, _)| *player);
    // El principal primero y después de izquierda a derecha.
    let rects = [
        Rect { x: 0, y: 0, w: 2560, h: 1440 },
        Rect { x: -1080, y: -420, w: 1080, h: 1920 },
        Rect { x: 2560, y: -300, w: 1366, h: 768 },
    ];
    assert_eq!(pixels, [(0, rects[0]), (1, rects[1]), (2, rects[2])]);
}

#[test]
fn every_template_is_valid_for_any_number_of_players() {
    for monitors in [one(), three()] {
        for players in 1..=MAX_PLAYERS {
            for template in Template::ALL {
                for target in 0..monitors.len() {
                    let mut layout = Layout::equal(&monitors, players).unwrap();
                    let offered = layout.offers(template);
                    assert_eq!(layout.apply(template, target), offered);
                    check(&layout, players);
                    if offered && template != Template::PerMonitor {
                        assert!(layout.zones().iter().all(|zone| zone.monitor == target));
                    }
                }
            }
        }
    }
    let mut layout = Layout::equal(&one(), 3).unwrap();
    assert!(!layout.offers(Template::PerMonitor) && !layout.apply(Template::Grid, 1));
    layout.apply(Template::Rows, 0);
    assert!(layout.zones().iter().all(|zone| zone.rect.w == FULL));
    layout.apply(Template::OneBig, 0);
    let (big, third) = (FULL / 3 * 2, FULL / 3);
    assert_eq!(
        rects(&layout),
        [(0, 0, big, FULL), (big, 0, third, FULL / 2), (big, FULL / 2, third, FULL / 2)]
    );
    // Con menos monitores que jugadores se reparten por igual.
    let mut layout = Layout::equal(&three(), 8).unwrap();
    layout.apply(Template::PerMonitor, 0);
    let in_monitor = |i| layout.zones().iter().filter(|zone| zone.monitor == i).count();
    assert_eq!([in_monitor(0), in_monitor(1), in_monitor(2)], [3, 3, 2]);
}

#[test]
fn a_border_moves_both_neighbors_and_stops_at_the_minimum() {
    let mut layout = Layout::equal(&one(), 3).unwrap();
    layout.apply(Template::OneBig, 0);
    let borders = layout.borders();
    assert_eq!(borders.len(), 2);
    let long = borders.iter().find(|border| border.axis == Axis::X).unwrap();
    assert_eq!(long.line, Rect { x: FULL / 3 * 2, y: 0, w: 0, h: FULL });
    assert!(layout.move_border(&long.id, 4321));
    check(&layout, 3);
    let zones = rects(&layout);
    assert_eq!((zones[0].2, zones[1].0, zones[2].0), (4321, 4321, 4321));
    assert_eq!(layout.border(&long.id).unwrap().place(), 4321);
    assert!(!layout.move_border(&long.id, 4321));
    for (far, stop) in [(i32::MIN, MIN_ZONE), (i32::MAX, FULL - MIN_ZONE)] {
        layout.move_border(&long.id, far);
        assert_eq!(layout.border(&long.id).unwrap().place(), stop);
        check(&layout, 3);
    }
    // Detrás de ese borde hay ahora dos columnas en la fila de arriba: se detiene antes, para que
    // quepan las dos.
    let mut layout = Layout::equal(&one(), 4).unwrap();
    layout.apply(Template::OneBig, 0);
    assert!(layout.place_beside(3, 1, Side::Right));
    let long = layout.borders().into_iter().find(|border| border.line.h == FULL).unwrap().id;
    layout.move_border(&long, i32::MAX);
    assert_eq!(layout.border(&long).unwrap().place(), FULL - MIN_ZONE * 2);
    check(&layout, 4);
    let mut gone = long;
    gone.monitor = 9;
    assert!(!layout.move_border(&gone, 5) && layout.guides(&gone).is_empty());
}

#[test]
fn players_trade_places_and_change_monitor() {
    let mut layout = Layout::equal(&three(), 4).unwrap();
    let before = rects(&layout);
    assert!(layout.swap(0, 3) && !layout.swap(1, 1) && !layout.swap(0, 7));
    assert_eq!(rects(&layout), [before[3], before[1], before[2], before[0]]);
    // A uno vacío: lo ocupa entero, y los que quedan llenan el hueco.
    assert!(layout.move_to_monitor(0, 0));
    check(&layout, 4);
    assert_eq!((layout.monitor_of(0), rects(&layout)[0]), (Some(0), (0, 0, FULL, FULL)));
    // Comparte el vertical: uno sobre otro.
    assert!(layout.move_to_monitor(1, 0));
    check(&layout, 4);
    assert_eq!(rects(&layout)[..2], [(0, 0, FULL, FULL / 2), (0, FULL / 2, FULL, FULL / 2)]);
    // Entre monitores también se intercambian.
    assert!(layout.swap(0, 2) && layout.monitor_of(0) == Some(1) && layout.monitor_of(2) == Some(0));
    assert!(!layout.move_to_monitor(0, 1) && !layout.move_to_monitor(0, 9) && !layout.move_to_monitor(9, 0));
    // Todos caben en el que sea, de uno en uno.
    for target in 0..3 {
        let mut layout = Layout::equal(&three(), 8).unwrap();
        layout.apply(Template::PerMonitor, 0);
        for player in 0..8 {
            layout.move_to_monitor(player, target);
            check(&layout, 8);
        }
        assert!(layout.zones().iter().all(|zone| zone.monitor == target));
    }
}

#[test]
fn placing_beside_someone_halves_their_zone() {
    let mut layout = Layout::equal(&one(), 3).unwrap();
    assert!(layout.place_beside(2, 0, Side::Left));
    // Queda en la misma fila, así que sus bordes siguen siendo de un solo corte.
    let half = FULL / 4;
    assert_eq!(rects(&layout), [(half, 0, half, FULL), (half * 2, 0, half * 2, FULL), (0, 0, half, FULL)]);
    assert_eq!(layout.borders().len(), 2);
    assert!(!layout.place_beside(1, 1, Side::Left));
    let mut layout = Layout::equal(&one(), 3).unwrap();
    assert!(layout.place_beside(0, 2, Side::Top));
    assert_eq!(rects(&layout)[1], (0, 0, FULL / 2, FULL));
    // Donde no cabe no cambia nada.
    let mut layout = Layout::equal(&one(), 8).unwrap();
    layout.apply(Template::Columns, 0);
    let before = layout.clone();
    assert!(!layout.place_beside(0, 7, Side::Right) && layout == before);
    assert!(layout.place_beside(0, 7, Side::Top));
    check(&layout, 8);
}

#[test]
fn dragging_snaps_and_is_undone_at_once() {
    let mut editor = LayoutEditor::new(Layout::equal(&one(), 2).unwrap());
    let id = editor.layout().borders()[0].id.clone();
    let guides = [2520, 3360, 5040, 6720, 7560];
    assert_eq!(editor.layout().guides(&id), guides);
    for place in [4000, 1234, 3300] {
        editor.drag_border(&id, place, true).unwrap();
    }
    let drag = editor.drag_border(&id, 3400, true).unwrap();
    assert_eq!(drag, Drag { axis: Axis::X, place: 3360, guide: Some(3360) });
    let drag = editor.drag_border(&id, 3400, false).unwrap();
    assert_eq!((drag.place, drag.guide), (3400, None));
    assert!(editor.is_dragging() && !editor.can_undo());
    assert!(editor.end_drag() && !editor.end_drag() && editor.changed());
    assert!(editor.undo() && !editor.changed() && !editor.can_undo());
    assert!(editor.redo() && editor.layout().borders()[0].place() == 3400);
    // Cancelar, o volver al principio, no deja rastro.
    editor.drag_border(&id, 9999, true);
    assert!(editor.cancel_drag() && editor.layout().borders()[0].place() == 3400);
    editor.drag_border(&id, 8000, false);
    editor.drag_border(&id, 3400, false);
    assert!(!editor.end_drag());
    assert!(editor.undo() && !editor.can_undo());
}

#[test]
fn everything_can_be_done_without_a_mouse() {
    let mut editor = LayoutEditor::new(Layout::equal(&three(), 2).unwrap());
    let id = editor.layout().borders()[0].id.clone();
    let place = |editor: &LayoutEditor| editor.layout().border(&id).unwrap().place();
    assert!(editor.border_to_guide(&id, true) && place(&editor) == 6720);
    assert!(editor.border_to_guide(&id, true) && place(&editor) == 7560);
    assert!(!editor.border_to_guide(&id, true));
    assert!(editor.nudge_border(&id, -100) && place(&editor) == 7460);
    assert!(editor.border_to_guide(&id, false) && place(&editor) == 6720);
    assert!(editor.nudge_border(&id, i32::MAX) && place(&editor) == FULL - MIN_ZONE);
    assert!(!editor.nudge_border(&id, 1));
    assert!(editor.swap(0, 1) && editor.move_to_monitor(1, 2) && editor.place_beside(0, 1, Side::Top));
    assert!(editor.apply(Template::Rows, 0));
    // Restablecer también se deshace, y repetirlo no cuenta.
    let before = editor.layout().clone();
    assert!(editor.reset() && !editor.reset());
    assert_eq!(*editor.layout(), Layout::equal(&three(), 2).unwrap());
    assert!(!editor.changed() && editor.undo() && *editor.layout() == before);
    // Un cambio nuevo olvida lo deshecho.
    assert!(editor.can_redo() && editor.swap(0, 1) && !editor.can_redo());
    // Guardado, ya no hay cambios pendientes.
    editor.mark_saved(editor.layout().clone());
    assert!(!editor.changed());
    while editor.undo() {}
    assert_eq!(*editor.layout(), Layout::equal(&three(), 2).unwrap());
}

/// Muchos cambios seguidos, cualquiera, y al final de cada uno el acomodo sigue siendo válido.
#[test]
fn no_sequence_of_changes_breaks_the_layout() {
    use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
    let mut rng = StdRng::seed_from_u64(7);
    let sides = [Side::Left, Side::Right, Side::Top, Side::Bottom];
    for players in 2..=MAX_PLAYERS {
        let mut editor = LayoutEditor::new(Layout::equal(&three(), players).unwrap());
        for step in 0..400 {
            let (a, b) = (rng.gen_range(0..players), rng.gen_range(0..players));
            let borders = editor.layout().borders();
            match (rng.gen_range(0..12), borders.choose(&mut rng)) {
                (0..=4, Some(border)) => {
                    editor.drag_border(&border.id, rng.gen_range(-500..FULL + 500), step % 2 == 0);
                    editor.end_drag();
                }
                (5..=7, _) => drop(editor.place_beside(a, b, sides[rng.gen_range(0..4)])),
                (8, _) => drop(editor.move_to_monitor(a, rng.gen_range(0..3))),
                (9, _) => drop(editor.swap(a, b)),
                (10, _) => drop(editor.undo()),
                _ if step % 7 == 0 => {
                    editor.apply(Template::ALL[rng.gen_range(0..5)], rng.gen_range(0..3));
                }
                _ => {}
            }
            check(editor.layout(), players);
            // Lo que se puede hacer se puede guardar y volver a leer.
            let text = toml::to_string_pretty(editor.layout()).unwrap();
            assert_eq!(toml::from_str::<Layout>(&text).unwrap(), *editor.layout());
        }
    }
}

#[test]
fn a_layout_adapts_to_the_monitors_there_are() {
    let mut layout = Layout::equal(&three(), 4).unwrap();
    layout.apply(Template::PerMonitor, 0);
    let id = layout.borders()[0].id.clone();
    layout.move_border(&id, 3000);
    // En otro orden, en otro sitio o con uno más, nadie se mueve de su pantalla.
    let mut moved = three();
    moved.reverse();
    moved[1].x = 77;
    assert!(layout.is_for(&moved));
    moved.push(monitor("C", 9000, 0, 800, 600));
    assert!(!layout.is_for(&moved));
    let (same, changed) = layout.adapted_to(&moved).unwrap();
    assert!(!changed);
    check(&same, 4);
    let find = |layout: &Layout, player| {
        let zone = layout.zones().into_iter().find(|zone| zone.player == player).unwrap();
        (layout.monitors().nth(zone.monitor).unwrap().id.clone(), zone.rect)
    };
    for player in 0..4 {
        assert_eq!(find(&same, player), find(&layout, player));
    }
    // Falta uno: los suyos van al más vacío y los demás se quedan.
    let (fewer, changed) = layout.adapted_to(&three()[1..]).unwrap();
    assert!(changed);
    check(&fewer, 4);
    for player in [0, 1] {
        assert_eq!(find(&fewer, player), find(&layout, player));
    }
    assert_eq!((find(&fewer, 2).0, find(&fewer, 3).0), ("B".to_owned(), "B".to_owned()));
    // Solo queda otro que no se parece a ninguno.
    let (other, changed) = layout.adapted_to(&[monitor("Z", 0, 0, 800, 600)]).unwrap();
    assert!(changed);
    check(&other, 4);
    // Con otra resolución conserva las proporciones; girado, lo de lado a lado pasa a arriba y abajo.
    let mut pair = Layout::equal(&one(), 2).unwrap();
    let id = pair.borders()[0].id.clone();
    pair.move_border(&id, 3000);
    let (small, changed) = pair.adapted_to(&[monitor("A", 0, 0, 1280, 720)]).unwrap();
    assert!(changed && rects(&small) == rects(&pair));
    let (turned, _) = pair.adapted_to(&[monitor("A", 0, 0, 1080, 1920)]).unwrap();
    assert_eq!(rects(&turned), [(0, 0, FULL, 3000), (0, 3000, FULL, FULL - 3000)]);
    // El sistema les cambió el nombre: se reconocen por el tamaño.
    let (renamed, changed) = pair.adapted_to(&[monitor("Q", 0, 0, 1920, 1080)]).unwrap();
    assert!(!changed && rects(&renamed) == rects(&pair));
    assert_eq!(pair.adapted_to(&[]), None);
}

fn shaped(monitors: &[Monitor], players: u8, template: Template) -> Layout {
    let mut layout = Layout::equal(monitors, players).unwrap();
    assert!(layout.apply(template, 0));
    layout
}

#[test]
fn layouts_are_kept_for_each_game_and_number_of_players() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("datos");
    let (mut store, warning) = SplitLayouts::open(Some(&data));
    // Abrir no escribe nada.
    assert!(warning.is_none() && !data.exists());
    let fresh = store.layout_for("uno", 2, &one()).unwrap();
    assert_eq!((fresh.origin, fresh.layout), (Origin::Default, Layout::equal(&one(), 2).unwrap()));
    let rows = shaped(&one(), 2, Template::Rows);
    let big = shaped(&one(), 3, Template::OneBig);
    store.save("uno", &rows).unwrap();
    store.save("uno", &big).unwrap();
    for store in [store, SplitLayouts::open(Some(&data)).0] {
        let saved = |layout: &Layout| Some(Fitted { layout: layout.clone(), origin: Origin::Saved });
        assert_eq!(store.layout_for("uno", 2, &one()), saved(&rows));
        assert_eq!(store.layout_for("uno", 3, &one()), saved(&big));
        assert_eq!(store.layout_for("uno", 4, &one()).unwrap().origin, Origin::Default);
        assert_eq!(store.layout_for("dos", 2, &one()).unwrap().origin, Origin::Default);
        assert_eq!(store.layout_for("uno", 2, &[]), None);
    }
}

#[test]
fn the_saved_layout_returns_with_its_monitors() {
    let dir = tempfile::tempdir().unwrap();
    let (mut store, _) = SplitLayouts::open(Some(dir.path()));
    let original = shaped(&three(), 3, Template::PerMonitor);
    store.save("uno", &original).unwrap();
    let alone = store.layout_for("uno", 3, &one()).unwrap();
    assert_eq!(alone.origin, Origin::Adapted);
    check(&alone.layout, 3);
    let returned = |store: &SplitLayouts| store.layout_for("uno", 3, &three()).unwrap();
    assert_eq!(returned(&store), Fitted { layout: original.clone(), origin: Origin::Saved });
    // Tampoco se pierde al guardar otro para el monitor que quedaba.
    let rows = shaped(&one(), 3, Template::Rows);
    store.save("uno", &rows).unwrap();
    assert_eq!(returned(&store).layout, original);
    assert_eq!(store.layout_for("uno", 3, &one()).unwrap().layout, rows);
    // Solo se recuerdan los últimos, y solo de ese juego.
    store.save("dos", &rows).unwrap();
    for i in 0..16 {
        let other = [monitor("A", 0, 0, 800 + i, 600)];
        store.save("uno", &shaped(&other, 3, Template::Rows)).unwrap();
    }
    assert_eq!(returned(&store).origin, Origin::Adapted);
    assert_eq!(store.layout_for("dos", 3, &one()).unwrap().origin, Origin::Saved);
}

#[test]
fn two_windows_keep_what_each_other_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = SplitLayouts::open(Some(dir.path())).0;
    let mut second = SplitLayouts::open(Some(dir.path())).0;
    let rows = shaped(&one(), 2, Template::Rows);
    first.save("uno", &rows).unwrap();
    second.save("dos", &rows).unwrap();
    let again = SplitLayouts::open(Some(dir.path())).0;
    for game in ["uno", "dos"] {
        assert_eq!(again.layout_for(game, 2, &one()).unwrap().origin, Origin::Saved);
    }
}

fn aside(dir: &Path) -> Vec<Vec<u8>> {
    let files = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path());
    let damaged = files.filter(|path| path.to_string_lossy().contains("danado"));
    damaged.map(|path| fs::read(path).unwrap()).collect()
}

#[test]
fn a_damaged_file_is_set_aside_and_never_stops_the_app() {
    let good = {
        let dir = tempfile::tempdir().unwrap();
        SplitLayouts::open(Some(dir.path())).0.save("uno", &shaped(&one(), 2, Template::Columns)).unwrap();
        fs::read_to_string(dir.path().join("split_layouts.toml")).unwrap()
    };
    let swap = |from: &str, to: &str| {
        assert!(good.contains(from), "{good}");
        good.replacen(from, to, 1).into_bytes()
    };
    let half = "size = 5040000";
    let bad = [
        b"\xff\x00".to_vec(),
        good.as_bytes()[..good.len() / 2].to_vec(),
        // Se entiende, pero no es un acomodo: no suma, un corte vacío, enorme o mínimo, un jugador
        // repetido o que no existe, y un monitor sin tamaño.
        swap(half, "size = 5040001"),
        swap(half, "size = 0"),
        swap(half, "size = -9223372036854775808"),
        good.replacen(half, "size = 1", 1).replacen(half, "size = 10079999", 1).into_bytes(),
        swap("zone = 1", "zone = 0"),
        swap("zone = 1", "zone = 200"),
        swap("w = 1920", "w = 0"),
    ];
    for bad in bad {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("split_layouts.toml");
        fs::write(&file, &bad).unwrap();
        let (mut store, warning) = SplitLayouts::open(Some(dir.path()));
        assert!(warning.is_some(), "{}", String::from_utf8_lossy(&bad));
        assert!(aside(dir.path()) == std::slice::from_ref(&bad));
        assert_eq!(store.layout_for("uno", 2, &one()).unwrap().origin, Origin::Default);
        let rows = shaped(&one(), 2, Template::Rows);
        assert_eq!(store.save("uno", &rows).unwrap(), None);
        // Se daña con la app abierta: se aparta y se avisa al guardar.
        fs::write(&file, &bad).unwrap();
        assert!(store.save("uno", &rows).unwrap().is_some());
        assert_eq!(aside(dir.path()).len(), 2);
        assert_eq!(SplitLayouts::open(Some(dir.path())).0.layout_for("uno", 2, &one()).unwrap().layout, rows);
    }
}

#[test]
fn one_damaged_layout_does_not_take_the_others_with_it() {
    let rows = shaped(&one(), 2, Template::Rows);
    let columns = shaped(&one(), 2, Template::Columns);
    let good = {
        let dir = tempfile::tempdir().unwrap();
        let mut store = SplitLayouts::open(Some(dir.path())).0;
        store.save("dos", &rows).unwrap();
        store.save("uno", &columns).unwrap();
        fs::read_to_string(dir.path().join("split_layouts.toml")).unwrap()
    };
    // El último guardado va primero: lo que se daña es de «uno».
    assert!(good.find("\"uno\"") < good.find("\"dos\""), "{good}");
    let swap = |from: &str, to: &str| {
        assert!(good.contains(from), "{good}");
        good.replacen(from, to, 1)
    };
    let bad = [
        // No suma, un jugador que no existe, un monitor sin tamaño y un juego que no es un nombre.
        swap("size = 5040000", "size = 5040001"),
        swap("zone = 1", "zone = 200"),
        swap("w = 1920", "w = 0"),
        swap("\"uno\"", "7"),
        // De antes de que el archivo llevara su número.
        swap("w = 1920", "w = 0").replacen("format = 1", "", 1),
    ];
    for bad in bad {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("split_layouts.toml");
        let kept = |store: &SplitLayouts| {
            let saved = Fitted { layout: rows.clone(), origin: Origin::Saved };
            assert_eq!(store.layout_for("dos", 2, &one()), Some(saved), "{bad}");
        };
        fs::write(&file, &bad).unwrap();
        let (store, warning) = SplitLayouts::open(Some(dir.path()));
        kept(&store);
        assert_eq!(store.layout_for("uno", 2, &one()).unwrap().origin, Origin::Default);
        // El original se conserva entero, y se dice una sola vez.
        assert!(warning.is_some());
        assert!(aside(dir.path()) == [bad.clone().into_bytes()]);
        let (mut store, warning) = SplitLayouts::open(Some(dir.path()));
        assert_eq!(warning, None);
        kept(&store);
        assert_eq!(store.save("uno", &columns).unwrap(), None);
        // Se daña con la app abierta: guardar otro tampoco se lleva los buenos.
        fs::write(&file, &bad).unwrap();
        assert!(store.save("tres", &columns).unwrap().is_some());
        assert_eq!(aside(dir.path()).len(), 2);
        for store in [store, SplitLayouts::open(Some(dir.path())).0] {
            kept(&store);
            assert_eq!(store.layout_for("tres", 2, &one()).unwrap().origin, Origin::Saved);
        }
    }
}

#[test]
fn a_file_from_a_newer_version_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("split_layouts.toml");
    let rows = shaped(&one(), 2, Template::Rows);
    SplitLayouts::open(Some(dir.path())).0.save("uno", &rows).unwrap();
    let ours = fs::read_to_string(&file).unwrap();
    assert!(ours.contains("format = 1"));
    // Uno que aún se entendería y otro que ya no.
    for newer in [ours.replace("format = 1", "format = 2"), "format = 2\nentries = 3\n".to_owned()] {
        fs::write(&file, &newer).unwrap();
        let (mut store, warning) = SplitLayouts::open(Some(dir.path()));
        assert!(warning.unwrap().contains("más nueva"));
        assert!(store.save("uno", &rows).is_err());
        assert!(aside(dir.path()).is_empty());
        assert_eq!(fs::read_to_string(&file).unwrap(), newer);
    }
    // Sin número es de antes de tenerlo: se lee igual.
    fs::write(&file, ours.replace("format = 1", "")).unwrap();
    let (store, warning) = SplitLayouts::open(Some(dir.path()));
    assert_eq!(warning, None);
    assert_eq!(store.layout_for("uno", 2, &one()).unwrap().origin, Origin::Saved);
}

#[test]
fn what_cannot_be_saved_is_an_error() {
    let rows = shaped(&one(), 2, Template::Rows);
    let (mut session, warning) = SplitLayouts::open(None);
    assert!(warning.is_none() && session.save("uno", &rows).is_err());
    assert_eq!(session.layout_for("uno", 2, &one()).unwrap().origin, Origin::Default);
    // Una carpeta donde va el archivo: ni se lee ni se pisa, y la app abre.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("split_layouts.toml")).unwrap();
    let (mut store, warning) = SplitLayouts::open(Some(dir.path()));
    assert!(warning.is_some() && store.save("uno", &rows).is_err());
    assert!(dir.path().join("split_layouts.toml").is_dir());
    // Mientras otra ventana lo tiene no se guarda nada.
    let dir = tempfile::tempdir().unwrap();
    let mut store = SplitLayouts::open(Some(dir.path())).0;
    let lock = dir.path().join("split_layouts.lock");
    let turn = crate::safe_store::lock_file(&lock, std::time::Duration::ZERO).unwrap();
    assert!(store.save("uno", &rows).is_err() && !dir.path().join("split_layouts.toml").exists());
    drop(turn);
    store.save("uno", &rows).unwrap();
}
