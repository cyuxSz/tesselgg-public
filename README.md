# TesselGG

Lanzador nativo en Rust (`eframe` / `egui`) para sesiones de juego cooperativo local, pantalla dividida, gestión segura de perfiles y compatibilidad por asiento en Windows.

## Arquitectura del workspace

| Crate | Responsabilidad |
|---|---|
| `crates/tessel-cli` | Binario de escritorio `tesselgg` (`eframe`/`egui`), diálogo nativo de archivos (`rfd`) y puntos de comprobación CLI. |
| `crates/tessel-core` | Perfiles y respaldo/recuperación transaccional de importaciones ZIP, evaluador de jugabilidad local (`playability`), inventario local, parser de manifiestos Steam `.acf` en solo lectura y utilidades de validación segura. |
| `crates/tessel-ui` | Componentes de interfaz (`tactile_deck`, `seat_dock`, `playability`, `theme`, `cover_cache`, `focus_nav`). |
| `crates/tessel-net` | Consentimiento explícito y revocable para descubrimiento LAN (`lan_consent`), estructuras de amigos/invitaciones y protocolo de entrada. |
| `crates/tessel-win32-ffi` | Frontera nativa de Windows (geometría DPI/monitores, objetos Job, afinidad CPU Sets, validación de unidades locales y utilidades de ventana). |
| `crates/tessel-handlers` | Compatibilidad y carga declarativa de handlers. |
| `crates/tessel-input` | Perfiles y asignación de mandos. |
| `crates/tessel-platform` | Detección de capacidades de plataforma. |
| `crates/tessel-web-guest` | Cliente ligero para invitados web. |

## Seguridad y privacidad por diseño

- **LAN apagada por defecto:** el descubrimiento en red local exige consentimiento explícito por sesión y puede revocarse al instante sin heredarse entre sesiones.
- **Importación transaccional de perfiles:** las importaciones `.tesselprofile`/`.zip` validan límites y rutas antes de extraer, crean respaldo previo y ejecutan recuperación automática al iniciar si una importación previa se interrumpió.
- **Datos del usuario:** los perfiles se guardan en `%APPDATA%\TesselGG`, o en `TesselGG_Data` junto al ejecutable en modo portable (archivo `tesselgg.portable` u opción `--portable`). En Unix, los que hubiera en la carpeta temporal de versiones anteriores se copian una sola vez si solo tu cuenta pudo modificarlos. En Windows no se copian: la aplicación avisa de dónde están. El original siempre se conserva.
- **Lectura explícita de manifiestos Steam:** el selector `.acf` opera únicamente sobre el archivo elegido por el usuario en una unidad local, en modo solo lectura, sin escanear bibliotecas completas ni ejecutar juegos.
- **Sin intervención no autorizada:** el lanzador respeta sistemas anti-cheat detectados y no incluye mecanismos de inyección ni modificación de procesos ajenos.

## Compilación y pruebas en Windows

Requisitos: Rust estable (`x86_64-pc-windows-msvc`) y MSVC Build Tools.

```powershell
# Ejecutar pruebas unitarias y de integración del lanzador
cargo test -p tessel-core -p tessel-net -p tessel-win32-ffi -p tessel-ui -p tessel-cli

# Compilar el binario de escritorio
cargo build -p tessel-cli
```

Comprobaciones rápidas desde línea de comandos:

```powershell
# Verificar recuperación de perfiles en un directorio aislado
.\target\debug\tesselgg.exe --check-profiles-dir C:\ruta\aislada\perfiles

# Abrir el selector nativo de manifiesto Steam (.acf) en solo lectura
.\target\debug\tesselgg.exe --select-steam-manifest
```

## Licencia

TesselGG es software libre con tres capas:

| Parte | Licencia |
|---|---|
| Aplicación y motor: todo lo que no se indique aparte | [GPL-3.0 o posterior](LICENSE) |
| `crates/tessel-handlers`, y los temas, handlers y mods de ejemplo que se publiquen | [MIT](crates/tessel-handlers/LICENSE-MIT) o [Apache-2.0](crates/tessel-handlers/LICENSE-APACHE), a tu elección |
| Nombre, logotipos y Tesos como imagen de TesselGG | [Reglas de marca](TRADEMARKS.md) |

Puedes usar, modificar y redistribuir la aplicación. Si distribuyes una versión modificada, debes ofrecer su código bajo la misma GPL y usar otro nombre y otra imagen. Lo publicado antes de este cambio conserva la licencia con la que salió.

¿Quieres ayudar? Empieza por la [guía para contribuir](CONTRIBUTING.md).

La app incluye la tipografía Chakra Petch, con [licencia SIL OFL 1.1](crates/tessel-ui-gpui/assets/fonts/ChakraPetch-OFL.txt).
