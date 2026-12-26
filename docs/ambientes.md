# Crea tu ambiente

Un ambiente cambia los colores, las texturas, los remates y el fondo de TesselGG. Es un solo archivo de texto: no hace falta compilar nada.

## En cinco pasos

1. En la app, abre **Ajustes › Ambiente visual › Cambiar**.
2. Elige el que más se parezca a lo que buscas y pulsa **Duplicar para editar**.
3. Pulsa **Abrir carpeta** y edita el archivo `.toml` nuevo con cualquier editor de texto.
4. Vuelve a la app y pulsa **Volver a cargar**.
5. Si algo no está bien, el selector dice qué línea o campo corregir. Un archivo dañado nunca impide abrir la app.

La carpeta se llama `ambientes` y está con los datos de la app: en Windows, `%APPDATA%\TesselGG`; en la versión portátil, `TesselGG_Data`, junto al ejecutable.

## Ejemplo completo

```toml
formato = 1
id = "bahia-nocturna"
autor = "Tu nombre"
licencia = "CC0-1.0"

[nombre]
en = "Night Bay"
es = "Bahía nocturna"

[estilo]
trazo = "liso"
grosor = 2.0
esquinas = "redondas"
sombra = "suave"
textura = "puntos"
textura_pct = 30
adorno = "estrellas"
fondo = "aurora"
fondo_pct = 80
movimiento = "vaiven"
movimiento_s = 40

[claro]
bg = "#EEF4F7"
surface = "#FFFFFF"
surface_2 = "#DFE9EF"
mat_bg = "#E6EEF3"
border = "#5F7F90"
ink = "#10222C"
ink_muted = "#354E5B"
accent = "#0F6E84"
accent_text = "#0A4F60"
ok = "#115A3C"
warn = "#624900"
danger = "#93222F"

[oscuro]
bg = "#07131A"
surface = "#0D1D26"
surface_2 = "#162B37"
mat_bg = "#0A1820"
border = "#54808F"
ink = "#EFF8FB"
ink_muted = "#B2CBD5"
accent = "#35B6CF"
accent_text = "#86E1F2"
ok = "#74DDAE"
warn = "#F2D27A"
danger = "#FFA3A3"
```

## Campos

| Campo | Qué poner |
|---|---|
| `formato` | Siempre `1`. |
| `id` | De 1 a 40 letras sin acento, números o guiones. No puede repetirse ni ser el de un ambiente de fábrica. |
| `autor`, `licencia` | De 1 a 80 caracteres. Sin direcciones web ni rutas. |
| `[nombre]` | Un nombre por idioma, de 1 a 40 caracteres. `en` es obligatorio; `es` es el que muestra la app. |
| `[claro]`, `[oscuro]` | Una variante o las dos. Con una sola, se usa en ambos modos. |

### Estilo

| Campo | Valores |
|---|---|
| `trazo` | `liso`, `irregular` |
| `grosor` | De 1.0 a 4.0 |
| `esquinas` | `rectas`, `suaves`, `redondas`, `cortadas` |
| `sombra` | `ninguna`, `dura`, `suave` |
| `textura` | `ninguna`, `barrido`, `puntos`, `papel`, `grano`, `circuito`, `cuadricula`, `pixeles` |
| `textura_pct` | De 0 a 100 |
| `adorno` | `ninguno`, `barras_color`, `hojas`, `cortes`, `velocidad`, `horizonte`, `caracteres`, `luz_baja`, `cotas`, `desfase`, `estrellas`, `perforaciones`, `bloques`, `sello` |
| `fondo` | `liso`, `barras`, `vitral`, `circuito`, `velocidad`, `atardecer`, `terminal`, `sol_bajo`, `plano`, `tintas`, `aurora`, `pelicula`, `pixeles`, `pincel` |
| `fondo_pct` | De 0 a 100 |
| `movimiento` | `quieto`, `deriva`, `vaiven`, `respiro`. Solo se ve con «Fondo animado» encendido y en los fondos con partes móviles. |
| `movimiento_s` | Segundos de cada vuelta, de 10 a 120 |

El fondo, las texturas y los adornos se pintan con los colores de tu paleta.

### Colores

Los doce son obligatorios en cada variante y se escriben `"#RRGGBB"`.

| Campo | Dónde se usa |
|---|---|
| `bg`, `mat_bg` | Fondo de la ventana y de zonas hundidas |
| `surface`, `surface_2` | Paneles y controles |
| `border` | Bordes |
| `ink`, `ink_muted` | Texto principal y secundario |
| `accent`, `accent_text` | Botones llenos y texto destacado |
| `ok`, `warn`, `danger` | Listo, aviso y error |

## Que se pueda leer

La app mide el contraste al cargar: el texto (`ink`, `ink_muted`, `accent_text`, `ok`, `warn`, `danger`) necesita 4.5:1 sobre los cuatro fondos; `border` y `accent`, 3:1. Si no llega, tu ambiente funciona igual, pero el selector lo avisa. Las texturas se atenúan solas para no estorbar al texto.

## Límites

- Solo datos: ni código, ni imágenes, ni rutas, ni direcciones web. Un campo desconocido se rechaza.
- Cada archivo pesa 64 KiB como mucho y no puede ser un enlace.
- Se leen hasta 200 archivos.

## Proponlo para todos

1. Haz que cumpla el contraste en todas sus variantes.
2. Usa solo ideas propias: sin nombres, logos ni personajes de marcas. Elige una licencia que permita incluirlo, como `CC0-1.0` o `MIT OR Apache-2.0`.
3. Copia el archivo a `crates/tessel-ui-gpui/ambientes/` y añádelo al final de la lista `FABRICA`, en `crates/tessel-ui-gpui/src/ambientes/mod.rs`. Ajusta la prueba que enumera los de fábrica.
4. Corre `cargo test -p tessel-ui-gpui`.
5. Abre un pull request con una captura de la biblioteca y otra de Ajustes.

Para ver un ambiente sin cambiar tus ajustes: `tesselgg-gpui --ambiente=bahia-nocturna:oscuro` (o `:claro`).
