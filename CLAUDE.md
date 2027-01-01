# CLAUDE.md

Guía para Claude Code al trabajar en este repositorio.

## Proyecto

**Termita** es un emulador de terminal gráfico de uso personal, escrito en **Rust**.
El proyecto se construye por hitos, descritos en [`HITOS.md`](HITOS.md) (con el hito activo). Trabaja siempre dentro del hito activo y no adelantes funcionalidad de hitos posteriores salvo que se pida.

## Principios de arquitectura

Principios que guían el diseño:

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

Apoyo: `anyhow` (errores), `jiff` (fecha y hora local del historial), `serde_json` (catálogo de Gogh), `tracing` + `tracing-subscriber` (logs), `directories` (ruta de configuración), `futures` (canal asíncrono sesión → UI, sin depender de `iced` en `session`), `wayland-client` + `wayland-protocols` (solo en `background_blur.rs`; las mismas versiones que usa `winit`).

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
| `src/workspace.rs` | Modelo puro ventanas → pestañas (`Workspace<W, T>`): añadir, seleccionar, ciclar, reordenar, cerrar, sacar a otra ventana. Mover una pestaña solo mueve su `SessionId`. | No |
| `src/tab_bar.rs` | Barra de pestañas (icono del panel lateral, clic, arrastre, clic derecho/central, `×`, `+`) y, a la derecha, la flecha del menú de Termita (`MenuItem`: Configuración, Plugins, Acerca de; «Configuración» y «Plugins» abren su panel derecho —solo uno abierto a la vez—, «Acerca de» abre el diálogo de `about.rs`). Ancho de pestaña y alto de barra llegan como `TabSize` (ajustes). El botón del panel lateral solo aparece si hay algún plugin de panel activo. `tab_strip` calcula el sitio de las pestañas (si cambian los anchos de la barra, actualízalo). `TerminalJoin` calcula, a partir de la parte visible de la pestaña activa, cómo cae esta sobre el terminal: las curvas que la unen a él (`Flares` en la barra; `panel_fillets` sobre el cuerpo si la pestaña asoma sobre un panel) y el radio de las esquinas superiores del terminal. Colores derivados de la paleta. | Sí |
| `src/tab_strip.rs` | Tira desplazable de pestañas. `TabStrip`: geometría pura a partir del ancho de cada pestaña dibujada, huecos de las cerradas incluidos (sus índices son los de la barra, no los del `Workspace`; parte visible, puesto de una pestaña arrastrada, deslizador, velocidad al arrastrar hasta un extremo). `strip`: widget que coloca las pestañas según el desplazamiento que le da la app, atiende la rueda y el deslizador (solo si no caben) y publica `TabsScrolled` y `TabPressed`. El desplazamiento vive en `WindowState` (`tab_scroll`; `sync_tab_scroll` lo limita y muestra la activa al cambiar) y el arrastre, en `Drag` (`reorder_dragged`). | Sí |
| `src/motion.rs` | Animaciones de pestañas y paneles, lógica sin dibujo sobre `iced::Animation`. El modelo cambia al instante y aquí solo vive lo que se ve mientras tanto: `TabMotion` (pestañas que se despliegan y huecos `Ghost` de las cerradas o sacadas; `arrange` los mezcla para la barra). Vive por ventana en `WindowState` (`sync_motion` tras cada mensaje); la vista usa `Termita::now`, y solo se piden frames (`window::frames`) mientras algo se mueve. Duración: `[ui] animation_duration`. | Solo `Animation` |
| `src/reveal.rs` | Widget `Reveal`: coloca el contenido con su ancho final y lo recorta a un hueco de otro ancho. Lo usan los rótulos de las pestañas, los paneles y el terminal, que así recibe un solo cambio de tamaño (no un `SIGWINCH` por frame). Lo que se está yendo no recibe eventos. Las capas del renderizador no heredan el recorte: quien abra una con `with_layer` debe recortarla al `viewport` (`clip_sides` en `terminal_view.rs`). | Sí |
| `src/panel_resize.rs` | Ancho de los paneles laterales. `handles`: capa transparente sobre el cuerpo de la ventana que atiende al borde de cada panel abierto (arrastrar; doble clic = ancho de fábrica) y publica `Message::PanelResize`. Límites puros en `fit` y `drag_width`. Mientras se arrastra, el ancho vive en `panel_drag` de `WindowState` y el terminal conserva su tamaño (un solo `SIGWINCH`, al soltar); después se guarda en `Settings` (`sidebar_width`, `right_panel_width`), común a todas las ventanas. El ancho efectivo lo da `Termita::panel_width`. | Sí |
| `src/window_frame.rs` | Marco propio: las ventanas se abren sin decoración del sistema (`decorations: false`). Botones de minimizar, maximizar y cerrar (`controls`, extremo derecho de la barra), hueco de la barra que mueve la ventana (`drag_area`; doble clic la maximiza) y capa transparente sobre toda la ventana que la redimensiona desde los bordes (`resize_edges`; desactivada si está maximizada). Publican `Message::Frame(window, FrameAction)`; `maximized` en `WindowState` se consulta en cada cambio de tamaño. Esquinas redondeadas (`[window] corner_radius`): ventana transparente, un fondo redondeado del color de la barra en `Termita::view`, que pinta también el margen (`[window] margin`) que separa todo el contenido del borde; sin margen, la barra, el terminal y los paneles redondean la esquina que tocan. Quien calcule posiciones en la ventana (menús, tamaño del terminal) debe sumar `window_margin()`; rectas al maximizar y donde no hay transparencia (`transparency_supported`: solo Wayland por software). | Sí |
| `src/translucency.rs` | `Translucency`: opacidad de la barra, los paneles y el margen (`Setting::Opacity`), lógica pura. Solo el fondo general de `Termita::view` lleva la opacidad (`frame`); lo que va encima con su mismo color no se pinta (`same`) y lo que se distingue algo de él lleva un tinte (`tint`), para no sumar capas. Con 100 % devuelve los colores opacos de siempre. Terminal, pestaña activa o arrastrada, menús y diálogos son siempre opacos. | Solo `Color` |
| `src/background_blur.rs` | Desenfoque del fondo con `ext-background-effect-v1` sobre la conexión de `winit` (la opción `blur` de `iced` usa un protocolo que KWin ya no anuncia). `region` calcula la zona con las esquinas recortadas (pura). `apply` solo puede llamarse desde `window::run`: cambiar la región de una superficie destruida es un error de protocolo que cierra todas las ventanas. `Termita::sync_blur` lo pide tras cada mensaje en las ventanas cuya forma cambió (`blur` en `WindowState`); `forget`, al cerrarse. | Sí |
| `vendor/softbuffer/` | Copia de `softbuffer` 0.4.8 (`[patch.crates-io]`) con búferes `Argb8888` en Wayland; sin ella no hay transparencia por software. Ver su `TERMITA.md` antes de actualizar `iced`. | — |
| `src/about.rs` | Diálogo «Acerca de Termita», centrado sobre la ventana (`about` en `WindowState`): logo, versión y licencia (de `Cargo.toml`). El logo se dibuja con `canvas` a partir de las formas de `assets/termita.svg`: si cambia el icono, actualízalo también aquí. Sin sombra: por software, iced la repinta sin recortar y oscurece el contenido. | Sí |
| `src/sidebar.rs` | Panel lateral izquierdo con una pestaña por plugin activo (`SidebarTab`: Carpetas, Historial; la elegida vive por ventana). Historial: filas resaltadas al pasar el ratón; clic → `Message::InsertCommand` (escribe el comando sin ejecutarlo); disquete en la cabecera → `Message::ExportHistory`. Carpetas: cabecera (`↑` subir raíz, `⟳` refrescar), lista desplazable del árbol (archivo: doble clic → `TreeFileDoubleClicked`, escribe la ruta con `Session::insert_path`; Ctrl + clic → `xdg-open`, Ctrl seguido con `ModifiersChanged`), menú contextual (`MenuTarget`: carpeta o archivo; las entradas son `TreeAction` (`FILE` o `FOLDER`, esta tras «Entrar en la carpeta»), que ejecuta `run_tree_action` en `app.rs`; se dibuja con `stack` + `pin` en `app.rs`) e icono `canvas` del botón que lo abre/cierra. Su estado (abierto, árbol, menú) vive por ventana en `app.rs`. | Sí |
| `src/plugins.rs` | Registro de plugins incorporados (`Plugin::ALL`: `Folders`, `History`, `Themes`, `Fonts`, `BlockStyles` y `Links`, activos por defecto; `CursorTrail` y `PowerType`, inactivos) y `PluginStates` (activos/inactivos, tema, fuente y estilo de bloques elegidos), guardado por la app en `~/.config/termita/plugins.toml`. | No |
| `src/plugin_panel.rs` | Panel lateral derecho con pestañas (`PanelTab`): «Plugins» (interruptores), «Temas» (buscador por nombre y lista con muestras de color; mientras el buscador tiene el foco, `theme_search_focused` en `WindowState`, las teclas no van a la shell; solo con el plugin `Themes`) «Fuentes» (nombre y muestra escritos en cada fuente; solo con el plugin `Fonts`) y «Bloques» (muestra de cada estilo de bloques dibujada con `container`; solo con el plugin `BlockStyles`) y «Tienda» (siempre; la dibuja `store_panel.rs`). Las pestañas que no caben pasan a otra línea. «Temas» solo crea las filas visibles (`visible_range`). Se abre desde «Plugins» del menú de Termita. Apertura y pestaña por ventana; plugins y tema son globales. | Sí |
| `src/settings_panel.rs` | Panel lateral derecho de configuración (`SettingsTab`): «Apariencia» (deslizador y `−`/`+` por `Setting`, `↺` vuelve a `config.toml`; las secciones «Estela del cursor» y «Power type» solo con su plugin activo) y «Atajos» (combinación de cada `Action`; clic → la ventana espera la próxima tecla, `capturing` en `WindowState`; Escape cancela, Retroceso quita el atajo). «Restablecer todo» al pie. | Sí |
| `src/settings.rs` | `Settings`: cambios del menú (tamaño de fuente, padding, ancho/alto de pestañas, estela del cursor —`Setting::TRAIL`, base en `[cursor_trail]`; partículas —`Setting::POWER`, base en `[power_type]`—; atajos) encima de `config.toml`, guardados en `~/.config/termita/settings.toml`. `Setting` con rango/paso; `bind` libera la combinación si otra acción la tenía. | No |
| `src/keybindings.rs` | `Action` (acciones reasignables), `KeyCombo` (`"ctrl+shift+t"` ↔ tecla pulsada, con `to_latin` para distribuciones no latinas) y `Keymap` por capas: fábrica ← `[keybindings]` de `config.toml` ← `settings.toml`. `Alt+1…9` y `Ctrl+RePág/AvPág` quedan fijos en `app.rs`. | Solo tipos de teclado |
| `src/themes.rs` | Temas de colores: incorporados (el primero, «Predeterminado», son los `[colors]` de `config.toml`) y `*.toml` de `~/.config/termita/themes/` (`ThemeEntry`: válido o roto con su error), más los de la tienda en `themes/gogh/` (`ThemeId::Gogh`). La app guarda la paleta efectiva aparte de `config.colors`. `read_toml_dir`, `short_error` y `stem` los reutiliza `block_styles.rs`. | No |
| `src/gogh.rs` | Temas de Gogh para la tienda: descarga de `data/themes.json` con el `curl` del sistema (`fetch`, avisa del avance y se corta si nadie escucha), traducción (`translate`; omite los mal formados) e instalación en `~/.config/termita/themes/gogh/` (`install` escribe una carpeta nueva y la intercambia; conserva los que ya no están en el catálogo). La prueba con la red real está ignorada: `cargo test -- --ignored gogh_real`. | No |
| `src/store.rs` | `Store`: etapas del asistente de la tienda (`Stage`, `Step`), selección y búsqueda. Global, no por ventana; `run` numera las ejecuciones para descartar los avisos de una cancelada. La app ejecuta el trabajo en un hilo (`store_work`). | No |
| `src/store_panel.rs` | Pestaña «Tienda» del panel derecho: ficha de los temas de Gogh, lista de pasos y pantalla de elegir (buscador, casillas; solo crea las filas visibles con `visible_range`). | Sí |
| `src/block_styles.rs` | Estilos de los bloques de comandos (Hito 11), lógica pura: `BlockShape` (`Bar`, `Bubble`), `BlockStyle` (radio, borde, relleno, separación, etiqueta, colores opcionales; `status_color` resuelve el color del estado contra la paleta), incorporados («Barra lateral», el predeterminado; «Globo»; «Globo relleno») y `*.toml` de `~/.config/termita/block_styles/` (`BlockStyleEntry`, valores fuera de rango = roto). La app guarda el estilo efectivo y lo pasa a `TerminalView`. | No |
| `src/links.rs` | Enlaces del plugin `Links`, lógica pura: `find_urls`/`url_at` reconocen URL escritas (`http(s)`, `ftp`, `file`, `mailto`; quitan la puntuación final y los paréntesis sin pareja), `is_openable` filtra los esquemas de los hipervínculos OSC 8 (las marcas `termita-block:` no se abren) y `Link` guarda sus tramos en el grid. `Session::link_at` arma la línea lógica (filas unidas por `WRAPLINE`); `TerminalView` publica el enlace bajo el puntero con Ctrl (`LinkHover`, `TerminalPaint` lo subraya en la capa superior) y Ctrl + clic lo abre (`OpenLink` → `xdg-open` en `app.rs`). | No |
| `src/power_type.rs` | Partículas del plugin `PowerType`, lógica pura: `Particles` (posición analítica con gravedad, alfa que cae con la edad, tope `MAX_PARTICLES`). | No |
| `src/fonts.rs` | Fuentes del plugin `Fonts`: familias monoespaciadas con letras, leídas de la base de fuentes que ya carga `iced` (`iced::advanced::graphics::text::font_system()`), y `font_for`, que reserva cada nombre `'static` una sola vez. La app vuelve a medir `CellMetrics` al cambiar de fuente; `TerminalView` publica `Resized` si cambian las medidas. | Solo para leer las fuentes y crear `Font` |
| `src/blocks.rs` | Bloques de comandos (Hito 8), lógica pura: fish abre un hipervínculo OSC 8 `termita-block:<n>` antes de cada prompt y lo cierra al ejecutar (`FISH_INTEGRATION`), así el prompt y la orden quedan marcados en el grid y las marcas se desplazan y recortan con el texto. `build` reconstruye los `Block` (prompt, orden, salida) a partir de las filas marcadas; `previous`/`next` deciden el salto; `Finished` (código y duración) llega con la marca de fin de comando. | No |
| `src/history.rs` | Historial de comandos (plugin `History`): registra cada `SessionEvent::CommandFinished` con fecha (`jiff`, hora local) y estado de salida; se añade a `~/.local/share/termita/history.tsv`. `export_to` escribe una copia legible (script de `fish`) en la carpeta de documentos. | No |
| `src/file_tree.rs` | Árbol de carpetas: raíz = cwd de la shell (o la que se suba con `go_up`), lectura perezosa con `ignore` (ocultos/`.gitignore`), carpetas expandidas, selección, `follow(cwd)`, `relative_path` (relativa a la cwd, con `..` si queda fuera). | No |
| `src/terminal_view.rs` | `terminal()` apila dos widgets: `TerminalView` (`canvas` sin dibujo: solo ratón y `Resized`) y encima `TerminalPaint`, que dibuja el grid (tramos de texto, fondos agrupados por color, subrayados, selección, cursor) con `fill_quad`/`fill_text` del renderizador. No usar el texto del `canvas`: en iced 0.14 lleva recorte infinito y, por software, rehace una máscara del tamaño de la ventana por tramo. `TerminalPaint` recorta cada tramo a sus celdas y, si cambia el contenido (huella de lo dibujado), alarga su capa unos px (ciclo de 8, por la edad del buffer) para que iced repinte el terminal en una sola zona en vez de cientos (diff por índice). `TerminalView` publica `Resized` cuando cambia su tamaño o la sesión mostrada, y traduce el ratón en `SelectionEvent` (clic/doble/triple, arrastre) o, si el programa pidió el ratón (`TermMode::MOUSE_MODE`, p. ej. `btop`), en reportes xterm para el PTY (`on_input`; Shift lo salta para seleccionar). En la pantalla alternativa sin reporte, la rueda envía flechas (modo 1007). Marca los bloques visibles según el `BlockStyle`: barra verde/roja o globo (`Command::RoundRect`, un quad con borde y radio por bloque visible; recorta las filas en blanco de los extremos y se mete en parte en ellas, `BubbleEdge`; asoma al padding, a los lados y sobre la primera fila, hasta `BUBBLE_SIDE` px o `BUBBLE_SHARE` del padding, para no pegarse al borde; por eso la capa se ensancha), fondo del bloque con foco, etiqueta de estado y duración si hay hueco; nada en la pantalla alternativa. Estela del cursor (plugin `CursorTrail`): `TerminalPaint::update` detecta en cada `RedrawRequested` un salto de más de 2 celdas en el grid (no al desplazarse ni al cambiar de sesión) y pide frames mientras dura; la estela va en la capa superior y fuera de la huella, para no repintar el terminal entero en cada frame. `CellMetrics` mide la celda de la fuente. Power type (plugin `PowerType`): `TerminalPaint::update` ve subir `Session::keystrokes` de la misma sesión (`burst_due`) y suelta `Particles` en la celda del cursor (ninguna en la pantalla alternativa); se dibujan en la capa superior, fuera de la huella, y solo se piden frames mientras quedan partículas vivas. | Sí |
| `src/session.rs` | `Session`: PTY + `Term` de alacritty + hilo de E/S. Selección en coordenadas de pantalla (`ViewportCell`) convertida a coordenadas del grid; directorio de trabajo de la shell (`/proc/<pid>/cwd`); `change_directory` escribe un `cd` citado e `insert_command` pega un comando del historial, ambos solo si la shell está en primer plano (`tpgid` de `/proc/<pid>/stat`). Bloques: `row_block` lee la marca de una fila, `jump_to_block` desplaza la vista y fija el bloque con foco, `click_block` lo fija con un clic simple sin arrastre (`SelectionEvent::Finish { click }`) (escribir lo suelta), `block_output` copia la salida del bloque con foco o del último terminado; el `EventProxy` guarda el estado de cada bloque. Envía `SessionEvent` por un canal `futures`. Contesta por sí misma las consultas que solo necesitan respuesta al PTY (`PtyWrite`, tamaño). `note_keystroke`/`keystrokes`: contador de teclas que la app envía al PTY (pegar no cuenta). | No |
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
- En KDE no hay `hyprctl`: se puede usar un compositor aparte con `dbus-run-session kwin_wayland --virtual --socket <nombre> --exit-with-session target/release/termita` y capturarlo con `org.kde.KWin.ScreenShot2` (`KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1`). No usar `window::screenshot` de iced para comprobar animaciones: omite los textos que acaban de cambiar.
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
- Mantener actualizado `HITOS.md` al completar tareas de un hito. El `README.md` es para usuarios: documenta ahí las funciones nuevas, sin mencionar hitos.
- Commits: no añadir la línea `Co-Authored-By` (ni ninguna otra atribución a Claude) en los mensajes de commit ni en los PR.

## Entrega de cambios

Al terminar cada cambio, sin esperar a que se pida:

1. Trabajar en una rama aparte, nunca directamente en `main`.
2. Comprobar que pasan `cargo fmt --check`, `cargo clippy -- -D warnings` y `cargo test`, y hacer commit de todo en esa rama.
3. Hacer merge de la rama a `main` y subir `main` al remoto (`git push origin main`).
4. Ejecutar `make install` para dejar instalada la versión nueva en este equipo.

Si las comprobaciones fallan o el merge tiene conflictos que no sean triviales, parar y avisar antes de seguir.
