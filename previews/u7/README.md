# TesselGG · vista previa de la biblioteca

Demo nativa en Rust/egui con una biblioteca de muestra. Los nombres de juegos y tiendas
identifican ejemplos; el tiempo jugado, el estado de instalación, los mandos y
los asientos son ficticios. Las carátulas se dibujan con formas y colores: no
se descargan imágenes ni se consultan cuentas. No es el lanzador completo y
no detecta, instala ni ejecuta juegos.

Desde la raíz del repositorio:

```sh
cargo test --locked --manifest-path previews/u7/Cargo.toml
cargo run --locked --manifest-path previews/u7/Cargo.toml -- --self-test
cargo run --locked --manifest-path previews/u7/Cargo.toml
```

La primera compilación necesita las dependencias de Cargo. La tercera orden abre
una ventana y requiere un entorno gráfico. La prueba `--self-test` dibuja
fotogramas de escritorio y de vista compacta sin abrir una ventana. El proyecto
tiene su propio manifiesto y no compila ni modifica la aplicación principal.
