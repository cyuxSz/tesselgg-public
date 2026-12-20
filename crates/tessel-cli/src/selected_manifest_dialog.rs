#![forbid(unsafe_code)]
//! Explicit, read-only native file dialog for inspecting a single Steam `.acf` manifest.
//! Separated from global library scanning, login, networking, installation, or game launch.

use crate::selected_manifest_path::inspect_optional_steam_path;
use rfd::{FileDialog, MessageDialog, MessageLevel};
use tessel_core::selected_steam::SelectedManifestOutcome;

pub fn pick_and_inspect() -> SelectedManifestOutcome {
    let choice = FileDialog::new()
        .set_title("TesselGG · Elige un manifiesto Steam (.acf) para leerlo")
        .add_filter("Manifiesto Steam (.acf)", &["acf"])
        .pick_file();
    inspect_optional_steam_path(choice.as_deref())
}

pub fn run_standalone_dialog() -> Result<(), String> {
    match pick_and_inspect() {
        SelectedManifestOutcome::Cancelled => Ok(()),
        SelectedManifestOutcome::Selected(game) => {
            let desc = format!(
                "{}\nID de Steam: {}\nEstado: {}\n\nLeído únicamente del manifiesto seleccionado. No se escaneó tu biblioteca ni se inició el juego.",
                game.title,
                game.app_id,
                game.install_state.label()
            );
            let _ = MessageDialog::new()
                .set_title("TesselGG · Comprobación de manifiesto Steam")
                .set_description(desc)
                .set_level(MessageLevel::Info)
                .show();
            Ok(())
        }
        SelectedManifestOutcome::Rejected { message, .. } => {
            let _ = MessageDialog::new()
                .set_title("TesselGG · Manifiesto no válido")
                .set_description(&message)
                .set_level(MessageLevel::Warning)
                .show();
            Err(message)
        }
    }
}
