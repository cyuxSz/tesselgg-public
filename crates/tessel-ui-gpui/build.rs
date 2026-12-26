fn main() {
    println!("cargo:rerun-if-changed=tesselgg.rc");
    println!("cargo:rerun-if-changed=assets/tesselgg.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // GPUI usa el recurso 1 como ícono de la ventana; el Explorador lo usa para el ejecutable.
        embed_resource::compile("tesselgg.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("no se pudo incrustar el ícono de TesselGG");
    }
}
