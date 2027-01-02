<div align="center">

<img src="assets/termita.png" alt="Icono de Termita" width="128">

# Termita

**Emulador de terminal gráfico para Linux, escrito en Rust.**

Pestañas que se separan en ventanas, bloques de comandos, panel de archivos y plugins incorporados.

[![Licencia: MIT](https://img.shields.io/badge/licencia-MIT-blue.svg)](LICENSE)
[![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange.svg)](https://www.rust-lang.org/)
![Plataforma: Linux](https://img.shields.io/badge/plataforma-Linux-lightgrey.svg)

[Características](#características) ·
[Instalación](#instalación) ·
[Uso](#uso) ·
[Configuración](#configuración) ·
[Personalización](#personalización) ·
[Desarrollo](#desarrollo)

</div>

> [!NOTE]
> Termita está en desarrollo (versión 0.1.0): el formato de la configuración puede cambiar entre versiones.

## Características

- **Pestañas y ventanas.** Cada pestaña tiene su propia sesión y se puede sacar a otra ventana sin reiniciar la shell.
- **Bloques de comandos.** Cada orden se agrupa con su salida y muestra su resultado y duración. Puedes saltar entre bloques y copiar la salida de uno.
- **Paneles.** Divide una pestaña en varios terminales, a mano o soltando otra pestaña encima. Cada panel tiene su sesión y se puede recolocar, maximizar o volver a sacar. Se ven como islas sobre el fondo translúcido y aparecen con el efecto que elijas: rebote, elástico, gelatina, caída…
- **Panel de carpetas.** Un árbol de archivos que sigue el directorio de la pestaña activa y respeta `.gitignore`.
- **Historial de comandos.** Fecha, hora y resultado de cada orden, compartido entre ventanas, conservado entre sesiones y exportable.
- **Temas, fuentes y estilos.** Se cambian con un clic, sin reiniciar; también puedes crear los tuyos en TOML.
- **Tienda de plugins.** Instala paso a paso los temas que elijas de la colección de [Gogh](https://github.com/Gogh-Co/Gogh).
- **Enlaces.** `Ctrl` + clic abre las URL y los hipervínculos del terminal.
- **Ajustes desde la interfaz.** Tamaños, márgenes y atajos de teclado se modifican en un panel, con efecto inmediato.
- **Barra y paneles translúcidos.** Dejan ver el escritorio desenfocado mientras el terminal sigue opaco. La opacidad se elige en **Apariencia**.
- **Animaciones suaves.** Las pestañas se despliegan y se pliegan, y los paneles se deslizan, para que se vea qué ha cambiado. Se ajustan o se quitan en `config.toml`.
- **Bajo consumo de memoria.** Dibuja por software de forma predeterminada; el uso de la GPU es opcional.

## Instalación

Termita se instala compilando el código fuente.

### Requisitos

| Requisito | Para qué |
|---|---|
| Linux con Wayland o X11 | Entorno gráfico |
| [Rust](https://www.rust-lang.org/tools/install) 1.90 o posterior, con `cargo` | Compilar |
| Compilador de C, `make` y `git` | Enlazar, instalar y descargar el código |
| [`fish`](https://fishshell.com/) | Shell que se ejecuta en cada pestaña |
| `xdg-open` (paquete `xdg-utils`) | Abrir enlaces y archivos (opcional) |
| `curl` | Instalar temas desde la tienda (opcional) |

> [!IMPORTANT]
> Termita ejecuta siempre `fish`, aunque tu shell predeterminada sea otra. No hace falta cambiarla, pero `fish` debe estar instalado.

### 1. Instalar las dependencias

**Arch Linux y derivadas**

```sh
sudo pacman -S --needed base-devel git curl fish xdg-utils rustup
rustup default stable
```

**Debian, Ubuntu y derivadas**

```sh
sudo apt install build-essential git curl fish xdg-utils
```

**Fedora**

```sh
sudo dnf install gcc make git curl fish xdg-utils
```

En Debian, Ubuntu y Fedora, instala Rust con [rustup](https://rustup.rs/) si la versión de tu distribución es anterior a la 1.90. Puedes comprobarla con `rustc --version`.

### 2. Descargar e instalar Termita

```sh
git clone https://github.com/labelenacha/Termita.git
cd Termita
make install
```

`make install` compila la versión optimizada e instala en `~/.local`, sin `sudo`, el binario, los iconos y la entrada del lanzador de aplicaciones.

### 3. Abrir Termita

Búscala en el lanzador de aplicaciones o ejecuta:

```sh
termita
```

Si no se encuentra la orden, añade `~/.local/bin` al `PATH`. En `fish`:

```fish
fish_add_path ~/.local/bin
```

### Instalar para todo el sistema

Compila con tu usuario e instala después los archivos con `sudo`:

```sh
make build
sudo install -Dm755 target/release/termita /usr/local/bin/termita
sudo install -Dm644 assets/termita.desktop /usr/local/share/applications/termita.desktop
sudo install -Dm644 assets/termita.png /usr/local/share/icons/hicolor/512x512/apps/termita.png
```

Si `cargo` también está disponible para `root`, basta con `sudo make install PREFIX=/usr/local`. Para empaquetar, el `Makefile` admite `DESTDIR`.

### Actualizar

Desde la carpeta del repositorio:

```sh
git pull
make install
```

### Desinstalar

```sh
make uninstall
```

Si la instalaste en `/usr/local`, usa `sudo make uninstall PREFIX=/usr/local`. La configuración y el historial se conservan; sus rutas están en [Archivos de Termita](#archivos-de-termita).

## Uso

### Atajos de teclado

| Atajo | Acción |
|---|---|
| **Pestañas y ventanas** | |
| `Ctrl+Shift+T` | Nueva pestaña en el directorio de la activa |
| `Ctrl+Shift+W` | Cerrar el panel activo o, si es el único, la pestaña |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Pestaña siguiente / anterior |
| `Ctrl+AvPág` / `Ctrl+RePág` | Pestaña siguiente / anterior |
| `Alt+1` … `Alt+9` | Ir a la pestaña N |
| `Ctrl+Shift+D` | Sacar la pestaña activa a otra ventana |
| `Ctrl+Shift+N` | Nueva ventana |
| **Paneles** | |
| `Ctrl+Shift+E` / `Ctrl+Shift+S` | Dividir a la derecha / abajo |
| `Alt+Shift+←` `→` `↑` `↓` | Ir al panel de ese lado |
| `Ctrl+Shift+Enter` | Maximizar o restaurar el panel |
| **Terminal** | |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copiar / pegar |
| `Shift+RePág` / `Shift+AvPág` | Desplazarse por la salida anterior |
| `Ctrl+Shift+↑` / `Ctrl+Shift+↓` | Ir al bloque anterior / siguiente |
| `Ctrl+Shift+O` | Copiar la salida del bloque seleccionado o, si no hay ninguno, del último |
| **Paneles laterales** | |
| `Ctrl+Shift+B` | Abrir o cerrar el panel lateral |
| `Ctrl+,` | Abrir o cerrar la configuración |

Todos se pueden reasignar, salvo `Alt+1…9` y `Ctrl+AvPág`/`Ctrl+RePág`.

### Ratón

| Dónde | Gesto | Acción |
|---|---|---|
| Terminal | Arrastrar | Seleccionar texto |
| Terminal | Doble / triple clic | Seleccionar una palabra / una línea |
| Terminal | Clic en un bloque | Seleccionarlo; otro clic lo suelta |
| Terminal | `Ctrl` + clic en un enlace | Abrirlo |
| Barra de pestañas | Arrastrar el hueco libre | Mover la ventana |
| Barra de pestañas | Doble clic en el hueco libre | Maximizar o restaurar la ventana |
| Bordes de la ventana | Arrastrar | Cambiar su tamaño |
| Borde entre un panel y el terminal | Arrastrar | Cambiar el ancho del panel |
| Borde entre un panel y el terminal | Doble clic | Volver a su ancho original |
| Barra de pestañas | Rueda, o arrastrar el deslizador de arriba | Desplazar las pestañas si no caben todas |
| Pestaña | Arrastrar por la barra | Cambiarla de sitio |
| Pestaña | Arrastrar fuera de la ventana o clic derecho | Sacarla a otra ventana |
| Pestaña | Arrastrar sobre el terminal | Añadirla como panel en la mitad resaltada (Escape cancela) |
| Pestaña | Arrastrar a otra ventana de Termita | Añadirla allí como panel o, sobre la barra, como pestaña |
| Panel | Arrastrar su cabecera | Recolocarlo junto a otro, hacerlo pestaña (en la barra) o sacarlo a otra ventana |
| Panel | Arrastrar el hueco entre dos | Cambiar su tamaño; doble clic los iguala |
| Pestaña | Clic central o `×` | Cerrarla |
| Carpetas | Clic en una carpeta | Expandirla o contraerla |
| Carpetas | Clic derecho en una carpeta | Menú para entrar en ella con la shell o copiar su nombre, su ruta relativa (a la carpeta de la shell) o su ruta absoluta |
| Carpetas | Clic derecho en un archivo | Menú para abrirlo, abrir su carpeta, escribir su ruta en la terminal o copiar su nombre, su ruta relativa (a la carpeta de la shell) o su ruta absoluta |
| Carpetas | Doble clic en un archivo | Escribir su ruta en el terminal |
| Carpetas | `Ctrl` + clic en un archivo | Abrirlo con su aplicación predeterminada |
| Historial | Clic en un comando | Escribirlo en el terminal, sin ejecutarlo |

El texto seleccionado también va a la selección primaria de Linux. En programas que usan el ratón, como `btop`, mantén pulsado `Shift` para seleccionar texto.

### Paneles

- **Panel izquierdo:** pestañas **Carpetas** e **Historial**. En Carpetas, `↑` sube un nivel y `⟳` vuelve a leer el disco. En Historial, el icono del disquete exporta los comandos a un script de `fish` en tu carpeta de documentos.
- **Panel derecho:** se abre con la flecha de la barra de pestañas, junto a los botones de la ventana, y contiene **Configuración** o **Plugins**.

El ancho de cada panel se cambia arrastrando su borde y se recuerda entre sesiones. El terminal se ajusta al soltar.

### Plugins

Los plugins vienen incluidos y se activan o desactivan en el panel **Plugins**.

| Plugin | Función | Activo al instalar |
|---|---|:---:|
| Carpetas | Árbol de archivos en el panel izquierdo | Sí |
| Historial de comandos | Lista de comandos en el panel izquierdo | Sí |
| Temas | Selector de paletas de colores | Sí |
| Fuentes | Selector de fuentes monoespaciadas, con muestra | Sí |
| Estilos de bloques | Selector del diseño de los bloques de comandos | Sí |
| Enlaces | Abrir enlaces con `Ctrl` + clic | Sí |
| Estela del cursor | Estela cuando el cursor da un salto | No |
| Power type | Partículas al escribir | No |

### Tienda

Panel **Plugins** → pestaña **Tienda**. Desde ahí se instalan más de mil temas de [Gogh](https://github.com/Gogh-Co/Gogh):

1. Pulsa **Instalar**. Termita descarga el catálogo (alrededor de 1 MB) y lo traduce a su formato.
2. Marca los temas que quieras. El buscador filtra por nombre, `claro` u `oscuro`; **Todos** y **Ninguno** actúan sobre los que coinciden.
3. Pulsa **Instalar** y después **Ver temas** para aplicar uno.

Más adelante, **Cambiar o actualizar** repite el proceso con tus temas ya marcados y **Desinstalar** los quita todos. Los temas creados por ti no se tocan. La tienda necesita `curl` y solo se conecta a Internet cuando se lo pides.

### Acerca de Termita

Flecha del extremo derecho de la barra → **Acerca de Termita**: diálogo con el logo, la versión y la licencia. `Escape`, **Cerrar** o un clic fuera lo cierran.

## Configuración

La forma más sencilla de ajustar Termita es el panel de configuración (`Ctrl+,`). En **Apariencia** se cambian los tamaños y márgenes, y en **Atajos**, las combinaciones de teclas. El botón `↺` recupera el valor de `config.toml`.

También puedes crear `~/.config/termita/config.toml`. Todos los campos son opcionales, y los cambios se aplican al reiniciar Termita. Los ajustes hechos desde la interfaz tienen prioridad sobre este archivo.

<details>
<summary><strong>Ver todas las opciones de <code>config.toml</code></strong></summary>

```toml
scrollback = 10000           # líneas de salida que se conservan
renderer = "software"        # "gpu" para dibujar con la GPU (más memoria)

[font]
family = "JetBrains Mono"    # si se omite, la monoespaciada del sistema
size = 15.0

[window]
width = 960.0
height = 600.0
padding = 14.0               # margen interior del terminal
margin = 8.0                 # separación entre el borde de la ventana y todo el contenido (0–40)
corner_radius = 10.0         # esquinas redondeadas (0–24; 0 = rectas); solo en Wayland y con "software"
opacity = 70.0               # % de opacidad de la barra, los paneles y el margen (30–100); mismos requisitos
blur = true                  # desenfocar el fondo que se ve a través de ellos, si el compositor lo admite

[sidebar]
width = 260.0                # ancho inicial del panel izquierdo
show_hidden = false          # mostrar archivos y carpetas ocultos
respect_gitignore = true     # ocultar lo que excluye .gitignore

[ui]
font_size = 13.0             # texto de la barra de pestañas, menús y paneles
animation_duration = 200.0   # ms que duran las animaciones de pestañas y paneles (0–2000; 0 = sin animaciones)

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

[panes]                      # efecto al abrir un panel en una pestaña
effect = "bounce"            # bounce, elastic, jelly, drop, slide, zoom, fade o none
duration = 650.0             # ms que dura (100–2000)
strength = 100.0             # intensidad de los rebotes en % (10–250)

[keybindings]                # "" o "none" dejan la acción sin atajo
new_tab = "ctrl+shift+t"
close_tab = "ctrl+shift+w"
new_window = "ctrl+shift+n"
detach_tab = "ctrl+shift+d"
split_right = "ctrl+shift+e"
split_down = "ctrl+shift+s"
focus_left = "alt+shift+left"
focus_right = "alt+shift+right"
focus_up = "alt+shift+up"
focus_down = "alt+shift+down"
zoom_pane = "ctrl+shift+enter"
next_tab = "ctrl+tab"
previous_tab = "ctrl+shift+tab"
copy = "ctrl+shift+c"
paste = "ctrl+shift+v"
toggle_sidebar = "ctrl+shift+b"
open_settings = "ctrl+comma"
scroll_page_up = "shift+pageup"
scroll_page_down = "shift+pagedown"
previous_block = "ctrl+shift+up"
next_block = "ctrl+shift+down"
copy_block_output = "ctrl+shift+o"

[colors]
foreground = "#d8dee9"
background = "#1e2128"
cursor = "#e5c07b"
selection_background = "#3e4a5e"
# selection_foreground = "#ffffff"   # si se omite, el texto conserva su color
normal = ["#282c34", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf"]
bright = ["#5c6370", "#ef7f88", "#b5e08f", "#f0d197", "#82c4ff", "#db97ef", "#74d0dc", "#ffffff"]
```

</details>

> [!TIP]
> Si `config.toml` tiene un error, Termita usa los valores predeterminados para todo el archivo. Ejecuta `termita` desde otra terminal para ver el aviso con el motivo.

### Archivos de Termita

| Ruta | Contenido |
|---|---|
| `~/.config/termita/config.toml` | Tu configuración; Termita no la modifica |
| `~/.config/termita/settings.toml` | Ajustes hechos desde el panel de configuración |
| `~/.config/termita/plugins.toml` | Plugins activos y tema, fuente y estilo elegidos |
| `~/.config/termita/themes/` | Temas propios |
| `~/.config/termita/themes/gogh/` | Temas de Gogh instalados desde la tienda |
| `~/.config/termita/block_styles/` | Estilos de bloques propios |
| `~/.local/share/termita/history.tsv` | Historial de comandos |

## Personalización

Los temas y estilos propios aparecen en el panel **Plugins** junto a los incorporados. Si un archivo tiene errores, la lista muestra el motivo. Usa `⟳` para volver a leer la carpeta después de editarlo.

### Temas

Incluye Predeterminado, Nord, Gruvbox oscuro y Solarized claro. El buscador de la pestaña **Temas** filtra la lista por nombre. Para añadir uno, crea un archivo `.toml` en `~/.config/termita/themes/` con los mismos campos que `[colors]`; los que falten toman su valor predeterminado:

```toml
name = "Mi tema"          # opcional; si falta, el nombre del archivo

[colors]
background = "#1d1f21"
foreground = "#c5c8c6"
normal = ["#282a2e", "#a54242", "#8c9440", "#de935f", "#5f819d", "#85678f", "#5e8d87", "#707880"]
```

### Transparencia

Panel de configuración → **Apariencia** → **Opacidad de la barra y los paneles**. De fábrica está al 70 %; con un 100 % todo es opaco. **Desenfocar el fondo** decide si lo que se ve a través de ellos aparece desenfocado. El terminal siempre es opaco.

Requiere Wayland y el dibujo por software (el predeterminado); si no, estos ajustes no aparecen. El desenfoque lo aplica el escritorio y necesita que admita el protocolo `ext-background-effect-v1`, como las versiones recientes de KDE Plasma. Sin él, el fondo se ve nítido.

### Estilos de bloques

Incluye Barra lateral, Globo y Globo relleno. Para añadir uno, crea un archivo `.toml` en `~/.config/termita/block_styles/`:

```toml
name = "Mi globo"     # opcional; si falta, el nombre del archivo
shape = "bubble"      # "bar" (barra lateral) o "bubble" (globo, predeterminado)
radius = 8            # radio de las esquinas, 0–24 px
border = 1.5          # grosor del borde o ancho de la barra, 0–8 px
fill = 0.08           # opacidad del relleno, 0–1
gap = 2               # separación entre globos, 0–8 px
label = true          # etiqueta con el estado y la duración
success = "#a3be8c"   # colores opcionales; si faltan, los del tema
failure = "#bf616a"
running = "#81a1c1"
```

## Desarrollo

```sh
cargo run                     # compilar y ejecutar
cargo test                    # pruebas
cargo clippy -- -D warnings   # análisis estático
cargo fmt                     # formato
```

| Componente | Tecnología |
|---|---|
| Interfaz y ventanas | [`iced`](https://github.com/iced-rs/iced) |
| Emulación del terminal y PTY | [`alacritty_terminal`](https://crates.io/crates/alacritty_terminal) |
| Configuración y temas | [`serde`](https://serde.rs/) y [`toml`](https://crates.io/crates/toml) |

El código separa la sesión (PTY y contenido del terminal) de la ventana que la muestra; por eso una pestaña puede cambiar de ventana sin interrumpirse. En [`CLAUDE.md`](CLAUDE.md) se describe la responsabilidad de cada módulo.

Para informar de un error o proponer una mejora, abre una [incidencia](https://github.com/labelenacha/Termita/issues).

## Licencia

Termita se distribuye bajo la [licencia MIT](LICENSE).
