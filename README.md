# TesselGG

Lanzador nativo en Rust (`eframe` / `egui`) para sesiones de juego cooperativo local, pantalla dividida, gestión segura de perfiles y compatibilidad por asiento en Windows.

## Arquitectura del workspace

| Crate | Responsabilidad |
|---|---|
| `crates/tessel-cli` | Binario de escritorio `tesselgg` (`eframe`/`egui`), diálogo nativo de archivos (`rfd`) y puntos de comprobación CLI. |
| `crates/tessel-core` | Perfiles y respaldo/recuperación transaccional de importaciones ZIP, evaluador de jugabilidad local (`playability`), inventario local, parser de manifiestos Steam `.acf` en solo lectura y utilidades de validación segura. |
| `crates/tessel-ui` | Componentes de interfaz (`tactile_deck`, `seat_dock`, `playability`, `theme`, `cover_cache`, `focus_nav`). |
| `crates/tessel-net` | Consentimiento explícito y revocable para descubrimiento LAN (`lan_consent`), sala en la misma red con código de invitación (`room`), que se usa desde **Amigos** en `tesselgg-gpui`, estructuras de amigos/invitaciones y protocolo de entrada. |
| `crates/tessel-win32-ffi` | Frontera nativa de Windows (geometría DPI/monitores, objetos Job, afinidad CPU Sets, validación de unidades locales y utilidades de ventana). |
| `crates/tessel-handlers` | Compatibilidad y carga declarativa de handlers. |
| `crates/tessel-input` | Perfiles y asignación de mandos. |
| `crates/tessel-platform` | Detección de capacidades de plataforma. |
| `crates/tessel-web-guest` | Cliente ligero para invitados web. |

## Seguridad y privacidad por diseño

- **LAN apagada por defecto:** el descubrimiento en red local exige consentimiento explícito por sesión y puede revocarse al instante sin heredarse entre sesiones.
- **Importación transaccional de perfiles:** las importaciones `.tesselprofile`/`.zip` validan límites y rutas antes de extraer, crean respaldo previo y ejecutan recuperación automática al iniciar si una importación previa se interrumpió.
- **Datos del usuario:** los perfiles se guardan en `%APPDATA%\TesselGG\profiles` en Windows. En Linux y macOS cada programa usa su carpeta: la aplicación `tesselgg-gpui`, `$XDG_DATA_HOME/tesselgg/profiles` en Linux (en minúsculas; si esa variable no es una ruta absoluta, `~/.local/share/tesselgg/profiles`) y `~/Library/Application Support/TesselGG/profiles` en macOS, donde no mira `XDG_DATA_HOME`; la herramienta `tesselgg`, `$XDG_DATA_HOME/TesselGG/profiles` (si esa variable no es una ruta absoluta, `~/.local/share/TesselGG/profiles`). En modo portable van en `TesselGG_Data`, junto al ejecutable: basta con el archivo `tesselgg.portable`; la opción `--portable` sola únicamente vale para `tesselgg`. En Unix, los que hubiera en la carpeta temporal de versiones anteriores se copian una sola vez si solo tu cuenta pudo modificarlos. En Windows no se copian: la aplicación avisa de dónde están. El original siempre se conserva.
- **Volver a una versión anterior:** si una importación se interrumpió, abre primero TesselGG con la versión nueva y espera a que termine la recuperación. Solo después usa una versión anterior con esa carpeta: las anteriores no conocen la importación a medias y podrían mezclar o tapar partidas.
- **Lectura explícita de manifiestos Steam:** el selector `.acf` opera únicamente sobre el archivo elegido por el usuario en una unidad local, en modo solo lectura, sin escanear bibliotecas completas ni ejecutar juegos.
- **Sin intervención no autorizada:** el lanzador respeta sistemas anti-cheat detectados y no incluye mecanismos de inyección ni modificación de procesos ajenos.

## Compilación y pruebas en Windows

Requisitos: Rust estable (`x86_64-pc-windows-msvc`), MSVC Build Tools y CMake (para compilar SDL3).

SDL3 lee los mandos en `tesselgg-gpui` y va dentro del ejecutable, sin DLL. Medido en una compilación `--release` limpia, el ejecutable pasó de 23,1 a 25,8 MiB (+2,7 MiB, 12 %) con el soporte nativo de mandos. Compilar solo SDL3 y lo que necesita tarda unos 2 min 35 s; en la compilación completa (25 a 29 min en el mismo equipo) la diferencia se pierde entre una vez y otra. En Windows, usa una carpeta de ruta corta: con una muy larga, CMake no puede configurar SDL3.

```powershell
# Ejecutar pruebas unitarias y de integración del lanzador
cargo test -p tessel-core -p tessel-net -p tessel-win32-ffi -p tessel-ui -p tessel-cli

# Compilar la aplicación de escritorio (tesselgg-gpui, con soporte de mandos)
cargo build -p tessel-ui-gpui

# Compilar la herramienta de línea de comandos (tesselgg)
cargo build -p tessel-cli
```

Comprobaciones rápidas desde línea de comandos:

```powershell
# Verificar recuperación de perfiles en un directorio aislado
.\target\debug\tesselgg.exe --check-profiles-dir C:\ruta\aislada\perfiles

# Abrir el selector nativo de manifiesto Steam (.acf) en solo lectura
.\target\debug\tesselgg.exe --select-steam-manifest
```

## Juegos locales

Tú eliges qué juegos agregas. Asegúrate de tener derecho a usarlos. TesselGG no incluye, descarga ni verifica juegos, y usarlos es bajo tu responsabilidad.

En Ajustes > Juegos locales puedes agregar una carpeta: cada subcarpeta con un programa aparece como un juego. Quitarla de la lista no borra nada del disco.

## Ambientes propios

Los colores, texturas y fondos de la app son archivos de texto que cualquiera puede crear, sin compilar: [guía de ambientes](docs/ambientes.md).

## Licencia

Distribuido bajo doble licencia `MIT OR Apache-2.0`.

La app incluye la tipografía Chakra Petch, con [licencia SIL OFL 1.1](crates/tessel-ui-gpui/assets/fonts/ChakraPetch-OFL.txt).
