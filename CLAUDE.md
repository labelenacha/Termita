# CLAUDE.md

Guía para Claude Code al trabajar en este repositorio.

## Proyecto

**Termita** es un emulador de terminal gráfico de uso personal, escrito en **Rust**.
El proyecto se construye por hitos; trabaja siempre dentro del hito activo y no adelantes funcionalidad de hitos posteriores salvo que se pida.

**Hito activo: ninguno.** Hitos 1, 2, 3, 4, 5, 9, 10 y 11 completados.

## Hitos

### Hito 1 — Ventana con consola funcional (COMPLETADO)
- Abrir una ventana nativa.
- Lanzar la shell del usuario (`$SHELL`) dentro de un PTY.
- Renderizar la salida de la shell en la ventana e interpretar las secuencias de escape básicas.
- Enviar la entrada del teclado al PTY.
- Criterio de aceptación: se pueden ejecutar comandos básicos (`ls`, `cd`, `echo`, `cat`) y ver su salida correctamente.

### Hito 2 — Pestañas (COMPLETADO)
- Varias pestañas por ventana, cada una con su propia sesión de shell/PTY independiente.
- Crear, cambiar y cerrar pestañas.
- Sacar una pestaña de su ventana para crear una ventana nueva con esa pestaña, **sin reiniciar la sesión** (la sesión debe poder moverse entre ventanas).

### Hito 3 — Selección de texto y portapapeles (COMPLETADO)
- Seleccionar texto con el ratón: arrastrar (carácter a carácter), doble clic (palabra), triple clic (línea). La selección vive en el `Term` de alacritty (coordenadas del grid), así que sobrevive al desplazamiento por el historial.
- `Ctrl+Shift+C` copia la selección al portapapeles; `Ctrl+Shift+V` pega (con bracketed paste si la shell lo pide).
- Al terminar de seleccionar, el texto va también a la selección primaria (convención de Linux).
- Escribir en el terminal descarta la selección.

### Hito 4 — Panel lateral de carpetas (COMPLETADO)
- Panel lateral izquierdo con la estructura del directorio/proyecto actual en forma de árbol.
- Carpetas expandibles/colapsables.
- El árbol sigue al directorio de trabajo de la pestaña activa: su raíz es ese directorio.

### Hito 5 — Plugins (COMPLETADO)
- Sistema de plugins para extender la terminal.
- Plugins iniciales: temas (colores, fuentes) y ajustes de pequeños aspectos de la terminal (cursor, márgenes, opacidad, etc.).

### Hito 6 — Paneles divididos
- Dividir una pestaña en varios paneles (horizontal y vertical), cada uno con su propia sesión.
- Cambiar el foco entre paneles, redimensionarlos y cerrarlos.
- Un panel solo referencia un `SessionId` (como las pestañas en el Hito 2); el árbol del panel lateral sigue al panel con foco.

### Hito 7 — Paleta de comandos
- Atajo (p. ej. `Ctrl+Shift+P`) que abre un buscador difuso de acciones: nueva pestaña, dividir panel, abrir/cerrar panel lateral, cambiar tema, etc.
- Registro central de acciones, para que los plugins (Hito 5) puedan añadir las suyas.

### Hito 8 — Bloques de comandos (EN CURSO)
- Agrupar cada comando con su salida en un bloque, usando las marcas de shell integration (OSC 133) que emite `fish`.
- Saltar entre bloques, copiar solo la salida de un bloque y mostrar su estado (código de salida, duración).

### Hito 9 — Historial de comandos (COMPLETADO)
- Historial de los comandos ejecutados, capturado con las marcas del Hito 8 (comando, directorio, código de salida, fecha).
- Buscador del historial (difuso, como la paleta) para insertar o volver a ejecutar un comando.
- Persistencia en disco (`~/.local/share/termita/`) compartida entre pestañas y ventanas.

### Hito 10 — Menú de configuración (COMPLETADO)
- Panel lateral derecho que se abre desde «Configuración» del menú de Termita (`MenuItem::Settings`), igual que «Plugins» abre su panel.
- Ajustes iniciales, aplicados al momento en todas las ventanas sin reiniciar las sesiones y recordados entre arranques:
  - Tamaño de la fuente del terminal (vuelve a medir `CellMetrics`).
  - Tamaño del texto de la interfaz (barra de pestañas, menús y paneles; `[ui] font_size`). Las medidas fijas de cabeceras, menús y paneles se escalan con `Palette::scale` (pensadas para `BASE_TEXT_SIZE` = 13).
  - Atajos de teclado: ver y reasignar las combinaciones de las acciones (nueva pestaña, cerrar, copiar, pegar, etc.).
  - Tamaño de las pestañas de la barra.
  - Padding (margen interior) del texto del terminal.
- Los valores parten de `config.toml` y los cambios hechos desde el menú se guardan aparte en `~/.config/termita/`, sin reescribir el archivo del usuario.

### Hito 11 — Estilos de bloques de comandos (COMPLETADO)
- Elegir el diseño con el que se dibujan los bloques del Hito 8, gestionado desde los plugins igual que los temas: nuevo plugin (p. ej. `Plugin::BlockStyles`) con su pestaña en `plugin_panel.rs` (lista con una muestra dibujada de cada estilo); el elegido se guarda en `PluginStates` y se aplica al momento en todas las ventanas.
- Estilos incorporados:
  - «Barra lateral»: el actual (barra verde/roja a la izquierda, fondo del bloque con foco).
  - «Globo»: el bloque (prompt, orden y salida) dentro de un recuadro de esquinas redondeadas, sin barra lateral; el estado se indica con el color del borde o de la etiqueta.
- Estilos propios en `*.toml` de `~/.config/termita/block_styles/`, con el mismo esquema que `themes.rs` (entrada válida o rota con su error).
- La descripción del estilo (forma, radio, borde, colores, margen) es lógica pura sin `iced`; `terminal_view.rs` solo la interpreta al dibujar. Ojo con el coste de dibujar por software: las esquinas redondeadas no deben romper el repintado en una sola zona de `TerminalPaint`.

## Principios de arquitectura

Diseña el Hito 1 pensando en los siguientes, sin implementarlos todavía:

- **Separar sesión de vista:** la sesión de terminal (PTY + estado del grid/buffer) debe ser independiente de la ventana que la muestra. Esto es lo que permite en el Hito 2 mover una pestaña a otra ventana.
- **Ventana → pestañas → sesión:** una ventana contiene una lista de pestañas; cada pestaña referencia una sesión.
- **Layout con paneles:** la ventana debe poder alojar en el futuro un panel lateral (Hito 4) junto al área de terminal.
- **Configuración centralizada:** colores, fuentes y opciones visuales en una estructura de configuración, no codificados en el renderizado, para que los temas/plugins (Hito 5) puedan modificarlos.

## Stack técnico

Decidido:

| Capa | Tecnología | Uso |
|---|---|---|
| UI, ventanas y eventos | **`iced`** | Ventanas (incluido multi-ventana para el Hito 2), layout con paneles (Hito 4). Renderizado por software (`tiny-skia`) por defecto para ahorrar memoria; GPU (`wgpu`) opcional con `renderer = "gpu"`. Arquitectura Elm: estado → `Message` → `update` → `view`. |
| Emulación del terminal + PTY | **`alacritty_terminal`** | Grid, scrollback, cursor, colores, parsing VT/ANSI y lanzamiento de la shell en un PTY (`alacritty_terminal::tty`). No usar `portable-pty` ni `vte` por separado. |
| Configuración y temas | **`serde`** + **`toml`** | Estructura de configuración central deserializada desde TOML (`~/.config/termita/`). Base de los temas del Hito 5. |

Apoyo: `anyhow` (errores), `jiff` (fecha y hora local del historial), `tracing` + `tracing-subscriber` (logs), `directories` (ruta de configuración), `futures` (canal asíncrono sesión → UI, sin depender de `iced` en `session`).

Notas:
- El widget de terminal se escribe sobre `alacritty_terminal` dentro de Termita. Crates como `iced_term` pueden servir de referencia, pero no se añaden como dependencia sin consultarlo.
- La sesión (`Term` de alacritty + PTY + hilo de lectura) vive fuera de la vista de `iced` y se comunica con la UI mediante mensajes/suscripciones.
- `ignore` ya se usa (Hito 4). Dependencias previstas (no añadir antes de tiempo): `notify` (Hito 4, refresco automático del árbol); `mlua` o `wasmtime` para plugins con lógica (Hito 5).
- Cualquier otra dependencia nueva: propónla y justifícala antes de añadirla.
- Las APIs de `iced` y `alacritty_terminal` cambian entre versiones: consulta la documentación de la versión fijada en `Cargo.toml`, no supongas la API de memoria.

## Estructura del código

| Módulo | Responsabilidad | ¿Depende de `iced`? |
|---|---|---|
| `src/main.rs` | Arranque: logs, carga de configuración, elección del renderizador (`ICED_BACKEND`), `iced::daemon` (multiventana; sale al cerrar la última ventana). | Sí |
| `src/app.rs` | Estado global: `sessions` (todas las sesiones, independientes de las ventanas) + `Workspace` + estado de UI por ventana. `Message`, `update`, `view(window)`, atajos, arrastre de pestañas, suscripciones (teclado, ratón, cierre de ventanas, una por sesión). | Sí |
| `src/workspace.rs` | Modelo puro ventanas → pestañas (`Workspace<W, T>`): añadir, seleccionar, ciclar, cerrar, sacar a otra ventana. Mover una pestaña solo mueve su `SessionId`. | No |
| `src/tab_bar.rs` | Barra de pestañas (icono del panel lateral, clic, arrastre, clic derecho/central, `×`, `+`) y, en el extremo derecho, la flecha del menú de Termita (`MenuItem`: Configuración, Plugins, Acerca de; «Configuración» y «Plugins» abren su panel derecho —solo uno abierto a la vez—, «Acerca de» sin acción). Ancho de pestaña y alto de barra llegan como `TabSize` (ajustes). El botón del panel lateral solo aparece si hay algún plugin de panel activo. Colores derivados de la paleta. | Sí |
| `src/sidebar.rs` | Panel lateral izquierdo con una pestaña por plugin activo (`SidebarTab`: Carpetas, Historial; la elegida vive por ventana). Historial: filas resaltadas al pasar el ratón; clic → `Message::InsertCommand` (escribe el comando sin ejecutarlo); disquete en la cabecera → `Message::ExportHistory`. Carpetas: cabecera (`↑` subir raíz, `⟳` refrescar), lista desplazable del árbol, menú contextual de carpetas (se dibuja con `stack` + `pin` en `app.rs`) e icono `canvas` del botón que lo abre/cierra. Su estado (abierto, árbol, menú) vive por ventana en `app.rs`. | Sí |
| `src/plugins.rs` | Registro de plugins incorporados (`Plugin::ALL`: `Folders`, `History`, `Themes`, `Fonts`, `BlockStyles` y `Links`, activos por defecto; `CursorTrail`, inactivo) y `PluginStates` (activos/inactivos, tema, fuente y estilo de bloques elegidos), guardado por la app en `~/.config/termita/plugins.toml`. | No |
| `src/plugin_panel.rs` | Panel lateral derecho con pestañas (`PanelTab`): «Plugins» (interruptores), «Temas» (lista con muestras de color; solo con el plugin `Themes`) «Fuentes» (nombre y muestra escritos en cada fuente; solo con el plugin `Fonts`) y «Bloques» (muestra de cada estilo de bloques dibujada con `container`; solo con el plugin `BlockStyles`). Se abre desde «Plugins» del menú de Termita. Apertura y pestaña por ventana; plugins y tema son globales. | Sí |
| `src/settings_panel.rs` | Panel lateral derecho de configuración (`SettingsTab`): «Apariencia» (deslizador y `−`/`+` por `Setting`, `↺` vuelve a `config.toml`; la sección «Estela del cursor» solo con ese plugin activo) y «Atajos» (combinación de cada `Action`; clic → la ventana espera la próxima tecla, `capturing` en `WindowState`; Escape cancela, Retroceso quita el atajo). «Restablecer todo» al pie. | Sí |
| `src/settings.rs` | `Settings`: cambios del menú (tamaño de fuente, padding, ancho/alto de pestañas, estela del cursor —`Setting::TRAIL`, base en `[cursor_trail]`—, atajos) encima de `config.toml`, guardados en `~/.config/termita/settings.toml`. `Setting` con rango/paso; `bind` libera la combinación si otra acción la tenía. | No |
| `src/keybindings.rs` | `Action` (acciones reasignables), `KeyCombo` (`"ctrl+shift+t"` ↔ tecla pulsada, con `to_latin` para distribuciones no latinas) y `Keymap` por capas: fábrica ← `[keybindings]` de `config.toml` ← `settings.toml`. `Alt+1…9` y `Ctrl+RePág/AvPág` quedan fijos en `app.rs`. | Solo tipos de teclado |
| `src/themes.rs` | Temas de colores: incorporados (el primero, «Predeterminado», son los `[colors]` de `config.toml`) y `*.toml` de `~/.config/termita/themes/` (`ThemeEntry`: válido o roto con su error). La app guarda la paleta efectiva aparte de `config.colors`. `read_toml_dir`, `short_error` y `stem` los reutiliza `block_styles.rs`. | No |
| `src/block_styles.rs` | Estilos de los bloques de comandos (Hito 11), lógica pura: `BlockShape` (`Bar`, `Bubble`), `BlockStyle` (radio, borde, relleno, separación, etiqueta, colores opcionales; `status_color` resuelve el color del estado contra la paleta), incorporados («Barra lateral», el predeterminado; «Globo»; «Globo relleno») y `*.toml` de `~/.config/termita/block_styles/` (`BlockStyleEntry`, valores fuera de rango = roto). La app guarda el estilo efectivo y lo pasa a `TerminalView`. | No |
| `src/links.rs` | Enlaces del plugin `Links`, lógica pura: `find_urls`/`url_at` reconocen URL escritas (`http(s)`, `ftp`, `file`, `mailto`; quitan la puntuación final y los paréntesis sin pareja), `is_openable` filtra los esquemas de los hipervínculos OSC 8 (las marcas `termita-block:` no se abren) y `Link` guarda sus tramos en el grid. `Session::link_at` arma la línea lógica (filas unidas por `WRAPLINE`); `TerminalView` publica el enlace bajo el puntero con Ctrl (`LinkHover`, `TerminalPaint` lo subraya en la capa superior) y Ctrl + clic lo abre (`OpenLink` → `xdg-open` en `app.rs`). | No |
| `src/fonts.rs` | Fuentes del plugin `Fonts`: familias monoespaciadas con letras, leídas de la base de fuentes que ya carga `iced` (`iced::advanced::graphics::text::font_system()`), y `font_for`, que reserva cada nombre `'static` una sola vez. La app vuelve a medir `CellMetrics` al cambiar de fuente; `TerminalView` publica `Resized` si cambian las medidas. | Solo para leer las fuentes y crear `Font` |
| `src/blocks.rs` | Bloques de comandos (Hito 8), lógica pura: fish abre un hipervínculo OSC 8 `termita-block:<n>` antes de cada prompt y lo cierra al ejecutar (`FISH_INTEGRATION`), así el prompt y la orden quedan marcados en el grid y las marcas se desplazan y recortan con el texto. `build` reconstruye los `Block` (prompt, orden, salida) a partir de las filas marcadas; `previous`/`next` deciden el salto; `Finished` (código y duración) llega con la marca de fin de comando. | No |
| `src/history.rs` | Historial de comandos (plugin `History`): registra cada `SessionEvent::CommandFinished` con fecha (`jiff`, hora local) y estado de salida; se añade a `~/.local/share/termita/history.tsv`. `export_to` escribe una copia legible (script de `fish`) en la carpeta de documentos. | No |
| `src/file_tree.rs` | Árbol de carpetas: raíz = cwd de la shell (o la que se suba con `go_up`), lectura perezosa con `ignore` (ocultos/`.gitignore`), carpetas expandidas, selección, `follow(cwd)`. | No |
| `src/terminal_view.rs` | `terminal()` apila dos widgets: `TerminalView` (`canvas` sin dibujo: solo ratón y `Resized`) y encima `TerminalPaint`, que dibuja el grid (tramos de texto, fondos agrupados por color, subrayados, selección, cursor) con `fill_quad`/`fill_text` del renderizador. No usar el texto del `canvas`: en iced 0.14 lleva recorte infinito y, por software, rehace una máscara del tamaño de la ventana por tramo. `TerminalPaint` recorta cada tramo a sus celdas y, si cambia el contenido (huella de lo dibujado), alarga su capa unos px (ciclo de 8, por la edad del buffer) para que iced repinte el terminal en una sola zona en vez de cientos (diff por índice). `TerminalView` publica `Resized` cuando cambia su tamaño o la sesión mostrada, y traduce el ratón en `SelectionEvent` (clic/doble/triple, arrastre) o, si el programa pidió el ratón (`TermMode::MOUSE_MODE`, p. ej. `btop`), en reportes xterm para el PTY (`on_input`; Shift lo salta para seleccionar). En la pantalla alternativa sin reporte, la rueda envía flechas (modo 1007). Marca los bloques visibles según el `BlockStyle`: barra verde/roja o globo (`Command::RoundRect`, un quad con borde y radio por bloque visible; recorta las filas en blanco de los extremos y se mete en parte en ellas, `BubbleEdge`; asoma al padding hasta `BUBBLE_SIDE` px, por eso la capa se ensancha), fondo del bloque con foco, etiqueta de estado y duración si hay hueco; nada en la pantalla alternativa. Estela del cursor (plugin `CursorTrail`): `TerminalPaint::update` detecta en cada `RedrawRequested` un salto de más de 2 celdas en el grid (no al desplazarse ni al cambiar de sesión) y pide frames mientras dura; la estela va en la capa superior y fuera de la huella, para no repintar el terminal entero en cada frame. `CellMetrics` mide la celda de la fuente. | Sí |
| `src/session.rs` | `Session`: PTY + `Term` de alacritty + hilo de E/S. Selección en coordenadas de pantalla (`ViewportCell`) convertida a coordenadas del grid; directorio de trabajo de la shell (`/proc/<pid>/cwd`); `change_directory` escribe un `cd` citado e `insert_command` pega un comando del historial, ambos solo si la shell está en primer plano (`tpgid` de `/proc/<pid>/stat`). Bloques: `row_block` lee la marca de una fila, `jump_to_block` desplaza la vista y fija el bloque con foco, `click_block` lo fija con un clic simple sin arrastre (`SelectionEvent::Finish { click }`) (escribir lo suelta), `block_output` copia la salida del bloque con foco o del último terminado; el `EventProxy` guarda el estado de cada bloque. Envía `SessionEvent` por un canal `futures`. Contesta por sí misma las consultas que solo necesitan respuesta al PTY (`PtyWrite`, tamaño). | No |
| `src/input.rs` | Teclas de `iced` → bytes xterm (flechas, modo cursor de aplicación, Ctrl/Alt, F1–F12), pegado con bracketed paste y reportes de ratón (SGR 1006, UTF-8 1005 y legado). | Solo tipos de teclado |
| `src/colors.rs` | Resolución de colores (con nombre, 256, RGB, atributos inverso/negrita/dim) contra la paleta de la configuración. | No |
| `assets/` + `Makefile` | Icono (`termita.png` 512 px, PNG por tamaño para `hicolor`, `termita-64.rgba` incrustado como icono de ventana para X11) y `termita.desktop`. `make install` instala en `~/.local` (o `PREFIX`). Si cambia el icono, regenera todos los tamaños. | — |
| `src/config.rs` | `Config` desde `~/.config/termita/config.toml` con `serde`; valores por defecto para todo. | No |

## Probar en la ventana real

El entorno de desarrollo es Linux con Hyprland (Wayland). Para comprobar cambios visuales sin intervención:
- Lanzar `target/debug/termita` en segundo plano y localizar la ventana con `hyprctl clients -j`.
- Enviar teclas: `hyprctl dispatch 'hl.dsp.send_shortcut({ mods = "", key = "l", window = "address:0x…" })'` (Hyprland usa sintaxis Lua en `dispatch`).
- Capturar solo esa ventana con `grim -g "X,Y WxH" target/shots/N.png` (Hyprland puede redimensionar la ventana al tilearla: consulta la geometría justo antes de capturar).
- Las ventanas de Termita tienen la clase `termita` (`application_id`), útil para filtrar en `hyprctl clients -j`.
- `hyprctl` no puede simular clics ni arrastres: las interacciones con ratón (barra de pestañas, arrastrar una pestaña fuera, seleccionar texto) hay que pedir al usuario que las pruebe.
- El portapapeles de Wayland solo se entrega a la ventana con foco: para probar el pegado, enfoca la ventana con `hyprctl dispatch 'hl.dsp.focus({ window = "address:0x…" })'`, guarda antes el portapapeles del usuario (`wl-paste -n`) y restáuralo después (`wl-copy`), y devuelve el foco a la ventana que lo tenía.

## Comandos

```sh
cargo build          # compilar
cargo run            # ejecutar
cargo test           # tests
cargo clippy -- -D warnings   # lint
cargo fmt            # formatear
```

## Convenciones

- La shell es siempre `fish` (fijada en `app.rs`), no `$SHELL`. No instalar ni configurar Powerlevel9k/10k.
- Memoria: el grueso del RSS son los drivers de la GPU, no el código. No cambiar el renderizador por defecto a GPU sin medir (`VmRSS` de `/proc/<pid>/status`, en release).

- Código formateado con `cargo fmt` y sin warnings de `cargo clippy`.
- Evitar `unwrap()`/`expect()` en código de producción; propagar errores (p. ej. con `anyhow`).
- Tests unitarios para la lógica que no depende de la ventana (parsing, estado del terminal, árbol de carpetas, carga de plugins).
- Mantener actualizada la hoja de ruta del `README.md` al completar tareas de un hito.
- Commits: no añadir la línea `Co-Authored-By` (ni ninguna otra atribución a Claude) en los mensajes de commit ni en los PR.
