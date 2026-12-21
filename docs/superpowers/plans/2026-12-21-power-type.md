# Plugin «Power type» Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Cada tecla escrita suelta una explosión de partículas en la celda del cursor, con el plugin activo y ajustes en Configuración → Apariencia.

**Architecture:** Lógica pura de partículas en `src/power_type.rs` (posición analítica: origen + v·t + ½·g·t², sin pasos). `Session` cuenta las pulsaciones que la app envía al PTY; `TerminalPaint::update` ve el contador subir y suelta una explosión en el cursor; las partículas se dibujan en la capa superior fuera de la huella, como la estela del cursor (commit `7f67f7c`, el modelo a copiar).

**Tech Stack:** Rust, `iced` 0.14, `alacritty_terminal`, `serde`/`toml`. Sin dependencias nuevas (aleatoriedad con un xorshift propio).

**Spec:** `docs/superpowers/specs/2026-12-21-power-type-design.md`

## Global Constraints

- Plugin `Plugin::PowerType`, id `"power_type"`, nombre «Power type», inactivo por defecto.
- Color de las partículas: el del cursor del tema (`NamedColor::Cursor`, como `trail_cursor`).
- Sin temblor de pantalla ni contador de combo.
- Nada en la pantalla alternativa (`TermMode::ALT_SCREEN`); solo disparan las teclas que la app envía al PTY (no el pegado, ni los atajos de Termita, ni la salida de los programas).
- Partículas en la capa superior y fuera de la huella; frames pedidos solo mientras quedan partículas vivas.
- `cargo fmt`, `cargo clippy -- -D warnings` limpios; sin `unwrap()`/`expect()` en producción; commits sin `Co-Authored-By`.

## Review Focus

- Cambiar de pestaña o de ventana no suelta una explosión (el contador es por sesión: `seen` guarda `(SessionId, u64)`) → test en Task 3 (`ignora_cambio_de_sesion`).
- Escribir muy rápido no pasa de `MAX_PARTICLES` vivas → test en Task 1 (`tope_de_particulas`).
- Desactivar el plugin a mitad de una explosión borra las partículas en el frame siguiente (como `trail` con `None`) → comprobación manual en Task 3.
- En `vim`/`btop` no salen partículas → comprobación manual en Task 3.
- Ajustes al mínimo (1 partícula, vida 100 ms) siguen funcionando y las partículas caducadas se quitan → test en Task 1 (`caducan`).

---

### Task 1: Lógica de partículas

**Files:**
- Create: `src/power_type.rs` (declarar `mod power_type;` en `src/main.rs`)

**Interfaces:**
- Produces:
  - `pub const MAX_PARTICLES: usize = 400;`
  - `pub struct Particles` (`Default`), con `seed: u64` interno (semilla fija distinta de 0 en `Default`).
  - `pub fn spawn(&mut self, origin: (f32, f32), count: usize, speed: f32, now: Instant)` — `count` partículas en `origin` (px), velocidad de módulo `speed·[0.5, 1]` en ángulo hacia arriba ±70° respecto a la vertical; si se pasa de `MAX_PARTICLES` quita las más viejas.
  - `pub fn retain(&mut self, now: Instant, life: Duration)` — quita las de edad ≥ `life`.
  - `pub fn is_empty(&self) -> bool`
  - `pub fn clear(&mut self)`
  - `pub fn points(&self, now: Instant, life: Duration) -> impl Iterator<Item = (f32, f32, f32)> + '_` — `(x, y, alpha)` con `alpha = 1 − edad/life`; `y` crece hacia abajo con `GRAVITY = 900.0` px/s².

- [ ] **Step 1: Write the failing tests** (en `#[cfg(test)] mod tests` de `power_type.rs`)
  - `suelta_las_pedidas`: `spawn((10.0, 10.0), 12, 200.0, t0)` → `points(t0, 600ms).count() == 12`, y todas en `(10.0, 10.0)` con `alpha == 1.0`.
  - `salen_hacia_arriba_y_caen`: con `t0 + 50ms` todas tienen `y < 10.0`; con `t0 + 2s` y `life = 3s` todas tienen `y > 10.0`.
  - `caducan`: `retain(t0 + 600ms, 600ms)` → `is_empty()`; con `retain(t0 + 599ms, 600ms)` → no vacío.
  - `tope_de_particulas`: 100 × `spawn(…, 10, …)` → `points(…).count() == MAX_PARTICLES`.

- [ ] **Step 2: Run** `cargo test power_type` — Expected: FAIL (no compila: `Particles` no existe).

- [ ] **Step 3: Implement** `Particles` con un `Vec<Particle { origin, velocity, born: Instant }>` y un xorshift64 sobre `seed` para el ángulo y el módulo.

- [ ] **Step 4: Run** `cargo test power_type` — Expected: 4 passed.

- [ ] **Step 5: Commit** `git commit -m "Partículas del plugin Power type"` (solo `src/power_type.rs` y `src/main.rs`).

### Task 2: Plugin, configuración y ajustes

**Files:**
- Modify: `src/plugins.rs`, `src/config.rs`, `src/settings.rs`, `src/settings_panel.rs`, `src/app.rs` (solo `SettingsContent` y el `match` de cambio de plugin), `README.md`, `CLAUDE.md`

**Interfaces:**
- Produces:
  - `Plugin::PowerType` en `Plugin::ALL` (tras `CursorTrail`), `id() = "power_type"`, `name() = "Power type"`, descripción «Cada tecla escrita suelta una explosión de partículas.», `default_enabled() = false`.
  - `config::PowerTypeConfig { count: f32, life: f32, size: f32, force: f32 }` en `Config::power_type` (`[power_type]`), por defecto `10.0, 600.0, 3.0, 100.0`.
  - `Setting::{PowerCount, PowerLife, PowerSize, PowerForce}` y `Setting::POWER: [Setting; 4]`; etiquetas «Partículas por tecla», «Tiempo de vida», «Tamaño», «Fuerza»; unidades `"partículas"`, `"ms"`, `"px"`, `"%"`; rangos `(1,40,1)`, `(100,2000,50)`, `(1,8,1)`, `(10,300,10)`; campos `power_count/power_life/power_size/power_force` en `Settings`.
  - `SettingsContent::power: bool` — la sección «Power type» de Apariencia (mismo formato que «Estela del cursor») solo con el plugin activo; `Setting::POWER` excluido de la lista general.

- [ ] **Step 1: Write the failing tests**
  - `plugins.rs` `power_type_inactivo_por_defecto`: `!PluginStates::default().is_enabled(Plugin::PowerType)` y `from_toml("[enabled]\npower_type = true\n")` lo activa.
  - `config.rs` (junto a los tests existentes de parseo): `[power_type]\ncount = 20.0` → `config.power_type.count == 20.0` y `life == 600.0`.
  - `settings.rs`: `Setting::PowerLife.base(&Config::default()) == 600.0`.

- [ ] **Step 2: Run** `cargo test` — Expected: FAIL (no compila).

- [ ] **Step 3: Implement** siguiendo cada sitio que tocó `CursorTrail` / `Setting::Trail*` en `7f67f7c` (incluida la persistencia en `settings.toml` y el `match` exhaustivo de `app.rs`, donde `Plugin::PowerType => {}`). README: plugin en la hoja de ruta y bloque `[power_type]` en el ejemplo de `config.toml`; CLAUDE.md: añadir `PowerType` en `plugins.rs`, `Setting::POWER` en `settings.rs`/`settings_panel.rs` y la fila de `src/power_type.rs`.

- [ ] **Step 4: Run** `cargo test && cargo clippy -- -D warnings` — Expected: todo pasa, sin warnings.

- [ ] **Step 5: Commit** `git commit -m "Plugin Power type: interruptor y ajustes"`.

### Task 3: Disparar y dibujar las partículas

**Files:**
- Modify: `src/session.rs`, `src/app.rs`, `src/terminal_view.rs`

**Interfaces:**
- Consumes: `Particles` (Task 1); `Setting::Power*`, `Plugin::PowerType` (Task 2).
- Produces:
  - `Session::note_keystroke(&self)` / `Session::keystrokes(&self) -> u64` (un `AtomicU64`).
  - `terminal_view::PowerOptions { count: usize, life: Duration, size: f32, speed: f32 }` con `speed = force/100 · 300.0` px/s; `TerminalView::power_type: Option<PowerOptions>` y `TerminalPaint::power: Option<PowerOptions>`.
  - `Termita::power_options(&self) -> PowerOptions` (como `trail_options`).
  - En `PaintState`: `power: Particles` y `power_seen: Option<(SessionId, u64)>`.
  - Función pura `fn burst_due(seen: Option<(SessionId, u64)>, now: (SessionId, u64)) -> bool` en `terminal_view.rs`: `true` solo si es la misma sesión y el contador subió.

- [ ] **Step 1: Write the failing tests** (en `terminal_view.rs`)
  - `ignora_cambio_de_sesion`: `burst_due(Some((a, 5)), (b, 9)) == false`.
  - `dispara_al_subir`: `burst_due(Some((a, 5)), (a, 6)) == true`; `burst_due(Some((a, 6)), (a, 6)) == false`; `burst_due(None, (a, 3)) == false`.
  - `session.rs`: `note_keystroke` dos veces → `keystrokes() == 2`.

- [ ] **Step 2: Run** `cargo test` — Expected: FAIL (no compila).

- [ ] **Step 3: Implement**
  - `app.rs`, en el envío de teclas (`input::key_to_bytes`, ~línea 1014): `tab.session.note_keystroke()` junto a `write`. El pegado no cuenta.
  - `app.rs`, al construir `TerminalView`: `power_type: self.plugins.is_enabled(Plugin::PowerType).then(|| self.power_options())`.
  - `TerminalPaint::update` (tras la estela, mismo `RedrawRequested`): sin opciones → `clear()` y `power_seen = None`. Con opciones: si `burst_due` y no `ALT_SCREEN` y hay cursor visible (`trail_cursor()`), `spawn` en el centro de su celda; actualizar `power_seen`; `retain`; si no está vacío, `shell.request_redraw()`.
  - `draw`: junto a la estela, un `painter.rect` de `size × size` px centrado en cada punto, color del cursor con `a = alpha`, añadido a `painter.overlay`.

- [ ] **Step 4: Run** `cargo test && cargo clippy -- -D warnings && cargo fmt --check` — Expected: todo pasa.

- [ ] **Step 5: Comprobar en la ventana real** (ver «Probar en la ventana real» de CLAUDE.md): activar `power_type = true` en `~/.config/termita/plugins.toml` (guardar antes el original y restaurarlo), lanzar `target/debug/termita`, enviar varias teclas con `hyprctl dispatch … send_shortcut` y capturar con `grim` justo después: deben verse partículas junto al cursor. Abrir `vim`, escribir: sin partículas. Pedir al usuario que pruebe a desactivar el plugin a mitad de una explosión y a cambiar de pestaña.

- [ ] **Step 6: Commit** `git commit -m "Plugin Power type: partículas al escribir"`.
