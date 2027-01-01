# Barra y paneles translúcidos — plan de implementación

> **Para quien lo ejecute:** SUB-SKILL OBLIGATORIA: usa superpowers:subagent-driven-development o superpowers:executing-plans para seguir este plan tarea a tarea. Los pasos usan casillas (`- [ ]`).

**Objetivo:** que la barra de pestañas, los paneles y el margen de Termita dejen ver el escritorio desenfocado, con el terminal opaco.

**Arquitectura:** el fondo que `Termita::view` pinta bajo toda la ventana es el único que lleva la opacidad; la barra y los paneles dejan de pintar el suyo y lo que va encima usa tintes. `src/background_blur.rs` pide el desenfoque al compositor con `ext-background-effect-v1`, sobre la conexión Wayland que ya abrió `winit`.

**Stack:** Rust 2024, `iced` 0.14 (tiny-skia), `wayland-client` 0.31, `wayland-protocols` 0.32.

**Spec:** `docs/superpowers/specs/2027-01-01-transparencia-design.md`

## Restricciones globales

- Rama `transparencia-barra-paneles`. Commits en español, sin `Co-Authored-By` ni otra atribución.
- Con opacidad 100 no cambia ningún color respecto a la versión actual.
- Opacos siempre: terminal, pestaña activa, pestaña arrastrada, menús, diálogos, texto e iconos.
- Opacidad: 30–100 %, paso 5, de fábrica 100. Desenfoque: de fábrica `true`.
- Solo Wayland con dibujo por software; en otro caso, ventana opaca como ahora.
- Únicas dependencias nuevas: `wayland-client` (`system`) y `wayland-protocols` (`client`, `staging`), solo en Linux.
- Sin `unwrap()`/`expect()` en producción. Antes de cada commit: `cargo fmt --check`, `cargo clippy -- -D warnings` y `cargo test`.

## Puntos de atención

1. Cerrar una de varias ventanas, también desde el escritorio: las demás siguen vivas (tareas 1 y 4).
2. Compositor sin el protocolo o sin la capacidad `blur`: Termita arranca, translúcida y sin desenfoque (tarea 4).
3. Opacidad fuera de rango o no numérica en `config.toml` (`0`, `nan`): se ajusta a 30–100 (tarea 2).
4. Ventana más pequeña que sus esquinas, o de tamaño cero: la región no se sale ni falla (tarea 4).
5. Sacar una pestaña a otra ventana: la nueva también tiene desenfoque (tarea 4).

## Archivos

| Archivo | Cambio |
|---|---|
| `src/translucency.rs` | Nuevo. `Translucency`: colores de cada pieza según la opacidad. Lógica pura. |
| `src/background_blur.rs` | Nuevo. Región redondeada (pura) y protocolo Wayland. |
| `src/config.rs`, `src/settings.rs`, `src/settings_panel.rs` | Opción, ajuste y controles. |
| `src/window_frame.rs` | `rounded_corners_supported` → `transparency_supported`. |
| `src/app.rs`, `src/tab_bar.rs`, `src/sidebar.rs`, `src/plugin_panel.rs`, `src/store_panel.rs` | Pintado. |
| `Cargo.toml`, `README.md`, `CLAUDE.md`, `HITOS.md` | Dependencias y documentación. |

---

### Tarea 1: Prueba desechable del desenfoque

Responde a si se puede usar la superficie de `winit` sin romper nada. Su código **no** se conserva.

- [ ] **Paso 1:** crear la rama `prueba-desenfoque` desde `transparencia-barra-paneles` y añadir las dos dependencias.
- [ ] **Paso 2:** con valores fijos, pintar el fondo general al 70 %, quitar el de la barra y pedir desenfoque para toda la ventana desde `iced::window::run` al recibir `WindowOpened`. En `open_window`, cambiar `open.discard()` por `open.map(Message::WindowOpened)`. La conexión y la superficie se obtienen como en `vendor/softbuffer/src/backends/wayland/mod.rs` (`Backend::from_foreign_display`, `ObjectId::from_ptr`).
- [ ] **Paso 3:** lanzar `target/release/termita` con `WAYLAND_DEBUG=1`, guardando stderr en `target/`. Esperado: aparece `ext_background_effect_surface_v1…set_blur_region` seguido de un `wl_surface.commit`, sin `wl_display.error`.
- [ ] **Paso 4:** pedir al usuario que mire el resultado en su sesión y pruebe a redimensionar, maximizar, sacar una pestaña y cerrar una ventana con `×` y desde la barra de tareas. Esperado: se ve desenfocado y las demás ventanas siguen abiertas.
- [ ] **Paso 5:** anotar el resultado en la spec, en la rama `transparencia-barra-paneles`, y hacer commit solo de eso. La rama de prueba se borra con permiso del usuario.

**Si falla el paso 3 o el 4, parar y revisar el enfoque con el usuario.**

---

### Tarea 2: Opción y ajustes

**Archivos:** modificar y probar en `src/config.rs` y `src/settings.rs`; `README.md` (bloque TOML).

**Produce:**
- `WindowConfig { opacity: f32, blur: bool, .. }`
- `Setting::Opacity`
- `Settings::blur(&self, config: &Config) -> bool`, `set_blur(&mut self, on: bool, config: &Config)`, `reset_blur(&mut self)`, `is_blur_changed(&self) -> bool`

- [ ] **Paso 1: tests que fallan**

```rust
// config.rs
#[test]
fn parsea_la_transparencia() {
    let config = Config::from_toml("[window]\nopacity = 70\nblur = false").unwrap();
    assert_eq!((config.window.opacity, config.window.blur), (70.0, false));
    let fabrica = WindowConfig::default();
    assert_eq!((fabrica.opacity, fabrica.blur), (100.0, true));
}

// settings.rs
#[test]
fn la_opacidad_se_ajusta_a_los_limites() {
    for (texto, esperado) in [("0", 30.0), ("nan", 30.0), ("250", 100.0), ("72", 70.0)] {
        let config = Config::from_toml(&format!("[window]\nopacity = {texto}")).unwrap();
        assert_eq!(Settings::default().value(Setting::Opacity, &config), esperado);
    }
}

#[test]
fn el_desenfoque_se_cambia_guarda_y_restablece() {
    let config = Config::default();
    let mut settings = Settings::default();
    assert!(settings.blur(&config) && !settings.is_blur_changed());
    settings.set_blur(false, &config);
    let back = Settings::from_toml(&settings.to_toml().unwrap()).unwrap();
    assert!(!back.blur(&config) && back.is_blur_changed());
    settings.set_blur(true, &config); // igual que config.toml: no se guarda
    assert!(!settings.is_blur_changed());
    settings.set_blur(false, &config);
    settings.reset_blur();
    assert!(settings.blur(&config));
}
```

- [ ] **Paso 2:** `cargo test`. Esperado: no compila, faltan los campos y métodos.
- [ ] **Paso 3:** implementar. `Setting::Opacity`: etiqueta «Opacidad de la barra y los paneles», unidad `%`, rango `(30.0, 100.0, 5.0)`, base `config.window.opacity`; `ALL` pasa a 14. En `Settings`, `opacity: Option<f32>` y `blur: Option<bool>`, ambos antes de `keybindings`.
- [ ] **Paso 4:** en el bloque `[window]` del README, añadir `opacity = 100.0` y `blur = true` comentados como los demás (lo comprueba `el_ejemplo_del_readme_es_valido`).
- [ ] **Paso 5:** `cargo test`. Esperado: todo pasa.
- [ ] **Paso 6:** commit «Ajustes de opacidad y desenfoque».

---

### Tarea 3: Pintado translúcido

**Archivos:** crear `src/translucency.rs`; modificar `src/main.rs` (módulo), `src/window_frame.rs`, `src/app.rs`, `src/tab_bar.rs`, `src/sidebar.rs`, `src/plugin_panel.rs`, `src/settings_panel.rs`, `src/store_panel.rs`.

**Consume:** `Setting::Opacity` y los métodos de desenfoque de `Settings`.

**Produce:**

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Translucency { /* alfa, de 0 a 1 */ }
impl Translucency {
    pub const OPAQUE: Self;
    pub fn new(percent: f32) -> Self;
    pub fn is_opaque(self) -> bool;
    /// Fondo bajo toda la ventana: el único que lleva la opacidad.
    pub fn frame(self, base: Rgb) -> Color;
    /// Pieza del mismo color que ese fondo: no se pinta si es translúcido.
    pub fn same(self, base: Rgb) -> Option<Color>;
    /// Pieza algo distinta: `solid` si es opaco; si no, `toward` con alfa `t`.
    pub fn tint(self, solid: Rgb, toward: Rgb, t: f32) -> Color;
}
```

- `window_frame::transparency_supported() -> bool`
- `Termita::translucency(&self) -> Translucency`: `OPAQUE` si no hay transparencia.

- [ ] **Paso 1: tests que fallan** en `translucency.rs`

```rust
#[test]
fn opaco_conserva_los_colores() {
    let (base, otro) = (Rgb::new(20, 30, 40), Rgb::new(200, 210, 220));
    let t = Translucency::new(100.0);
    assert!(t.is_opaque());
    assert_eq!(t.frame(base), color(base));
    assert_eq!(t.same(base), Some(color(base)));
    assert_eq!(t.tint(base, otro, 0.05), color(base));
}

#[test]
fn translucido_aplica_la_opacidad_una_sola_vez() {
    let (base, otro) = (Rgb::new(20, 30, 40), Rgb::new(200, 210, 220));
    let t = Translucency::new(70.0);
    assert_eq!(t.frame(base), color(base).scale_alpha(0.7));
    assert_eq!(t.same(base), None);
    assert_eq!(t.tint(base, otro, 0.05), color(otro).scale_alpha(0.05));
}
```

- [ ] **Paso 2:** `cargo test translucency`. Esperado: falla la compilación.
- [ ] **Paso 3:** implementar `Translucency` y comprobar que pasan.
- [ ] **Paso 4: ventana** (`app.rs`, `window_frame.rs`). Renombrar la función; `window_settings().transparent` y el fondo transparente de `style()` dependen de `self.transparency`, no del radio. En `view`, `frame` usa `Translucency::frame`.
- [ ] **Paso 5: barra** (`tab_bar.rs`). `BarState` y su `Palette` reciben `translucency`. Fondo de la barra: `same(bar)`. Pestaña en segundo plano: `tint(inactive, scheme.background, 0.08 / 0.35)`, que da el mismo color sobre la barra. `tab_view` recibe `dragged: bool`; la activa y la arrastrada usan su color opaco. El menú de Termita no cambia.
- [ ] **Paso 6: paneles.** `sidebar::Palette` gana `translucency` (`OPAQUE` en `from_scheme`) y `with_translucency(self, Translucency) -> Self`. Las funciones `view` de `sidebar`, `plugin_panel` y `settings_panel` reciben `translucency` como último parámetro. Fondo del panel: `same(background)`. Tarjetas (`plugin_panel::card_style`, `settings_panel::card`): `tint(solid, text, 0.05)`, con `solid` el color actual. El menú contextual (`sidebar.rs:604`) y `about.rs` siguen opacos.
- [ ] **Paso 7: controles** (`settings_panel.rs`, `app.rs`). `SettingsContent` gana `transparency: bool`; sin ella se ocultan `Setting::Opacity` y el interruptor. La tarjeta «Desenfocar el fondo» va justo detrás de la de opacidad, con `toggler` y `plugin_panel::toggler_style` (hacerla `pub`) y el botón `↺` si cambió. Mensajes `SetBlur(bool)` y `ResetBlur`: cambian el ajuste y llaman a `save_settings`.
- [ ] **Paso 8:** ejecutar las tres comprobaciones globales. Esperado: sin errores.
- [ ] **Paso 9: capturas** en un KWin aparte (ver «Probar en la ventana real» de `CLAUDE.md`), con un `XDG_CONFIG_HOME` temporal para no tocar los ajustes del usuario. Comparar `main` y esta rama con opacidad 100: mismos colores en barra, pestañas, paneles y tarjetas. Con 70: terminal y pestaña activa opacos, sin costuras ni zonas más oscuras, con paneles abiertos y cerrados.
- [ ] **Paso 10:** commit «Barra y paneles translúcidos».

---

### Tarea 4: Desenfoque del compositor

**Archivos:** crear `src/background_blur.rs`; modificar `Cargo.toml`, `src/main.rs` y `src/app.rs`.

**Consume:** `Termita::translucency`, `Settings::blur`.

**Produce:**

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurShape { pub size: Size, pub radius: f32 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionRect { pub x: i32, pub y: i32, pub width: i32, pub height: i32 }

pub fn region(shape: BlurShape) -> Vec<RegionRect>;
/// Solo desde `window::run`: ahí la superficie existe con seguridad.
pub fn apply(id: window::Id, window: &dyn window::Window, shape: Option<BlurShape>);
/// Tras cerrarse la ventana: destruye su efecto.
pub fn forget(id: window::Id);
```

- [ ] **Paso 1: tests que fallan**

```rust
fn shape(w: f32, h: f32, radius: f32) -> BlurShape {
    BlurShape { size: Size::new(w, h), radius }
}

#[test]
fn sin_radio_es_un_rectangulo() {
    let todo = RegionRect { x: 0, y: 0, width: 200, height: 100 };
    assert_eq!(region(shape(200.0, 100.0, 0.0)), [todo]);
}

#[test]
fn las_esquinas_quedan_fuera() {
    let rects = region(shape(200.0, 100.0, 10.0));
    let dentro = |x: i32, y: i32| rects.iter().any(|r| {
        (r.x..r.x + r.width).contains(&x) && (r.y..r.y + r.height).contains(&y)
    });
    for (x, y) in [(0, 0), (199, 0), (0, 99), (199, 99)] {
        assert!(!dentro(x, y));
    }
    for (x, y) in [(100, 0), (0, 50), (199, 50), (100, 99), (100, 50)] {
        assert!(dentro(x, y));
    }
}

#[test]
fn una_ventana_diminuta_no_se_desborda() {
    for (w, h) in [(0.0, 0.0), (1.0, 1.0), (8.0, 300.0), (300.0, 8.0)] {
        for r in region(shape(w, h, 24.0)) {
            assert!(r.x >= 0 && r.y >= 0 && r.width > 0 && r.height > 0);
            assert!(r.x + r.width <= w as i32 && r.y + r.height <= h as i32);
        }
    }
}
```

- [ ] **Paso 2:** `cargo test background_blur`. Esperado: falla la compilación.
- [ ] **Paso 3:** implementar `region`: radio limitado a la mitad del lado menor; una fila por píxel de esquina, recortada `ceil(r - sqrt(r² - (r - y - 0.5)²))` a cada lado, y un rectángulo central. Comprobar que pasan los tests.
- [ ] **Paso 4: dependencias** en `[target.'cfg(target_os = "linux")'.dependencies]`, con las versiones de `Cargo.lock`. `cargo tree -d` no debe mostrar duplicados nuevos de `wayland-*`.
- [ ] **Paso 5: protocolo.** Estado en un `static` que vive hasta el final del proceso: así nunca se destruye con la conexión de `winit` ya cerrada. Se crea en el primer `apply` con forma: conexión prestada, cola propia, `wl_compositor`, `ext_background_effect_manager_v1` y un `roundtrip` para recibir `capabilities`. Después, cada `apply` hace `dispatch_pending` y, con la capacidad activa, `set_blur_region` (región vacía → `None`). Un efecto por ventana, guardado por `window::Id`. Cualquier fallo se anota una vez con `tracing::info!` y lo deja desactivado.
- [ ] **Paso 6: aplicación** (`app.rs`).
  - `WindowState` gana `opened: bool` y `blur: Option<BlurShape>` (lo último pedido). `WindowOpened` pone `opened`; `open_window` usa `open.map(Message::WindowOpened)`.
  - `fn blur_shape(&self, state: &WindowState) -> Option<BlurShape>`: `None` si es opaco o el desenfoque está apagado; radio 0 si está maximizada.
  - `fn sync_blur(&mut self) -> Task<Message>`, llamada al final de `update` y unida a su tarea: para cada ventana abierta cuya forma cambió, `window::run` con `apply`. Devuelve `Message::BlurUpdated`, que no hace nada más: el redibujado que sigue a todo mensaje confirma la región.
  - `WindowClosed` llama a `forget`. No hace falta tocar el cierre: la región solo se cambia dentro de `window::run`, que no se ejecuta si la ventana ya no existe, y destruir el efecto después sí está permitido.
- [ ] **Paso 7:** actualizar en la spec la frase «se destruye antes que la ventana» con esta última regla.
- [ ] **Paso 8:** ejecutar las tres comprobaciones globales. Esperado: sin errores.
- [ ] **Paso 9: sin soporte.** Lanzar en un compositor que no anuncie el protocolo (comprobarlo con `wayland-info`). Esperado: arranca translúcida y sin errores. Si no hay ninguno a mano, decirlo en vez de darlo por probado.
- [ ] **Paso 10:** commit «Desenfocar el fondo con ext-background-effect-v1».

---

### Tarea 5: Medición, documentación y entrega

- [ ] **Paso 1: medir** en release `main` y esta rama con opacidad 100 y 70: `VmRSS` de `/proc/<pid>/status` y tiempo de CPU del proceso durante `seq 1 200000`. Informar de las cifras; si la memoria sube más de 5 MB o la CPU más de un 10 %, consultarlo antes de entregar.
- [ ] **Paso 2: prueba del usuario** en su sesión: arrastrar pestañas, sacarlas a otra ventana, cerrar una de varias con `×` y desde la barra de tareas, redimensionar, maximizar y mover el deslizador.
- [ ] **Paso 3: documentar.** `README.md`: la función, que requiere Wayland con dibujo por software y que el desenfoque depende del compositor. `CLAUDE.md`: los dos módulos nuevos, las dependencias y el cambio de nombre en `window_frame.rs`. `HITOS.md`: «Hito 13 — Barra y paneles translúcidos (COMPLETADO)».
- [ ] **Paso 4:** ejecutar las tres comprobaciones globales y hacer commit «Documentar la barra y los paneles translúcidos».
- [ ] **Paso 5: entregar** según `CLAUDE.md`: merge a `main`, `git push origin main` y `make install`.
