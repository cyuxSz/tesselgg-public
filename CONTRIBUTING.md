# Contribuir a TesselGG

Gracias por ayudar. No hace falta mantener una versión aparte: si tu idea le sirve a más gente, queremos que viva aquí.

## Por dónde empezar

- **Errores e ideas:** abre un issue. Para un error, di qué hiciste, qué esperabas y qué pasó.
- **Cambios pequeños:** manda el pull request directamente.
- **Cambios grandes:** abre primero un issue para acordar el camino.
- **Interfaz:** está en `crates/tessel-ui-gpui`. Incluye una captura de antes y después.
- **Handlers:** su formato está en `crates/tessel-handlers`.

## Antes de mandar un pull request

1. Trabaja en una rama de tu copia del repositorio y limita el cambio a un solo tema.
2. Corre las pruebas: `cargo test --workspace`.
3. Explica qué cambia para la persona que usa la aplicación y qué no pudiste probar.

No incluyas contraseñas, datos personales, juegos, portadas ni logotipos de otras empresas. Tampoco aceptamos código para evadir sistemas antitrampas.

## Licencia de tu contribución

- Conservas los derechos de autor de lo que escribes.
- Lo aportas con la licencia de la parte que modificas: GPL-3.0 o posterior para la aplicación, y MIT o Apache-2.0 para `crates/tessel-handlers` y los temas, handlers y mods de ejemplo.
- En tu primer pull request, acepta el [acuerdo de contribución](CLA.md) con un comentario. Permite publicar TesselGG también con otra licencia, por ejemplo en tiendas que no admiten la GPL, y promete que tu aporte seguirá disponible con una licencia libre.
- Firma tus commits con `git commit -s`. Con esa línea declaras que puedes aportar ese trabajo, según el [Developer Certificate of Origin](https://developercertificate.org/).
- El nombre, los logotipos y el gato del logo siguen las [reglas de marca](TRADEMARKS.md).
