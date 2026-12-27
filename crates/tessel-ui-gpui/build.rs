/// La versión, en los números que pide Windows.
fn version_macros() -> Vec<String> {
    let part = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}")).expect("Cargo siempre da la versión");
    ["MAJOR", "MINOR", "PATCH"].map(|name| format!("VERSION_{name}={}", part(name))).into()
}

fn main() {
    println!("cargo:rerun-if-changed=tesselgg.rc");
    println!("cargo:rerun-if-changed=assets/tesselgg.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // GPUI usa el recurso 1 como ícono de la ventana; el Explorador lo usa para el ejecutable.
        embed_resource::compile("tesselgg.rc", version_macros())
            .manifest_optional()
            .expect("no se pudo incrustar el ícono de TesselGG");
    }
}
