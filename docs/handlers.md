# Escribe un handler

Un handler explica cómo preparar un juego para jugar varios en la misma PC. Es un solo archivo de texto, `.toml`: no lleva programas, scripts ni descargas.

## Usar uno

1. En **Handlers**, pulsa **Agregar handler…** y elige su archivo `.toml`. También puedes [crearlo desde la aplicación](#crear-uno-sin-escribirlo).
2. Lee qué permisos pide y pulsa **Usar en un juego**.
3. Elige el juego y cuántos van a jugar, y pulsa **Ver los cambios**: se enseña cada archivo antes de tocarlo y las opciones que recibirá cada copia.
4. Pulsa **Aplicar**. Los originales se guardan antes, y **Deshacer** los devuelve.

Si un archivo cambió después de aplicar el handler, deshacer no lo pisa sin preguntar. Los juegos con antitrampas no se tocan. Si deshacer se corta a la mitad, la pantalla lo dice y **Terminar de deshacer** devuelve lo que falta. Dos handlers no pueden cambiar el mismo archivo: primero se deshace el que ya está.

### Crear uno sin escribirlo

En **Handlers**, **Crear uno…** reconoce el motor del juego que elijas y propone lo que suele servir con él. El resultado es un `.toml` como los de esta guía, que queda en tu lista y puedes cambiar a mano.

Son sugerencias por motor, no una receta comprobada para cada juego: pruébalo antes de compartirlo.

### Partidas separadas

Con `partidas = "separadas"`, cada copia desde la segunda guarda sus partidas en una carpeta propia dentro de los datos de TesselGG. El jugador 1 usa las de siempre.

Funciona con los juegos que preguntan a Windows por la carpeta del usuario con las variables `USERPROFILE`, `APPDATA` y `LOCALAPPDATA`. Los que la buscan de otra forma, o guardan junto al juego, siguen compartiéndolas.

### Un teclado y un ratón por jugador

En **Handlers**, **Repartir teclados** abre una ventana pequeña. Cada quien pulsa Espacio en su teclado para entrar y luego hace clic con su ratón para sumarlo. TesselGG los convierte en mandos virtuales, así que hace falta el controlador ViGEmBus.

Solo se leen mientras esa ventana está delante: el juego tiene que aceptar mandos aunque no lo esté.

### Si mueves el juego

Si mueves el juego o cambias el nombre de su carpeta, su respaldo sigue guardado y la pantalla dice para qué carpeta se hizo. Al devolverla a su sitio se puede deshacer. También se puede unir a la carpeta nueva:

- **Juegos de una tienda:** se busca el mismo juego en la carpeta que dice ahora la tienda.
- **Juegos locales:** se reconoce la misma carpeta aunque tenga otro nombre, si sigue en el mismo disco. También se buscan, entre las carpetas de tu biblioteca, los archivos tal como los dejó el handler. No se revisa el resto del disco.
- **A mano:** **Otra carpeta…** sirve si no aparece.

La pantalla enseña la carpeta de antes, la de ahora y cómo está cada archivo. Nada se une hasta pulsar **Reconectar**, y eso no cambia el juego. Si hay dos copias, salen las dos.

No se une una carpeta en la que nada dice que sea el mismo juego. Pasa si se copió a otro disco, el handler cambiaba un solo archivo y el juego lo volvió a guardar: entonces hay que devolver la carpeta a su sitio.

Si reinstalas el juego en la misma carpeta, la pantalla lo avisa y **Deshacer** no cambia nada hasta que lo aceptes.

Si desinstalaste el juego, **Quitar este respaldo…** borra sus originales después de confirmarlo. No van a la papelera. No se ofrece si el juego aparece en tu biblioteca o si no está ni la carpeta donde estaba, porque su disco puede estar desconectado.

Si un respaldo se daña, la pantalla dice en qué carpeta está: ahí pueden seguir los originales.

### Cuándo se pasan las opciones

Al abrir el juego en **pantalla dividida**, cada copia recibe las suyas. Son las que se enseñaron al aplicar el handler: cambiar o quitar después su archivo `.toml` no las cambia, y al deshacer dejan de pasarse.

El juego se abre sin ellas, y la aplicación lo dice, si:

- van a jugar más o menos personas que cuando se aplicó;
- el juego se abre con otro programa que el de `programa`;
- el juego tiene ahora un antitrampas;
- aplicar el handler se cortó antes de terminar. La pantalla lo dice: deshazlo y aplícalo otra vez.

Una sola copia se abre siempre como si no hubiera handler. Los archivos que cambió siguen cambiados hasta deshacerlo.

## Lo que puede hacer

| Permiso | Qué permite |
|---|---|
| `opciones` | Pasar opciones al abrir cada copia del juego en pantalla dividida. |
| `cambiar-archivos` | Cambiar archivos de configuración que ya existen. |
| `crear-archivos` | Crear archivos de configuración nuevos. |
| `separar-partidas` | Dar a cada copia su carpeta de partidas. |

Hay que declarar justo los permisos que se usan: si falta uno o sobra, el handler se rechaza.

No puede tocar nada fuera de la carpeta del juego, ni programas, bibliotecas `.dll` o el registro de Windows. Tampoco usar la red.

Sí puede cambiar cualquier archivo de texto de esa carpeta. Si el juego guarda ahí una partida en uno, también. Usa solo handlers de quien confíes y mira qué archivos toca antes de aplicarlo.

## Ejemplo

```toml
formato = 1
id = "configuracion-local"
version = "1.0.0"
autor = "Tu nombre"
licencia = "CC0-1.0"
permisos = ["opciones", "cambiar-archivos", "crear-archivos"]
argumentos = ["-player={jugador}"]

[nombre]
en = "Local setup"
es = "Configuración local"

[juego]
programa = "bin/juego.exe"
jugadores = [2, 8]

[[archivo]]
accion = "opcion"
ruta = "config/video.ini"
seccion = "Video"
clave = "PantallaCompleta"
valor = "0"

[[archivo]]
accion = "cambiar"
ruta = "config/red.cfg"
buscar = "max_jugadores 1"
poner = "max_jugadores {jugadores}"

[[archivo]]
accion = "crear"
ruta = "config/tessel.txt"
texto = """
jugadores={jugadores}
"""
```

Hay más en [`crates/tessel-handlers/ejemplos`](../crates/tessel-handlers/ejemplos).

## Cambios a archivos

| `accion` | Campos | Qué hace |
|---|---|---|
| `opcion` | `ruta`, `seccion` (opcional), `clave`, `valor` | Pone `clave=valor` en un archivo como los `.ini`. |
| `cambiar` | `ruta`, `buscar`, `poner` | Cambia un texto que debe aparecer una sola vez. |
| `crear` | `ruta`, `texto` | Crea un archivo que no existía. |

- Las rutas empiezan en la carpeta del juego y se separan con `/`. No valen los nombres cortos de Windows, como `PARTID~1.TXT`.
- Lo que se escribe no puede llevar caracteres que no se ven, salvo tabuladores y saltos de línea.
- Solo valen archivos de texto: `cfg`, `conf`, `config`, `ini`, `json`, `properties`, `settings`, `toml`, `txt`, `xml`, `yaml` y `yml`.

## Valores que se rellenan solos

| Valor | Opciones | Archivos |
|---|---|---|
| `{jugadores}`: cuántos juegan | Sí | Sí |
| `{jugador}`: número de esta copia, desde 1 | Sí | No |
| `{ancho}`, `{alto}`, `{x}`, `{y}`: su ventana | Sí | No |

Los archivos los comparten todas las copias, por eso no pueden depender del jugador.

## Publicar un catálogo

Una versión compilada con la variable `TESSELGG_CATALOGO` ofrece los handlers de esa dirección, que tiene que ser `https`. Sin ella no hay catálogo ni se baja nada.

Para prepararlo, con los `.toml` en una carpeta:

```
cargo run -p tessel-handlers --example catalogo -- carpeta-de-handlers carpeta-para-subir
```

Revisa cada handler y crea una carpeta con los archivos y su lista, `catalogo.json`. Basta con subirla a cualquier sitio que sirva archivos. La lista lleva el tamaño y la huella de cada uno, y la aplicación rechaza el que no coincida. Quien lo baja ve sus permisos antes de usarlo, igual que con uno propio.

## Límites

64 KiB por handler, 32 opciones, 32 cambios y de 1 a 8 jugadores.
