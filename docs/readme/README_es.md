<div align="center">

<img src="../assets/logo.png" alt="Logo de TesselGG: un gato que guiña el ojo en una carta" width="180" />

# TesselGG

**Un lanzador de juegos para jugar juntos en la misma PC.**

Una sola biblioteca para todos tus juegos. Un asiento, un mando y un pedazo de pantalla para cada quien.

![Estado: en desarrollo](https://img.shields.io/badge/estado-en%20desarrollo-d92c54?style=flat-square&labelColor=1c182b)
![Plataforma: Windows](https://img.shields.io/badge/plataforma-Windows-3e78c9?style=flat-square&labelColor=1c182b)
[![Escrito en Rust](https://img.shields.io/badge/escrito%20en-Rust-f2b632?style=flat-square&labelColor=1c182b&logo=rust&logoColor=white)](../../Cargo.toml)
![Idiomas: inglés y español](https://img.shields.io/badge/app-English%20%2B%20Espa%C3%B1ol-6b5f9e?style=flat-square&labelColor=1c182b)

<sub>[English](../../README.md) · **Español**</sub>

<p>
  <a href="#vista-de-la-app">Vista de la app</a> ·
  <a href="#en-desarrollo">Qué hace</a> ·
  <a href="#cómo-funciona">Cómo funciona</a> ·
  <a href="#pruébalo">Pruébalo</a> ·
  <a href="#qué-hay-hoy-en-main">Qué hay en <code>main</code></a>
</p>

<img src="../assets/banner.png" alt="TesselGG: un gato con una mano de cartas y una dorada al centro, con el eslogan Your games. Your people." width="960" />

</div>

---

## Por qué TesselGG

Jugar en el mismo sillón debería ser fácil. En la práctica abres varios lanzadores, peleas con los mandos y acomodas ventanas a mano.

TesselGG quiere juntar todo eso: eliges un juego, sientas a todos y a jugar.

> [!NOTE]
> La app está en desarrollo y todavía no tiene una versión publicada. Vive en los [pull requests abiertos](https://github.com/cyuxSz/tesselgg-public/pulls). La rama `main` solo tiene una parte del código.

## Vista de la app

<div align="center">
  <img src="../assets/ui-board-es.png" alt="Tablero de TesselGG con un juego elegido, cuatro asientos y la pantalla dividida en cuatro" width="960" />
  <br />
  <sub>Captura real de la versión en desarrollo: un juego en el tablero, cuatro asientos y la pantalla dividida en cuatro. Los juegos son inventados para el ejemplo.</sub>
</div>

## En desarrollo

Esto es lo que ya hace la versión en revisión. Todavía no está en `main`.

- **Una sola biblioteca.** Encuentra tus juegos instalados de Steam, GOG, Epic y Battle.net, y los de las carpetas que elijas.
- **Pantalla dividida.** Abre una copia del juego por jugador y lleva cada ventana a su lugar, sin su barra de título. Las pantallas se acomodan arrastrando, y Ctrl+Shift+F4 cierra todas las copias. Algunos juegos no permiten más de una copia.
- **Un mando por asiento.** Pulsa un botón para sentarte. Hecho para mandos de Xbox, PlayStation y Nintendo.
- **Handlers.** El asistente te ayuda a crear un archivo de configuración para un juego y elegir cuántas personas van a jugar. Puedes revisar los cambios antes de aplicarlos y deshacerlos después.
- **Mods.** Puedes ver los mods instalados que reconoce la app, apagarlos y volver a encenderlos. El cambio se aplica al abrir de nuevo el juego.
- **Sala.** Comparte la ventana del juego y su sonido. Los invitados pueden mirar o jugar con mando o teclado. Si una conexión va lenta, la calidad de la imagen baja y vuelve sola. Para que puedan jugar, la PC que comparte necesita ViGEmBus.
- **Amigos por internet.** Agrega amigos por código, mira quién está en línea e invítalos a la sala. En la misma red de casa también puedes entrar con un código de sala.
- **A tu gusto.** Perfiles de jugador, un gato para cada quien y 14 ambientes que puedes copiar y editar.

<div align="center">
  <img src="../assets/ui-library.png" alt="Biblioteca con los juegos de una carpeta y una colección por tienda" width="470" />
  <img src="../assets/ui-split.png" alt="Acomodar a cuatro jugadores en la pantalla" width="470" />
  <img src="../assets/ui-handlers.png" alt="Un handler que enseña cada cambio antes de aplicarlo" width="470" />
  <img src="../assets/ui-room.png" alt="Una sala en la misma red con dos personas" width="470" />
  <br />
  <sub>La biblioteca, el acomodo de la pantalla, un handler con sus cambios a la vista y una sala con dos personas. Capturas reales de la versión en desarrollo, con la app en inglés.</sub>
</div>

**Falta probar** la pantalla dividida con juegos reales y mandos físicos, y comprobar el sonido y los controles de una partida compartida entre dos PC en redes distintas.

## Cómo funciona

<div align="center">
  <img src="../assets/four-seats.png" alt="Cuatro gatos con mandos y una pantalla dividida en cuatro" width="960" />
</div>

```mermaid
flowchart LR
  A["Tus tiendas y carpetas"] --> B["Biblioteca"]
  B --> C["Eliges un juego"]
  C --> D["Sientas a los jugadores"]
  D --> E["Acomodas las pantallas"]
  E --> F["Una copia por jugador"]
```

TesselGG no incluye, descarga ni revisa juegos. Tú eliges qué agregar, y necesitas tener derecho a usarlo.

**Tus datos.** Los perfiles se quedan en tu PC, en `%APPDATA%\TesselGG` en Windows. En modo portable van en `TesselGG_Data`, junto a la app; se activa con un archivo `tesselgg.portable` o la opción `--portable`. En Unix, los que hubiera en la carpeta temporal de versiones anteriores se copian una sola vez, si solo tu cuenta pudo modificarlos. En Windows, la app avisa de dónde están. El original siempre se conserva.

**Si se cierra por un fallo.** La app escribe qué pasó en la carpeta `fallos`, junto a tus perfiles, y te avisa al volver a abrirla. Guarda los últimos diez, quita las carpetas de tu PC y no envía nada. Tampoco busca versiones nuevas por su cuenta: en Ajustes › Acerca de hay un botón que abre la página de versiones.

## Pruébalo

Todavía no hay instalador. Para compilar la versión en desarrollo en Windows necesitas Git, Rust estable, las MSVC Build Tools y CMake. Usa una carpeta de ruta corta, porque CMake puede fallar con una muy larga.

```powershell
git clone https://github.com/cyuxSz/tesselgg-public C:\tesselgg
cd C:\tesselgg
git fetch origin pull/84/head
git switch --detach FETCH_HEAD
cargo run --release --locked
```

`cargo run` abre la app nueva (`tesselgg.exe`). Para abrir la anterior usa `cargo run -p tessel-cli --bin tesselgg-cli`.

La primera compilación puede tardar cerca de media hora.

## Qué hay hoy en `main`

Una selección del código, para leer. **No compila**, porque todavía faltan algunos módulos y el arranque de la app.

| Carpeta | Contenido |
|---|---|
| `crates/tessel-core` | Perfiles, partidas, biblioteca y ajustes |
| `crates/tessel-handlers` | Lectura de handlers |
| `crates/tessel-input` | Perfiles de mandos |
| `crates/tessel-net` | Amigos y entrada remota |
| `crates/tessel-platform` | Lo que permite cada sistema operativo |
| `crates/tessel-ui` | Piezas de la interfaz |
| `crates/tessel-web-guest` | Una página táctil para invitados |
| `crates/tessel-win32-ffi` | Windows: pantallas, ventanas, sonido y procesos |
| `tools/release-checks` | Comprobaciones para publicar una versión |

## Licencia

TesselGG es software libre con tres capas:

| Parte | Licencia |
|---|---|
| Aplicación y motor: todo lo que no se indique aparte | [GPL-3.0 o posterior](../../LICENSE) |
| `crates/tessel-handlers`, y los temas, handlers y mods de ejemplo que se publiquen | [MIT](../../crates/tessel-handlers/LICENSE-MIT) o [Apache-2.0](../../crates/tessel-handlers/LICENSE-APACHE), a tu elección |
| Nombre, logotipos y el gato del logo | [Reglas de marca](../../TRADEMARKS.md) |

Puedes usar, modificar y redistribuir la aplicación. Si distribuyes una versión modificada, debes ofrecer su código bajo la misma GPL y usar otro nombre y otra imagen. Lo publicado antes de este cambio conserva la licencia con la que salió.

La app incluye la tipografía Chakra Petch, con [licencia SIL OFL 1.1](../../crates/tessel-ui-gpui/assets/fonts/ChakraPetch-OFL.txt).

¿Quieres ayudar? Empieza por la [guía para contribuir](../../CONTRIBUTING.md).
