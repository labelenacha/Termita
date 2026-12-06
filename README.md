# Termita 🐜

Termita es un emulador de terminal de uso personal, escrito en Rust.

> **Estado:** en desarrollo temprano. Trabajando en el **Hito 1**.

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
- [ ] Añadir nuevas pestañas dentro de la misma ventana, cada una con su propia sesión de shell.
- [ ] Cambiar entre pestañas y cerrarlas.
- [ ] Sacar una pestaña de la ventana para crear una ventana nueva con esa pestaña, manteniendo su sesión activa.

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
| `Ctrl+Shift+V` | Pegar desde el portapapeles |
| `Shift+RePág` / `Shift+AvPág` | Desplazarse por el historial |
| Rueda del ratón | Desplazarse por el historial |

La ventana se cierra cuando termina la shell (por ejemplo, con `exit`).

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
