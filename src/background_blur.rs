//! Desenfoque de lo que se ve a través de las ventanas translúcidas.
//!
//! Lo hace el compositor; Termita solo le dice dónde con el protocolo
//! `ext-background-effect-v1` (la opción `blur` de `iced` usa uno antiguo de KDE
//! que KWin ya no anuncia). Se habla por la conexión que abrió `winit`, con una
//! cola de eventos propia. Si el compositor no lo admite, no pasa nada: la
//! ventana queda translúcida y sin desenfocar.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use anyhow::{Context as _, Result, bail};
use iced::window::raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use iced::{Size, window};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::{
    self as manager, ExtBackgroundEffectManagerV1,
};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;

/// Forma de la zona desenfocada: la de la ventana, en píxeles lógicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurShape {
    pub size: Size,
    /// Radio de las esquinas (0 = rectas).
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Rectángulos que cubren la forma sin salirse de sus esquinas: una fila por
/// píxel de alto en las esquinas y uno solo para el resto.
pub fn region(shape: BlurShape) -> Vec<RegionRect> {
    // Con escalas fraccionarias, iced da tamaños lógicos con decimales.
    let width = shape.size.width.round() as i32;
    let height = shape.size.height.round() as i32;
    let radius = shape.radius.min(width.min(height) as f32 / 2.0).max(0.0);
    let rows = (radius.ceil() as i32).min(height / 2);
    let mut rects = vec![RegionRect {
        x: 0,
        y: rows,
        width,
        height: height - rows * 2,
    }];
    for row in 0..rows {
        // Distancia al centro de la esquina, medida en el centro del píxel.
        let dy = radius - row as f32 - 0.5;
        let inset = (radius - (radius * radius - dy * dy).max(0.0).sqrt()).ceil() as i32;
        for y in [row, height - 1 - row] {
            rects.push(RegionRect {
                x: inset,
                y,
                width: width - inset * 2,
                height: 1,
            });
        }
    }
    rects.retain(|rect| rect.width > 0 && rect.height > 0);
    rects
}

enum Blur {
    /// Aún no se ha pedido ningún desenfoque.
    Untried,
    Unavailable,
    Ready(Box<Client>),
}

/// Vive hasta el final del proceso: si se destruyera al salir, `winit` podría
/// haber cerrado ya la conexión que se toma prestada.
static BLUR: Mutex<Blur> = Mutex::new(Blur::Untried);

/// Desenfoca lo que hay detrás de una ventana, o deja de hacerlo con `None`. Se
/// nota la próxima vez que se dibuje.
///
/// Solo debe llamarse desde `window::run`, donde la superficie existe con
/// seguridad: cambiar la región de una ya destruida es un error de protocolo
/// que cerraría todas las ventanas.
pub fn apply(id: window::Id, window: &dyn window::Window, shape: Option<BlurShape>) {
    let mut blur = BLUR.lock().unwrap_or_else(PoisonError::into_inner);
    if matches!(*blur, Blur::Untried) && shape.is_some() {
        *blur = match Client::connect(window) {
            Ok(client) => Blur::Ready(Box::new(client)),
            Err(err) => {
                tracing::info!("sin desenfoque de fondo: {err:#}");
                Blur::Unavailable
            }
        };
    }
    if let Blur::Ready(client) = &mut *blur
        && let Err(err) = client.apply(id, window, shape)
    {
        tracing::info!("no se pudo desenfocar el fondo: {err:#}");
        *blur = Blur::Unavailable;
    }
}

/// Olvida una ventana ya cerrada.
pub fn forget(id: window::Id) {
    let mut blur = BLUR.lock().unwrap_or_else(PoisonError::into_inner);
    if let Blur::Ready(client) = &mut *blur
        && let Some(effect) = client.effects.remove(&id)
    {
        // A diferencia de cambiar la región, destruirlo sin superficie es válido.
        effect.destroy();
        client.flush();
    }
}

/// Lo que Termita usa del compositor.
struct Client {
    connection: Connection,
    queue: EventQueue<State>,
    state: State,
    compositor: WlCompositor,
    manager: ExtBackgroundEffectManagerV1,
    effects: HashMap<window::Id, ExtBackgroundEffectSurfaceV1>,
}

impl Client {
    fn connect(window: &dyn window::Window) -> Result<Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle()?.as_raw() else {
            bail!("la ventana no es de Wayland");
        };
        // SAFETY: el puntero es la conexión abierta de `winit`, que sigue viva
        // mientras haya ventanas; este `Backend` no la cierra.
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
        let handle = queue.handle();
        let compositor = globals.bind(&handle, 1..=4, ())?;
        let manager = globals
            .bind(&handle, 1..=1, ())
            .context("el compositor no admite ext-background-effect-v1")?;
        let mut state = State::default();
        queue.roundtrip(&mut state)?;
        if !state.blur {
            // Si se activa más tarde, el compositor lo aplicará por su cuenta.
            tracing::info!("el compositor tiene desactivado el desenfoque de fondo");
        }
        Ok(Self {
            connection,
            queue,
            state,
            compositor,
            manager,
            effects: HashMap::new(),
        })
    }

    /// Envía lo pendiente. Si el compositor está saturado, sigue en cola y sale
    /// con el próximo envío; una conexión rota ya la detecta `winit`.
    fn flush(&self) {
        let _ = self.connection.flush();
    }

    fn apply(
        &mut self,
        id: window::Id,
        window: &dyn window::Window,
        shape: Option<BlurShape>,
    ) -> Result<()> {
        self.queue.dispatch_pending(&mut self.state)?;
        let Some(shape) = shape else {
            if let Some(effect) = self.effects.get(&id) {
                effect.set_blur_region(None);
                self.flush();
            }
            return Ok(());
        };

        let handle = self.queue.handle();
        if !self.effects.contains_key(&id) {
            let surface = surface(&self.connection, window)?;
            let effect = self.manager.get_background_effect(&surface, &handle, ());
            self.effects.insert(id, effect);
        }
        if let Some(effect) = self.effects.get(&id) {
            let area = self.compositor.create_region(&handle, ());
            for rect in region(shape) {
                area.add(rect.x, rect.y, rect.width, rect.height);
            }
            effect.set_blur_region(Some(&area));
            area.destroy();
        }
        self.flush();
        Ok(())
    }
}

/// Superficie de una ventana de `winit`.
fn surface(connection: &Connection, window: &dyn window::Window) -> Result<WlSurface> {
    let RawWindowHandle::Wayland(handle) = window.window_handle()?.as_raw() else {
        bail!("la ventana no es de Wayland");
    };
    // SAFETY: el puntero es la superficie de una ventana abierta (ver `apply`).
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), handle.surface.as_ptr().cast()) }?;
    Ok(WlSurface::from_id(connection, id)?)
}

#[derive(Default)]
struct State {
    /// ¿Puede desenfocar ahora el compositor?
    blur: bool,
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Capabilities { flags } = event {
            state.blur = matches!(
                flags,
                WEnum::Value(flags) if flags.contains(manager::Capability::Blur)
            );
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: WlRegion);
delegate_noop!(State: ExtBackgroundEffectSurfaceV1);

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(width: f32, height: f32, radius: f32) -> BlurShape {
        BlurShape {
            size: Size::new(width, height),
            radius,
        }
    }

    #[test]
    fn sin_radio_es_un_rectangulo() {
        let whole = RegionRect {
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        };
        assert_eq!(region(shape(200.0, 100.0, 0.0)), [whole]);
    }

    #[test]
    fn con_escala_fraccionaria_llega_hasta_el_borde() {
        // 1001 px al 125 % son 1251 físicos, que iced da como 1000,8 lógicos.
        let rects = region(shape(1000.8, 600.8, 0.0));
        assert_eq!((rects[0].width, rects[0].height), (1001, 601));
    }

    #[test]
    fn las_esquinas_quedan_fuera() {
        let rects = region(shape(200.0, 100.0, 10.0));
        let inside = |x: i32, y: i32| {
            rects.iter().any(|rect| {
                (rect.x..rect.x + rect.width).contains(&x)
                    && (rect.y..rect.y + rect.height).contains(&y)
            })
        };
        for (x, y) in [(0, 0), (199, 0), (0, 99), (199, 99)] {
            assert!(!inside(x, y), "({x}, {y})");
        }
        for (x, y) in [(100, 0), (0, 50), (199, 50), (100, 99), (100, 50)] {
            assert!(inside(x, y), "({x}, {y})");
        }
    }

    #[test]
    fn una_ventana_diminuta_no_se_desborda() {
        for (width, height) in [(0.0, 0.0), (1.0, 1.0), (8.0, 300.0), (300.0, 8.0)] {
            for rect in region(shape(width, height, 24.0)) {
                assert!(rect.x >= 0 && rect.y >= 0 && rect.width > 0 && rect.height > 0);
                assert!(rect.x + rect.width <= width as i32);
                assert!(rect.y + rect.height <= height as i32);
            }
        }
    }
}
