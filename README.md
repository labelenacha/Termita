# Termita 🐜

Termita es un emulador de terminal de uso personal, escrito en Rust.

> **Estado:** en desarrollo temprano. Hitos 1, 2, 3, 4, 5, 9, 10 y 11 completados.

## Objetivos

- Una terminal gráfica ligera y rápida para uso diario.
- Gestión de pestañas flexible: pestañas que se pueden separar en ventanas nuevas.
- Selección de texto con el ratón y portapapeles.
- Explorador de archivos integrado en un panel lateral.
- Extensible mediante plugins (temas y ajustes de la terminal).

## Stack técnico

| Capa | Tecnología |
|---|---|
| Lenguaje | [Rust](https://www.rust-lang.org/) |
| Interfaz, ventanas y renderizado | [`iced`](https://github.com/iced-rs/iced) |
| Emulación del terminal y PTY | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) |
| Configuración y temas | [`serde`](https://serde.rs/) + [`toml`](https://crates.io/crates/toml) |

## Hoja de ruta

### Hito 1 — Ventana con consola funcional
- [x] Abrir una ventana nativa de la aplicación.
- [x] Lanzar la shell del usuario dentro de un pseudo-terminal (PTY).
- [x] Mostrar la salida de la shell en la ventana.
- [x] Enviar la entrada del teclado a la shell.
- [x] Poder ejecutar comandos básicos (`ls`, `cd`, `echo`, `cat`, etc.).

### Hito 2 — Pestañas
- [x] Añadir nuevas pestañas dentro de la misma ventana, cada una con su propia sesión de shell.
- [x] Cambiar entre pestañas y cerrarlas.
- [x] Sacar una pestaña de la ventana para crear una ventana nueva con esa pestaña, manteniendo su sesión activa.

### Hito 3 — Selección de texto y portapapeles
- [x] Seleccionar texto con el ratón (arrastrar; doble clic: palabra; triple clic: línea).
- [x] Copiar la selección con `Ctrl+Shift+C`.
- [x] Pegar con `Ctrl+Shift+V`.

### Hito 4 — Panel lateral de carpetas
- [x] Panel lateral izquierdo con la vista de carpetas.
- [x] Mostrar la estructura del proyecto/directorio actual como un árbol (expandir y colapsar carpetas).
- [x] Mantener el árbol sincronizado con el directorio de trabajo de la pestaña activa.

### Hito 5 — Plugins
- [x] Sistema de plugins para extender la terminal.
  - [x] Panel derecho de plugins (menú de Termita → Plugins) para activarlos y desactivarlos; el estado se guarda en `~/.config/termita/plugins.toml`.
  - [x] Plugin «Carpetas» (instalado y activo por defecto): pestaña «Carpetas» del panel lateral izquierdo.
  - [x] Plugin «Historial de comandos» (activo por defecto): pestaña «Historial» del panel lateral con cada comando, su fecha y hora y si terminó bien (✓) o con error (✗ y su código). Se guarda en `~/.local/share/termita/history.tsv`. Al pasar el ratón se resalta cada comando; un clic lo escribe en la línea de la shell (sin ejecutarlo) para revisarlo y pulsar Enter. El disquete de la cabecera exporta el historial a un script de `fish` en la carpeta de documentos (`termita-historial-<fecha>.fish`).
  - [x] El panel lateral tiene una pestaña por plugin activo; sin ninguno, desaparece su botón.
  - [x] Plugin «Temas» (activo por defecto): pestaña «Temas» del panel derecho con los temas incorporados y los de `~/.config/termita/themes/`; un clic aplica el tema a todas las ventanas y se recuerda entre arranques.
  - [x] Plugin «Fuentes» (activo por defecto): pestaña «Fuentes» del panel derecho con las fuentes monoespaciadas instaladas, cada una escrita en su propio estilo; un clic cambia la fuente de todas las ventanas sin reiniciar las sesiones y se recuerda entre arranques.
  - [x] Plugin «Enlaces» (activo por defecto): con `Ctrl` pulsado, las URL escritas en el terminal (`http`, `https`, `ftp`, `file`, `mailto`, también partidas en varias filas) y los hipervínculos OSC 8 se subrayan al pasar el ratón; `Ctrl` + clic los abre con `xdg-open`.
  - [x] Plugin «Estela del cursor» (inactivo por defecto): cuando el cursor salta más de 2 celdas deja una estela que lo alcanza y se desvanece, como el `cursor_trail` de Kitty. Duración, salto mínimo, opacidad y longitud máxima se ajustan en Configuración → Apariencia (o en `[cursor_trail]` de `config.toml`).
  - [x] Plugin «Power type» (inactivo por defecto): cada tecla escrita suelta una explosión de partículas en la celda del cursor, del color del cursor del tema. Partículas por tecla, tiempo de vida, tamaño y fuerza se ajustan en Configuración → Apariencia (o en `[power_type]` de `config.toml`).
- [ ] Plugins iniciales básicos:
  - [x] Temas (colores, fuentes).
  - [ ] Ajustes de pequeños aspectos de la terminal (cursor, márgenes, opacidad, etc.).

### Hito 6 — Paneles divididos
- [ ] Dividir una pestaña en varios paneles (horizontal y vertical), cada uno con su propia sesión.
- [ ] Cambiar el foco entre paneles, redimensionarlos y cerrarlos.

### Hito 7 — Paleta de comandos
- [ ] Buscador de acciones con un atajo de teclado (`Ctrl+Shift+P`).
- [ ] Los plugins pueden registrar sus propias acciones.

### Hito 8 — Bloques de comandos
- [x] Agrupar cada comando con su salida en un bloque (fish marca el prompt y la orden con un hipervínculo OSC 8 que vive en el propio grid).
- [x] Saltar entre bloques (`Ctrl+Shift+↑/↓`), copiar la salida de un bloque (`Ctrl+Shift+O`) y ver su código de salida y duración (barra verde/roja y etiqueta a la derecha de la orden).
- [x] Seleccionar un bloque con un clic (sin arrastrar; otro clic lo suelta).
- [ ] Menú contextual del bloque.

### Hito 9 — Historial de comandos
- [ ] Guardar los comandos ejecutados (con directorio, código de salida y fecha). *Ya se guardan comando, fecha y código de salida (plugin del Hito 5); falta el directorio.*
- [ ] Buscar en el historial para insertar o volver a ejecutar un comando. *Ya se puede insertar un comando con un clic en el panel lateral; falta el buscador.*
- [x] Exportar el historial a un archivo (botón del disquete).
- [x] Conservar el historial entre sesiones, compartido por todas las pestañas y ventanas.

### Hito 10 — Menú de configuración
- [x] Panel lateral derecho que se abre desde «Configuración» del menú de Termita (o con `Ctrl+,`).
- [x] Cambiar el tamaño de la fuente del terminal.
- [x] Cambiar el tamaño del texto de la interfaz (barra de pestañas, menús y paneles).
- [x] Ver y modificar los atajos de teclado.
- [x] Cambiar el tamaño de las pestañas.
- [x] Cambiar el padding del texto del terminal.
- [x] Aplicar los cambios al momento en todas las ventanas y recordarlos entre arranques (en `~/.config/termita/settings.toml`, sin tocar `config.toml`).

### Hito 11 — Estilos de bloques de comandos
- [x] Plugin «Estilos de bloques» (activo por defecto): pestaña «Bloques» del panel derecho de plugins, como «Temas», con una muestra dibujada de cada diseño; un clic lo aplica a todas las ventanas y se recuerda entre arranques (`block_style` en `plugins.toml`). Con el plugin desactivado se usa la barra lateral.
- [x] Estilos incorporados:
  - [x] «Barra lateral»: el diseño original (barra verde/roja a la izquierda).
  - [x] «Globo»: cada bloque dentro de un recuadro de esquinas redondeadas, sin barra lateral; el borde y un relleno tenue llevan el color del estado y el prompt en curso va con un borde atenuado.
  - [x] «Globo relleno»: globo sin borde, con un fondo más marcado.
- [x] Estilos propios en `*.toml` de `~/.config/termita/block_styles/`, con los rotos marcados con su error en la lista:

  ```toml
  name = "Mi globo"     # opcional; si falta, el nombre del archivo
  shape = "bubble"      # "bar" (barra lateral) o "bubble" (globo, por defecto)
  radius = 8            # radio de las esquinas, 0–24 px
  border = 1.5          # grosor del borde o ancho de la barra, 0–8 px
  fill = 0.08           # opacidad del relleno, 0–1
  gap = 2               # separación entre globos pegados, 0–8 px
  label = true          # etiqueta con el estado y la duración
  success = "#a3be8c"   # colores opcionales; sin ellos, verde/rojo del tema
  failure = "#bf616a"
  running = "#81a1c1"
  ```

## Requisitos

- [Rust](https://www.rust-lang.org/tools/install) (toolchain estable) y `cargo`.

## Compilar y ejecutar

```sh
cargo build
cargo run
```

## Instalar

`make install` compila en release e instala en `~/.local` (sin `sudo`) el binario, la entrada de escritorio `termita.desktop` y el icono en todos los tamaños de `hicolor`, para que Termita aparezca en el lanzador de aplicaciones:

```sh
make install                          # ~/.local/bin, ~/.local/share/...
sudo make install PREFIX=/usr/local   # para todo el sistema
make uninstall                        # con el mismo PREFIX
```

`~/.local/bin` debe estar en el `PATH`. En Wayland el compositor asocia la ventana con el icono por su `application_id` (`termita`).

## Uso

| Atajo | Acción |
|---|---|
| `Ctrl+Shift+T` | Nueva pestaña (en el directorio de la pestaña activa) |
| `Ctrl+Shift+W` | Cerrar la pestaña activa |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña siguiente / anterior |
| `Ctrl+AvPág` / `Ctrl+RePág` | Pestaña siguiente / anterior |
| `Alt+1` … `Alt+9` | Ir a la pestaña N |
| `Ctrl+Shift+D` | Sacar la pestaña activa a una ventana nueva |
| `Ctrl+Shift+N` | Nueva ventana |
| `Ctrl+Shift+C` | Copiar el texto seleccionado |
| `Ctrl+Shift+V` | Pegar desde el portapapeles |
| `Ctrl+Shift+B` | Abrir o cerrar el panel lateral de carpetas |
| `Ctrl+,` | Abrir o cerrar el panel de configuración |
| `Shift+RePág` / `Shift+AvPág` | Desplazarse por el historial |
| Rueda del ratón | Desplazarse por el historial |

Todos los atajos salvo `Alt+1…9` y `Ctrl+AvPág`/`Ctrl+RePág` se pueden reasignar en el panel de configuración o en `[keybindings]` de `config.toml`.

Con el ratón, en el terminal:

- **Arrastrar**: seleccionar texto. **Doble clic**: seleccionar una palabra. **Triple clic**: seleccionar una línea.
- Lo seleccionado también va a la selección primaria de Linux (se puede pegar con clic central en otras aplicaciones).
- Escribir en el terminal descarta la selección.
- **`Ctrl` + clic** en una URL o un hipervínculo: abrirlo en el navegador (plugin «Enlaces»). Con `Ctrl` pulsado, el enlace bajo el puntero se subraya.

Con el ratón, en la barra de pestañas:

- **Icono de la izquierda**: abrir o cerrar el panel lateral de carpetas.
- **Clic** en una pestaña: activarla. **`+`**: nueva pestaña.
- **Arrastrar una pestaña y soltarla fuera de la ventana**: sacarla a una ventana nueva.
- **Clic derecho**: sacarla a una ventana nueva.
- **Clic central** o **`×`**: cerrarla.

En el panel lateral de carpetas:

- Muestra la carpeta en la que está la shell de la pestaña activa y la sigue cuando cambia de directorio (`cd`): el árbol pasa a mostrar solo la carpeta nueva.
- **Clic en una carpeta**: expandirla o colapsarla. **Clic en un archivo**: seleccionarlo. **Doble clic en un archivo**: escribir su ruta (citada, relativa a la carpeta de la shell si está dentro) donde esté el cursor, sin ejecutar nada. **Ctrl + clic en un archivo**: abrirlo con la aplicación predeterminada del sistema (`xdg-open`).
- **Clic derecho en una carpeta** → **Entrar en la carpeta**: la shell de la pestaña activa hace `cd` a esa carpeta (descarta lo que hubiera escrito en la línea). Si hay otro programa en primer plano (un editor, `less`…), no se escribe nada. `Escape` o un clic fuera cierran el menú.
- **`↑`**: subir la raíz del árbol a la carpeta superior, sin cambiar el directorio de la shell (hasta su próximo `cd`).
- **`⟳`**: volver a leer el árbol del disco.
- Por defecto se ocultan los archivos ocultos y lo que excluye `.gitignore` (configurable).

En el panel derecho (flecha del extremo derecho de la barra → **Plugins**):

- **PLUGINS**: un interruptor por plugin para activarlo o desactivarlo; el cambio afecta a todas las ventanas.
- **TEMAS** (con el plugin «Temas» activo): lista de temas con una tira de sus colores; el activo va resaltado. **Clic en un tema**: aplicarlo a todas las ventanas. **`⟳`**: volver a leer la carpeta de temas. Ver [Temas](#temas).
- **FUENTES** (con el plugin «Fuentes» activo): fuentes monoespaciadas instaladas, cada una con su nombre y una línea de muestra escritos en ella; la activa va resaltada. **Clic en una fuente**: usarla en todas las ventanas. Ver [Fuentes](#fuentes).
- **`×`**: cerrar el panel.

En el panel de configuración (flecha del extremo derecho de la barra → **Configuración**, o `Ctrl+,`):

- **APARIENCIA**: tamaño de la fuente del terminal, tamaño del texto de la interfaz (barra de pestañas, menús y paneles), padding del terminal, ancho de las pestañas y alto de la barra, con un deslizador y botones `−`/`+`. Los cambios se ven al momento en todas las ventanas, sin reiniciar las sesiones. **`↺`** vuelve al valor de `config.toml`.
- **ATAJOS**: la combinación de cada acción. **Clic en una combinación** y pulsar la nueva (`Escape` cancela, `Retroceso` la deja sin atajo); si otra acción la usaba, se queda sin atajo. **`↺`** vuelve al atajo de `config.toml`.
- **Restablecer todo**: descarta todos los cambios hechos desde el menú.
- Los cambios se guardan en `~/.config/termita/settings.toml`; `config.toml` no se modifica.

Cada pestaña lanza siempre `fish`, independientemente de `$SHELL`.

Al sacar una pestaña, su shell sigue en marcha con todo su historial. Una pestaña se cierra cuando termina su shell (por ejemplo, con `exit`); una ventana, cuando se queda sin pestañas; y Termita, al cerrarse la última ventana.

## Configuración

Termita lee `~/.config/termita/config.toml`. Todos los campos son opcionales:

```toml
scrollback = 10000
renderer = "software"       # "gpu" para dibujar con la GPU (más memoria)

[font]
family = "JetBrains Mono"   # si se omite, usa la fuente monoespaciada del sistema
                            # (la elegida en el plugin «Fuentes» tiene prioridad)
size = 15.0

[window]
width = 960.0
height = 600.0
padding = 8.0

[sidebar]
width = 260.0
show_hidden = false          # mostrar archivos y carpetas ocultos
respect_gitignore = true     # ocultar lo que excluye .gitignore

[ui]
font_size = 13.0             # texto de la barra de pestañas, menús y paneles

[tabs]
width = 230.0                # ancho de cada pestaña
height = 32.0                # alto de la barra de pestañas

[cursor_trail]               # plugin «Estela del cursor»
duration = 180.0             # ms que tarda en desaparecer (50–1000)
threshold = 2.0              # celdas que tiene que saltar el cursor (0–20)
opacity = 30.0               # % de opacidad junto al cursor (5–100)
length = 40.0                # longitud máxima en celdas (2–200)

[power_type]                 # plugin «Power type»
count = 10.0                 # partículas por tecla (1–40)
life = 600.0                 # ms que vive cada partícula (100–2000)
size = 3.0                   # tamaño de cada partícula en px (1–8)
force = 100.0                # fuerza de la explosión en % (10–300)

[keybindings]                # "" o "none" dejan la acción sin atajo
new_tab = "ctrl+shift+t"
close_tab = "ctrl+shift+w"
new_window = "ctrl+shift+n"
detach_tab = "ctrl+shift+d"
next_tab = "ctrl+tab"
previous_tab = "ctrl+shift+tab"
copy = "ctrl+shift+c"
paste = "ctrl+shift+v"
toggle_sidebar = "ctrl+shift+b"
open_settings = "ctrl+comma"
scroll_page_up = "shift+pageup"
scroll_page_down = "shift+pagedown"

[colors]
foreground = "#d8dee9"
background = "#1e2128"
cursor = "#e5c07b"
selection_background = "#3e4a5e"
# selection_foreground = "#ffffff"   # si se omite, el texto conserva su color
normal = ["#282c34", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf"]
bright = ["#5c6370", "#ef7f88", "#b5e08f", "#f0d197", "#82c4ff", "#db97ef", "#74d0dc", "#ffffff"]
```

### Temas

Con el plugin «Temas» activo, la pestaña «Temas» del panel derecho (menú de Termita → Plugins) lista los temas disponibles: los incorporados (Predeterminado, Nord, Gruvbox oscuro, Solarized claro) y cada archivo `*.toml` de `~/.config/termita/themes/`. «Predeterminado» son los `[colors]` de `config.toml`. Un tema sustituye la paleta entera; el elegido se guarda en `plugins.toml`.

Un archivo de tema tiene los mismos campos que `[colors]`; los que falten toman su valor por defecto:

```toml
name = "Mi tema"          # opcional; si falta, el nombre del archivo
[colors]
background = "#1d1f21"
foreground = "#c5c8c6"
normal = ["#282a2e", "#a54242", "#8c9440", "#de935f", "#5f819d", "#85678f", "#5e8d87", "#707880"]
```

La carpeta se vuelve a leer al abrir la pestaña y con `⟳`, que también reaplica el tema activo (útil al editar su archivo). Los archivos con errores aparecen atenuados, con el motivo en una línea (por ejemplo, ``línea 2: color inválido `rojo`, se espera "#rrggbb"``), y no se pueden aplicar.

### Fuentes

Con el plugin «Fuentes» activo, la pestaña «Fuentes» del panel derecho lista las fuentes monoespaciadas instaladas en el sistema (las que no tienen letras, como las de emojis o de símbolos de Powerline, no aparecen). Cada fila muestra el nombre y una línea de muestra escritos en esa fuente. La primera, «Predeterminada», es la de `[font]` de `config.toml`.

La fuente elegida se guarda en `plugins.toml` (`font = "…"`) y tiene prioridad sobre `[font]`; el tamaño sigue siendo el de `config.toml`. Al cambiarla, cada terminal recalcula sus filas y columnas sin reiniciar la shell. Si la fuente guardada deja de estar instalada, o se desactiva el plugin, se vuelve a la predeterminada.

## Tests

```sh
cargo test
```

## Licencia

Proyecto personal. Licencia por definir.
