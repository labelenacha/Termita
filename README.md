# Termita 🐜

Termita es un emulador de terminal de uso personal, escrito en Rust.

> **Estado:** en desarrollo temprano. Hitos 1 y 2 implementados.

## Objetivos

- Una terminal gráfica ligera y rápida para uso diario.
- Gestión de pestañas flexible: pestañas que se pueden separar en ventanas nuevas.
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

### Hito 3 — Panel lateral de carpetas
- [ ] Panel lateral izquierdo con la vista de carpetas.
- [ ] Mostrar la estructura del proyecto/directorio actual como un árbol (expandir y colapsar carpetas).
- [ ] Mantener el árbol sincronizado con el directorio de trabajo de la pestaña activa.

### Hito 4 — Plugins
- [ ] Sistema de plugins para extender la terminal.
- [ ] Plugins iniciales básicos:
  - [ ] Temas (colores, fuentes).
  - [ ] Ajustes de pequeños aspectos de la terminal (cursor, márgenes, opacidad, etc.).

## Requisitos

- [Rust](https://www.rust-lang.org/tools/install) (toolchain estable) y `cargo`.

## Compilar y ejecutar

```sh
cargo build
cargo run
```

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
| `Ctrl+Shift+V` | Pegar desde el portapapeles |
| `Shift+RePág` / `Shift+AvPág` | Desplazarse por el historial |
| Rueda del ratón | Desplazarse por el historial |

Con el ratón, en la barra de pestañas:

- **Clic** en una pestaña: activarla. **`+`**: nueva pestaña.
- **Arrastrar una pestaña y soltarla fuera de la ventana**: sacarla a una ventana nueva.
- **Clic derecho**: sacarla a una ventana nueva.
- **Clic central** o **`×`**: cerrarla.

Al sacar una pestaña, su shell sigue en marcha con todo su historial. Una pestaña se cierra cuando termina su shell (por ejemplo, con `exit`); una ventana, cuando se queda sin pestañas; y Termita, al cerrarse la última ventana.

## Configuración

Termita lee `~/.config/termita/config.toml`. Todos los campos son opcionales:

```toml
scrollback = 10000

[font]
family = "JetBrains Mono"   # si se omite, usa la fuente monoespaciada del sistema
size = 15.0

[window]
width = 960.0
height = 600.0
padding = 8.0

[colors]
foreground = "#d8dee9"
background = "#1e2128"
cursor = "#e5c07b"
normal = ["#282c34", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf"]
bright = ["#5c6370", "#ef7f88", "#b5e08f", "#f0d197", "#82c4ff", "#db97ef", "#74d0dc", "#ffffff"]
```

## Tests

```sh
cargo test
```

## Licencia

Proyecto personal. Licencia por definir.
