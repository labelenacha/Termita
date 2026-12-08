# Plugin de temas — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pestaña «Temas» en el panel lateral derecho que lista temas incorporados y archivos `*.toml` de `~/.config/termita/themes/`, y aplica el elegido a toda la interfaz al instante.

**Architecture:** Un módulo puro `themes.rs` (sin `iced`) define temas, los lee y resuelve. `PluginStates` guarda el plugin `Themes` y el tema elegido. `Termita` guarda una paleta efectiva (`colors`) separada de `config.colors`, y todas las vistas leen esa. `plugin_panel.rs` gana pestañas Plugins/Temas.

**Tech Stack:** Rust, `iced` (vistas), `serde` + `toml` (archivos), `directories` (rutas). Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-08-plugin-temas-design.md`

## Global Constraints

- Sin dependencias nuevas (no `notify`).
- Sin `unwrap()`/`expect()` en código de producción; errores con `anyhow`.
- `cargo fmt`, `cargo clippy -- -D warnings` y `cargo test` limpios al final de cada tarea.
- Textos de interfaz en español, como el resto de la app.
- Commits: solo cuando la usuaria lo pida; nunca con `Co-Authored-By` ni atribución a Claude.
- Los temas solo cambian colores (no fuentes).

## Review Focus

1. La carpeta `themes/` no existe → la pestaña lista solo los incorporados, sin errores ni avisos molestos.
2. Archivos que no son `*.toml` (o subcarpetas) en `themes/` → se ignoran.
3. El tema guardado ya no existe o está roto al arrancar → «Predeterminado», aviso en el log, la elección guardada se conserva.
4. Se edita el archivo del tema activo y se pulsa `⟳` → se reaplica con los colores nuevos; si ahora está roto, se mantiene la paleta actual y se avisa en el log.
5. Un archivo de tema con campos desconocidos o colores mal escritos → aparece como roto con el motivo, nunca aplica una paleta a medias.

---

### Task 1: Módulo `themes.rs`

**Files:**
- Create: `src/themes.rs`
- Modify: `src/main.rs` (añadir `mod themes;`)

**Interfaces:**
- Consumes: `config::{ColorScheme, Rgb}`.
- Produces:
  - `pub enum ThemeId { Builtin(&'static str), File(String) }` — `Debug, Clone, PartialEq, Eq`.
    - `pub fn key(&self) -> String` → `"builtin:<id>"` / `"file:<nombre-de-archivo>"`.
    - `pub fn from_key(key: &str) -> Option<ThemeId>` (`Builtin` solo si el id existe en los incorporados).
    - `pub const DEFAULT: ThemeId = ThemeId::Builtin("default")`.
  - `pub struct Theme { pub id: ThemeId, pub name: String, pub colors: ColorScheme }`.
  - `pub enum ThemeEntry { Valid(Theme), Broken { id: ThemeId, name: String, error: String } }` con `pub fn id(&self) -> &ThemeId` y `pub fn name(&self) -> &str`.
  - `pub fn builtins(default_colors: &ColorScheme) -> Vec<Theme>`.
  - `pub fn parse_theme_file(file_name: &str, text: &str) -> anyhow::Result<Theme>`.
  - `pub fn themes_dir() -> Option<PathBuf>` (`~/.config/termita/themes`).
  - `pub fn scan_dir(dir: &Path) -> Vec<ThemeEntry>`.
  - `pub fn load_all(default_colors: &ColorScheme, dir: Option<&Path>) -> Vec<ThemeEntry>` = incorporados (como `Valid`) + `scan_dir`.
  - `pub fn find<'a>(entries: &'a [ThemeEntry], id: &ThemeId) -> Option<&'a Theme>` (solo `Valid`).

Incorporados, en este orden: `default` «Predeterminado» (= `default_colors`, los `[colors]` de `config.toml`), `nord` «Nord», `gruvbox-dark` «Gruvbox oscuro», `solarized-light` «Solarized claro». Los valores hex salen de las paletas publicadas de cada proyecto (todas de licencia libre); `cursor` y `selection_background` a elección del implementador dentro de la paleta.

- [ ] **Step 1: Escribir los tests (en `#[cfg(test)] mod tests` de `src/themes.rs`)**

```rust
#[test]
fn clave_ida_y_vuelta() {
    for id in [ThemeId::DEFAULT, ThemeId::Builtin("nord"), ThemeId::File("mio.toml".into())] {
        assert_eq!(ThemeId::from_key(&id.key()), Some(id));
    }
    assert_eq!(ThemeId::DEFAULT.key(), "builtin:default");
    assert_eq!(ThemeId::from_key("builtin:no-existe"), None);
    assert_eq!(ThemeId::from_key("basura"), None);
}

#[test]
fn predeterminado_usa_los_colores_de_config() {
    let mut colors = ColorScheme::default();
    colors.background = Rgb::new(1, 2, 3);
    let themes = builtins(&colors);
    assert_eq!(themes[0].id, ThemeId::DEFAULT);
    assert_eq!(themes[0].name, "Predeterminado");
    assert_eq!(themes[0].colors, colors);
    assert_eq!(themes.len(), 4);
}

#[test]
fn archivo_con_nombre_y_colores_parciales() {
    let theme = parse_theme_file("mio.toml", "name = \"Mío\"\n[colors]\nbackground = \"#000000\"\n").unwrap();
    assert_eq!(theme.id, ThemeId::File("mio.toml".into()));
    assert_eq!(theme.name, "Mío");
    assert_eq!(theme.colors.background, Rgb::new(0, 0, 0));
    assert_eq!(theme.colors.foreground, ColorScheme::default().foreground);
}

#[test]
fn sin_nombre_usa_el_del_archivo() {
    assert_eq!(parse_theme_file("oceano.toml", "").unwrap().name, "oceano");
}

#[test]
fn rechaza_campos_desconocidos_y_colores_invalidos() {
    assert!(parse_theme_file("a.toml", "otro = 1").is_err());
    assert!(parse_theme_file("a.toml", "[colors]\nbackground = \"rojo\"").is_err());
    assert!(parse_theme_file("a.toml", "[colors]\nbrillo = \"#000000\"").is_err());
}

#[test]
fn carpeta_inexistente_no_da_temas() {
    assert!(scan_dir(Path::new("/no/existe/termita-themes")).is_empty());
}

#[test]
fn lee_la_carpeta_ordenada_ignorando_lo_que_no_es_toml() {
    // carpeta temporal con: b.toml (válido), a.toml (roto), notas.txt, sub/ (carpeta)
    // → [Broken a.toml, Valid b.toml], ids File("a.toml"), File("b.toml");
    // el Broken lleva name "a" y un error no vacío.
}

#[test]
fn find_solo_devuelve_temas_validos() {
    // load_all con la carpeta del test anterior: find(DEFAULT) es Some,
    // find(File("a.toml")) es None, find(File("b.toml")) es Some.
}
```

- [ ] **Step 2: Ejecutar `cargo test themes` → falla (no compila: el módulo no existe).**

- [ ] **Step 3: Implementar `src/themes.rs` con las interfaces de arriba.**
  - `parse_theme_file` deserializa a un `#[serde(deny_unknown_fields)] struct ThemeFile { name: Option<String>, #[serde(default)] colors: ColorScheme }`. `ColorScheme` ya tiene `#[serde(default, deny_unknown_fields)]`, así que los colores parciales y los campos desconocidos se resuelven solos.
  - `scan_dir`: si `read_dir` falla con `NotFound`, `Vec::new()`; con otro error, aviso en el log y vacío. Solo entradas que son archivos con extensión `toml`, ordenadas por nombre. Si no se puede leer o parsear → `Broken` con `name` = nombre sin extensión y `error` = `format!("{err:#}")`.

- [ ] **Step 4: Ejecutar `cargo test themes` → pasan; `cargo clippy -- -D warnings` limpio (puede hacer falta `#[allow(dead_code)]` temporal hasta la Tarea 3; quitarlo allí).**

---

### Task 2: Plugin `Themes` y tema guardado en `PluginStates`

**Files:**
- Modify: `src/plugins.rs`

**Interfaces:**
- Consumes: `themes::ThemeId` (`key`, `from_key`, `DEFAULT`).
- Produces:
  - `Plugin::Themes` (id `"themes"`, nombre «Temas», descripción «Paletas de colores incorporadas y de ~/.config/termita/themes/, en el panel derecho.», activo por defecto). `Plugin::ALL` pasa a tener 3.
  - `PluginStates::theme(&self) -> ThemeId` (`DEFAULT` si no hay o la clave no se reconoce).
  - `PluginStates::set_theme(&mut self, id: &ThemeId)`.

En `plugins.toml` se guarda como `theme = "file:mio.toml"` en la raíz. El campo `theme: Option<String>` va **antes** de `enabled` en el struct, para que `toml` escriba el valor suelto antes de la tabla `[enabled]`. Se guarda la clave en texto (no `ThemeId`) para no perder una elección que hoy no se reconoce.

- [ ] **Step 1: Escribir los tests**

```rust
#[test]
fn temas_activo_por_defecto() {
    assert!(PluginStates::default().is_enabled(Plugin::Themes));
}

#[test]
fn tema_por_defecto_y_guardado() {
    let mut states = PluginStates::default();
    assert_eq!(states.theme(), ThemeId::DEFAULT);
    states.set_theme(&ThemeId::File("mio.toml".into()));
    states.set_enabled(Plugin::Folders, false);
    let text = states.to_toml().unwrap();
    assert!(text.contains("theme = \"file:mio.toml\""));
    let back = PluginStates::from_toml(&text).unwrap();
    assert_eq!(back.theme(), ThemeId::File("mio.toml".into()));
    assert!(!back.is_enabled(Plugin::Folders));
}

#[test]
fn clave_de_tema_desconocida_da_el_predeterminado() {
    let states = PluginStates::from_toml("theme = \"builtin:ya-no-existe\"\n").unwrap();
    assert_eq!(states.theme(), ThemeId::DEFAULT);
    assert!(states.to_toml().unwrap().contains("builtin:ya-no-existe"));
}
```

- [ ] **Step 2: `cargo test plugins` → falla (no compila).**
- [ ] **Step 3: Implementar.** Añadir los brazos de `Plugin::Themes` en los `match` de `plugins.rs`; en `app.rs::set_plugin_enabled` añadir de momento `Plugin::Themes => {}` (la Tarea 3 lo completa).
- [ ] **Step 4: `cargo test` → pasan todos; clippy limpio.**

---

### Task 3: Paleta efectiva, pestañas del panel derecho y lista de temas

**Files:**
- Modify: `src/app.rs`, `src/plugin_panel.rs`, `README.md`, `CLAUDE.md`

**Interfaces:**
- Consumes: Tareas 1 y 2.
- Produces (en `plugin_panel.rs`):
  - `pub enum PanelTab { Plugins, Themes }` — `Debug, Clone, Copy, PartialEq, Eq`.
  - `pub struct PanelContent<'a> { pub tab: PanelTab, pub states: &'a PluginStates, pub themes: &'a [ThemeEntry], pub active_theme: &'a ThemeId }`.
  - `pub fn view<'a>(window: window::Id, content: PanelContent<'a>, scheme: &ColorScheme) -> Element<'a, Message>`.
- Mensajes nuevos en `app::Message`:
  - `PluginPanelTabSelected(window::Id, PanelTab)`
  - `RefreshThemes`
  - `ApplyTheme(ThemeId)`

**Estado en `Termita`:** `colors: ColorScheme` (paleta efectiva), `themes: Vec<ThemeEntry>`. **En `WindowState`:** `plugin_panel_tab: PanelTab` (por defecto `Plugins`).

Comportamiento:
- `boot`: `themes = load_all(&config.colors, themes_dir().as_deref())`. Si `Themes` está activo y `find(&themes, &plugins.theme())` da tema, `colors` = sus colores; si no, `config.colors` (y si el guardado no era `DEFAULT`, `tracing::warn!`).
- **Todas** las lecturas de `self.config.colors` en `app.rs` pasan a `self.colors`.
- `ApplyTheme(id)`: si `find` lo encuentra, `colors` = sus colores, `plugins.set_theme(&id)` y se guarda (aviso en el log si falla). Si no, nada.
- `RefreshThemes`: recargar `themes`. Si el tema activo sigue válido, reaplicar sus colores (así se ven las ediciones del archivo); si no, mantener `colors` y avisar en el log.
- `PluginPanelTabSelected(w, PanelTab::Themes)` también recarga los temas (como `RefreshThemes`).
- `set_plugin_enabled(Themes, false)`: `colors = config.colors.clone()` y las ventanas en `PanelTab::Themes` vuelven a `Plugins`. `(Themes, true)`: reaplicar `plugins.theme()` si es válido.
- Vista del panel: la cabecera pasa de «PLUGINS» a un selector de pestañas con el mismo aspecto que el del panel izquierdo (`sidebar.rs`, `tab_button`/`row_style`), «PLUGINS» y «TEMAS» (esta solo con el plugin activo), más `⟳` (`Message::RefreshThemes`, solo en Temas) y `×`.
- Fila de tema: botón de ancho completo con el nombre, debajo una tira de 9 cuadritos (fondo + `normal[0..8]`) hechos con `container`s de color, y el origen en texto atenuado («incorporado» / el nombre del archivo). El tema activo con el fondo de selección de la fila (como la pestaña activa del panel izquierdo). Una fila `Broken` sin `on_press`, con el nombre atenuado y el error debajo, en una o dos líneas.

- [ ] **Step 1: Implementar el estado, los mensajes y el `update` descritos arriba en `app.rs`, y quitar los `#[allow(dead_code)]` de la Tarea 1.**
- [ ] **Step 2: Implementar `PanelTab`, `PanelContent` y la vista en `plugin_panel.rs`; conectar desde `app.rs::view`.**
- [ ] **Step 3: `cargo fmt && cargo clippy -- -D warnings && cargo test` → todo limpio.**
- [ ] **Step 4: Probar en la ventana real (ver CLAUDE.md, «Probar en la ventana real").** Crear `~/.config/termita/themes/prueba.toml` (válido) y `roto.toml` (`[colors]\nbackground = "rojo"`), lanzar `target/debug/termita` y capturar con `grim`. Los clics (abrir el menú → Plugins, pestaña Temas, elegir tema, `⟳`) no se pueden simular con `hyprctl`: pedir a la usuaria que los pruebe y confirme: el tema se aplica a terminal, pestañas y paneles; el roto sale atenuado con su error; tras reiniciar se recuerda el tema; desactivar el plugin vuelve a Predeterminado. Al terminar, borrar los dos archivos de prueba solo si los creó esta tarea.
- [ ] **Step 5: Documentación.** README: en el Hito 5 marcar «Temas (colores, fuentes)» como parcialmente hecho (anotar que las fuentes faltan) y añadir una sección «Temas» con la carpeta y el formato del archivo (ejemplo `toml` **después** del bloque de `config.toml`: el test `el_ejemplo_del_readme_es_valido` lee el primer bloque `toml`). CLAUDE.md: fila de `src/themes.rs` en la tabla de módulos y actualizar las de `plugins.rs` y `plugin_panel.rs`.
- [ ] **Step 6: `cargo test` de nuevo (el test del README) → pasa.**
