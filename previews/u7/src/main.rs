#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Opt-in fixture executable; never delegates to the real launcher.
//! cargo run --manifest-path previews/u7/Cargo.toml --locked
#[path = "u7_port/cards.rs"]
mod cards;
#[path = "u7_port/model.rs"]
mod model;
#[path = "u7_port/shell.rs"]
mod shell;
#[path = "u7_port/view.rs"]
mod view;

use eframe::egui;
use model::State;

#[derive(Default)]
struct U7 {
    state: State,
}

impl eframe::App for U7 {
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        view::draw(ui, &mut self.state);
    }
}

// Program acceptance check without desktop, games, device probes, accounts or files.
// It exercises the actual frame path, not a mock UI or an image of the prototype.
fn self_test() -> Result<(), String> {
    for [w, h] in [[1280., 800.], [375., 812.]] {
        let mut state = State::default();
        state.check_invariants()?;
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, h),
            )),
            ..Default::default()
        };
        for _ in 0..2 {
            let mut output = ctx.run_ui(input(), |ui| view::draw(ui, &mut state));
            // No painter in this mode; deliberately acknowledge (discard) the texture upload.
            output.textures_delta.clear();
            let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
            if primitives.is_empty() {
                return Err(format!("No se dibujó la vista {w}×{h}"));
            }
            if !primitives.iter().all(|p| p.clip_rect.is_finite()) {
                return Err(format!("Recorte no finito en {w}×{h}"));
            }
        }
        state.check_invariants()?;
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--self-test" {
        match self_test() {
            Ok(()) => println!("U7_FIXTURE_OK · 1280x800 y 375x812 · sin biblioteca real"),
            Err(e) => {
                eprintln!("U7_FIXTURE_FAIL: {e}");
                std::process::exit(1)
            }
        }
        return Ok(());
    }
    if !args.is_empty() {
        eprintln!("Uso: u7_port_demo [--self-test]. Solo admite datos de demostración.");
        std::process::exit(2);
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("org.tesselgg.u7.fixture")
            .with_inner_size([1280., 800.])
            .with_min_inner_size([340., 440.]),
        renderer: eframe::Renderer::Glow,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "TesselGG · U7 / Biblioteca de muestra",
        opts,
        Box::new(|_| Ok(Box::new(U7::default()))),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_scene_draws_wide_and_compact() {
        super::self_test().unwrap();
    }
}
