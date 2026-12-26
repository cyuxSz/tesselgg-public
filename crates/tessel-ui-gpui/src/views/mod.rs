pub mod ambiente;
pub mod artwork;
pub mod controller_lab;
pub mod filters;
pub mod library;
mod locales;
pub mod modes_modal;
mod optica;
pub mod overlays;
pub mod sections;
pub mod session_dock;
pub mod shell;
mod sofa;
pub mod split_editor;
pub mod store_logo;
pub mod teso;
pub mod theme;
pub mod u7_data;

pub use shell::{MainWindow, bind_keys};
pub(crate) use shell::{EstadoVentana, Lugar, LugarVentana};

fn color_alpha(color: u32, alpha: u8) -> gpui_kit::Rgba {
    gpui_kit::rgba((color << 8) | u32::from(alpha))
}
