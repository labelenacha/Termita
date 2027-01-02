//! Widget de `iced` que dibuja una [`Session`] y avisa cuando cambia el
//! espacio disponible para el terminal.

use std::cell::Cell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::CursorShape;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self as core_text, Paragraph as _, Renderer as _};
use iced::advanced::widget::{self, Widget};
use iced::alignment;
use iced::font::{Style, Weight};
use iced::keyboard::{self, Modifiers};
use iced::mouse;
use iced::widget::canvas::{Action, Event, Geometry, Program};
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::widget::{canvas, stack};
use iced::{Color, Element, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::block_styles::{BlockShape, BlockStyle};
use crate::colors::Resolver;
use crate::config::{ColorScheme, Rgb};
use crate::input::{self, MouseAction, MouseButton, MouseEncoding};
use crate::links::Link;
use crate::power_type::Particles;
use crate::session::{self, SelectionKind, Session, SessionId, ViewportCell};

/// Dimensiones de una celda del terminal para una fuente y tamaño concretos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    pub font: Font,
    pub font_size: f32,
    pub width: f32,
    pub height: f32,
}

impl CellMetrics {
    /// Mide el ancho y alto de celda de una fuente monoespaciada.
    pub fn measure(font: Font, font_size: f32) -> Self {
        const SAMPLE: &str = "MMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMMM";

        let paragraph = <Renderer as core_text::Renderer>::Paragraph::with_text(core_text::Text {
            content: SAMPLE,
            bounds: Size::INFINITE,
            size: Pixels(font_size),
            line_height: LineHeight::default(),
            font,
            align_x: core_text::Alignment::Default,
            align_y: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        });
        let bounds = paragraph.min_bounds();

        Self {
            font,
            font_size,
            width: (bounds.width / SAMPLE.len() as f32).max(1.0),
            height: bounds.height.ceil().max(1.0),
        }
    }
}

/// Programa de `canvas` que dibuja una sesión.
pub struct TerminalView<'a, Message> {
    pub session: &'a Session,
    pub scheme: &'a ColorScheme,
    pub metrics: CellMetrics,
    /// Cómo se marcan los bloques de comandos.
    pub block_style: &'a BlockStyle,
    /// Margen libre alrededor del terminal (el padding): los globos de los
    /// bloques pueden asomar a él para no pegarse al texto.
    pub bleed: f32,
    /// ¿Tiene el foco su panel? Si no, el cursor se dibuja hueco.
    pub focused: bool,
    /// Mensaje a publicar cuando cambia el tamaño del área del terminal o la
    /// sesión mostrada (p. ej. al cambiar de pestaña o mover una pestaña a
    /// otra ventana).
    pub on_resize: fn(SessionId, Size) -> Message,
    /// Mensaje a publicar con cada paso de una selección con el ratón.
    pub on_select: fn(SessionId, SelectionEvent) -> Message,
    /// Mensaje con bytes para el PTY: reportes de ratón cuando el programa
    /// los pide (`btop`, `htop`, `vim`…) y flechas de la rueda en la
    /// pantalla alternativa.
    pub on_input: fn(SessionId, Vec<u8>) -> Message,
    /// Plugin de enlaces activo: Ctrl + clic abre el enlace bajo el puntero.
    pub links: bool,
    /// Estela del cursor; `None` con el plugin inactivo.
    pub cursor_trail: Option<TrailOptions>,
    /// Partículas de «Power type»; `None` con el plugin inactivo.
    pub power_type: Option<PowerOptions>,
    /// Enlace subrayado ahora (el que está bajo el puntero con Ctrl).
    pub hovered_link: Option<&'a Link>,
    /// Cambió el enlace bajo el puntero con Ctrl pulsado.
    pub on_link_hover: fn(SessionId, Option<Link>) -> Message,
    /// Ctrl + clic en un enlace.
    pub on_open_link: fn(String) -> Message,
}

/// Pasos de una selección de texto con el ratón.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionEvent {
    /// Botón pulsado: empieza una selección (1, 2 o 3 clics).
    Start(ViewportCell, SelectionKind),
    /// El puntero se movió con el botón pulsado.
    Update(ViewportCell),
    /// Botón soltado. `click` es la celda si fue un clic simple sin
    /// arrastrar (selecciona el bloque de comandos de esa fila).
    Finish { click: Option<ViewportCell> },
}

/// Tiempo máximo entre clics para contarlos como doble o triple clic.
const MULTI_CLICK: Duration = Duration::from_millis(400);

/// Estado interno del widget entre frames.
#[derive(Default)]
pub struct ViewState {
    /// Última sesión, tamaño y medidas de celda notificados.
    last: Option<(SessionId, Size, (f32, f32))>,
    /// Hay una selección en curso (botón izquierdo pulsado).
    selecting: bool,
    /// Última celda notificada durante el arrastre, para no repetir mensajes.
    drag_cell: Option<ViewportCell>,
    /// Celda del último clic simple, mientras el puntero no salga de ella.
    single_click: Option<ViewportCell>,
    /// Último clic: momento, celda y número de clics seguidos.
    last_click: Option<(Instant, (usize, usize), u8)>,
    /// Modificadores pulsados (Shift salta el reporte de ratón para poder
    /// seleccionar texto, como en xterm).
    modifiers: Modifiers,
    /// Botón cuya pulsación se reportó al programa y aún no se ha soltado.
    reported: Option<MouseButton>,
    /// Última celda reportada, para no repetir movimientos en la misma celda.
    report_cell: Option<(usize, usize)>,
    /// Desplazamiento de rueda en píxeles aún sin completar una línea.
    wheel_lines: f32,
    /// Enlace bajo el puntero con Ctrl pulsado (último notificado).
    link: Option<Link>,
}

impl ViewState {
    /// Registra un clic y devuelve cuántos clics seguidos lleva (1–3).
    fn register_click(&mut self, cell: ViewportCell, now: Instant) -> u8 {
        let position = (cell.column, cell.row);
        let count = match self.last_click {
            Some((at, last, count))
                if last == position && now.duration_since(at) <= MULTI_CLICK =>
            {
                count % 3 + 1
            }
            _ => 1,
        };
        self.last_click = Some((now, position, count));
        count
    }
}

/// Celda bajo una posición relativa a la esquina del área del terminal.
/// Las posiciones fuera del área se limitan a la fila/columna 0.
pub fn cell_at(position: Vector, metrics: CellMetrics) -> ViewportCell {
    let x = position.x.max(0.0);
    let y = position.y.max(0.0);
    let column = (x / metrics.width).floor();
    let within = x - column * metrics.width;
    ViewportCell {
        column: column as usize,
        row: (y / metrics.height).floor() as usize,
        side: if within > metrics.width / 2.0 {
            Side::Right
        } else {
            Side::Left
        },
    }
}

impl<Message> TerminalView<'_, Message> {
    /// Enlaces con Ctrl: avisa del enlace bajo el puntero (para subrayarlo)
    /// cuando cambia, y Ctrl + clic izquierdo lo abre. Va antes del reporte
    /// de ratón, así que también funciona en programas que piden el ratón.
    fn follow_link(
        &self,
        state: &mut ViewState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let id = self.session.id();
        let under_cursor = || {
            let position = cursor.position_in(bounds)?;
            let cell = cell_at(Vector::new(position.x, position.y), self.metrics);
            self.session.link_at(cell)
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if state.modifiers.control() =>
            {
                let link = under_cursor()?;
                state.link = None;
                Some(Action::publish((self.on_open_link)(link.uri)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
            | Event::Keyboard(keyboard::Event::ModifiersChanged(_)) => {
                let wanted = if state.modifiers.control() && !state.selecting {
                    under_cursor()
                } else {
                    None
                };
                if wanted == state.link {
                    return None;
                }
                state.link = wanted.clone();
                Some(Action::publish((self.on_link_hover)(id, wanted)))
            }
            _ => None,
        }
    }

    /// El programa pidió reportes de ratón.
    fn mouse_mode(&self) -> bool {
        self.session
            .term()
            .lock()
            .mode()
            .intersects(TermMode::MOUSE_MODE)
    }

    /// Envía al programa los eventos de ratón que pidió. Devuelve `None` si
    /// el evento no le corresponde (la vista lo usa para seleccionar o
    /// desplazar el historial).
    fn report_mouse(
        &self,
        state: &mut ViewState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(mouse_event) = event else {
            return None;
        };
        let (mode, columns, lines) = {
            let term = self.session.term().lock();
            (*term.mode(), term.columns(), term.screen_lines())
        };
        let shift = state.modifiers.shift();
        let reporting = mode.intersects(TermMode::MOUSE_MODE) && !shift;
        let encoding = MouseEncoding {
            sgr: mode.contains(TermMode::SGR_MOUSE),
            utf8: mode.contains(TermMode::UTF8_MOUSE),
        };
        let id = self.session.id();
        let send = |bytes: Vec<u8>| Action::publish((self.on_input)(id, bytes)).and_capture();
        // Celda del grid (limitada a la pantalla) bajo una posición relativa.
        let grid_cell = |position: Vector| {
            let cell = cell_at(position, self.metrics);
            (
                cell.column.min(columns.saturating_sub(1)),
                cell.row.min(lines.saturating_sub(1)),
            )
        };
        let report = |button, action, (column, row): (usize, usize)| {
            input::mouse_report(button, action, column, row, state.modifiers, encoding)
        };

        match mouse_event {
            mouse::Event::ButtonPressed(button) if reporting => {
                let button = reported_button(*button)?;
                let position = cursor.position_in(bounds)?;
                let cell = grid_cell(Vector::new(position.x, position.y));
                let bytes = report(Some(button), MouseAction::Press, cell);
                state.reported = Some(button);
                state.report_cell = Some(cell);
                Some(bytes.map_or_else(|| Action::capture(), send))
            }
            mouse::Event::ButtonReleased(button)
                if state.reported.is_some() && state.reported == reported_button(*button) =>
            {
                state.reported = None;
                let cell = cursor
                    .position()
                    .map(|p| grid_cell(p - bounds.position()))
                    .or(state.report_cell)?;
                state.report_cell = Some(cell);
                // Si el programa desactivó el ratón mientras tanto, no se
                // reporta, pero el evento sigue sin ser de la vista.
                let bytes = mode
                    .intersects(TermMode::MOUSE_MODE)
                    .then(|| report(reported_button(*button), MouseAction::Release, cell))
                    .flatten();
                Some(bytes.map_or_else(|| Action::capture(), send))
            }
            mouse::Event::CursorMoved { .. }
                if reporting
                    && (mode.contains(TermMode::MOUSE_MOTION)
                        || (mode.contains(TermMode::MOUSE_DRAG) && state.reported.is_some())) =>
            {
                // Con un botón pulsado el arrastre puede salir del área.
                let position = if state.reported.is_some() {
                    cursor.position()? - bounds.position()
                } else {
                    let p = cursor.position_in(bounds)?;
                    Vector::new(p.x, p.y)
                };
                let cell = grid_cell(position);
                if state.report_cell == Some(cell) {
                    return None;
                }
                state.report_cell = Some(cell);
                report(state.reported, MouseAction::Motion, cell).map(send)
            }
            mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                let alternate =
                    !shift && mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL);
                if !reporting && !alternate {
                    // Desplazamiento del historial: lo hace la app.
                    return None;
                }
                state.wheel_lines += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * 3.0,
                    mouse::ScrollDelta::Pixels { y, .. } => y / self.metrics.height,
                };
                let steps = state.wheel_lines.trunc();
                state.wheel_lines -= steps;
                if steps == 0.0 {
                    return Some(Action::capture());
                }
                let up = steps > 0.0;
                let count = steps.abs() as usize;
                let bytes = if reporting {
                    let position = cursor.position_in(bounds)?;
                    let cell = grid_cell(Vector::new(position.x, position.y));
                    let button = if up {
                        MouseButton::WheelUp
                    } else {
                        MouseButton::WheelDown
                    };
                    let one = report(Some(button), MouseAction::Press, cell)?;
                    one.repeat(count)
                } else {
                    input::alternate_scroll(up, count, mode.contains(TermMode::APP_CURSOR))
                };
                Some(send(bytes))
            }
            _ => None,
        }
    }
}

/// Botones que se reportan al programa.
fn reported_button(button: mouse::Button) -> Option<MouseButton> {
    match button {
        mouse::Button::Left => Some(MouseButton::Left),
        mouse::Button::Middle => Some(MouseButton::Middle),
        mouse::Button::Right => Some(MouseButton::Right),
        _ => None,
    }
}

impl<Message> Program<Message> for TerminalView<'_, Message> {
    type State = ViewState;

    fn update(
        &self,
        state: &mut ViewState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let id = self.session.id();

        // Cualquier evento (incluido el de redibujado) sirve para detectar
        // que el layout cambió el tamaño del widget.
        // También un cambio de fuente (otras medidas de celda) obliga a
        // recalcular filas y columnas.
        let current = (id, bounds.size(), (self.metrics.width, self.metrics.height));
        if state.last != Some(current) {
            state.last = Some(current);
            state.selecting = false;
            return Some(Action::publish((self.on_resize)(current.0, current.1)));
        }

        let modifiers_changed =
            if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
                state.modifiers = *modifiers;
                true
            } else {
                false
            };

        if self.links
            && let Some(action) = self.follow_link(state, event, bounds, cursor)
        {
            return Some(action);
        }
        if modifiers_changed {
            return None;
        }

        if let Some(action) = self.report_mouse(state, event, bounds, cursor) {
            return Some(action);
        }

        let select = |event| Action::publish((self.on_select)(id, event)).and_capture();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let position = cursor.position_in(bounds)?;
                let cell = cell_at(Vector::new(position.x, position.y), self.metrics);
                let kind = match state.register_click(cell, Instant::now()) {
                    1 => SelectionKind::Simple,
                    2 => SelectionKind::Word,
                    _ => SelectionKind::Line,
                };
                state.selecting = true;
                state.drag_cell = Some(cell);
                state.single_click = (kind == SelectionKind::Simple).then_some(cell);
                Some(select(SelectionEvent::Start(cell, kind)))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.selecting => {
                // Durante el arrastre el puntero puede salir del área.
                let position = cursor.position()? - bounds.position();
                let cell = cell_at(position, self.metrics);
                if state.drag_cell == Some(cell) {
                    return None;
                }
                state.drag_cell = Some(cell);
                state.single_click = None;
                Some(select(SelectionEvent::Update(cell)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.selecting => {
                state.selecting = false;
                state.drag_cell = None;
                let click = state.single_click.take();
                Some(select(SelectionEvent::Finish { click }))
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &ViewState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if !cursor.is_over(bounds) {
            mouse::Interaction::default()
        } else if state.link.is_some() {
            mouse::Interaction::Pointer
        } else if !self.mouse_mode() {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }

    /// El canvas solo atiende eventos; el dibujo lo hace [`TerminalPaint`].
    fn draw(
        &self,
        _state: &ViewState,
        _renderer: &Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }
}

/// Vista completa de una sesión: el canvas de [`TerminalView`] recibe el
/// ratón y [`TerminalPaint`], encima, dibuja el grid.
pub fn terminal<'a, Message: 'a>(view: TerminalView<'a, Message>) -> Element<'a, Message> {
    let paint = TerminalPaint {
        session: view.session,
        scheme: view.scheme,
        metrics: view.metrics,
        block_style: view.block_style,
        bleed: view.bleed,
        focused: view.focused,
        link: view.hovered_link,
        trail: view.cursor_trail,
        power: view.power_type,
    };
    stack![canvas(view).width(Length::Fill).height(Length::Fill), paint].into()
}

/// Recorta una capa a lo visible. El alto solo se toca si el terminal
/// (`bounds`) no cabe: su alargue decide qué se repinta (ver
/// `TerminalPaint::draw`).
fn clip_layer(layer: Rectangle, bounds: Rectangle, viewport: &Rectangle) -> Rectangle {
    let left = layer.x.max(viewport.x);
    let right = (layer.x + layer.width).min(viewport.x + viewport.width);
    let (mut top, mut bottom) = (layer.y, layer.y + layer.height);
    if bounds.y < viewport.y || bounds.y + bounds.height > viewport.y + viewport.height {
        top = top.max(viewport.y);
        bottom = bottom.min(viewport.y + viewport.height);
    }
    Rectangle {
        x: left,
        y: top,
        width: (right - left).max(0.0),
        height: (bottom - top).max(0.0),
    }
}

/// Dibuja el grid de una sesión con las primitivas del renderizador
/// (`fill_quad`/`fill_text`) en vez de las del `canvas`.
///
/// El texto del `canvas` de iced 0.14 lleva un recorte infinito, y con el
/// renderizado por software eso obliga a borrar y rellenar una máscara del
/// tamaño de la ventana por cada tramo de texto: con `btop` (miles de tramos
/// por frame) la interfaz se congelaba. Aquí cada tramo se recorta a sus
/// propias celdas, así que cabe en la zona a repintar y no hace falta
/// máscara; los tramos fuera de esa zona ni se dibujan.
pub struct TerminalPaint<'a> {
    pub session: &'a Session,
    pub scheme: &'a ColorScheme,
    pub metrics: CellMetrics,
    pub block_style: &'a BlockStyle,
    pub bleed: f32,
    pub focused: bool,
    /// Enlace a subrayar (Ctrl sobre un enlace).
    pub link: Option<&'a Link>,
    /// Estela del cursor cuando salta; `None` sin ella.
    pub trail: Option<TrailOptions>,
    /// Partículas al escribir; `None` sin ellas.
    pub power: Option<PowerOptions>,
}

impl<Message> Widget<Message, Theme, Renderer> for TerminalPaint<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<PaintState>();
        let bounds = layout.bounds();
        let mut painter = Painter::new(self.metrics);
        self.paint(&mut painter, bounds.size());

        // iced decide qué repintar comparando las primitivas de cada capa por
        // su posición en la lista: si cambia el número de tramos (p. ej. un
        // número de `btop` que pasa de «4%» a «32%»), todos los siguientes
        // cuentan como distintos y salen cientos de zonas pequeñas, y por
        // cada una se recorren todas las capas repintando enteros los fondos
        // grandes (con `btop`, ~500 zonas y 1600 millones de píxeles por
        // frame). Cuando el contenido cambia se alarga la capa unos píxeles
        // por debajo de lo visible: iced lo trata como una sola zona, el
        // terminal entero, en una pasada. El alargue recorre varios valores
        // porque se compara con el frame de hace 2–3 buffers, no con el
        // anterior.
        let signature = painter.signature();
        if state.signature.replace(signature) != signature {
            state.generation.set(state.generation.get().wrapping_add(1));
        }
        // Los globos de los bloques asoman a los lados y por arriba, dentro del
        // padding.
        let side = self.bubble_side();
        let layer = Rectangle {
            x: bounds.x - side,
            y: bounds.y - side,
            width: bounds.width + 2.0 * side,
            height: bounds.height + side + f32::from(state.generation.get() % LAYER_CYCLE),
        };
        // Una capa no hereda el recorte de la de fuera: mientras un panel se
        // desliza (`Reveal`), el terminal no debe asomar por encima de él.
        let layer = clip_layer(layer, bounds, viewport);
        let origin = bounds.position();
        renderer.with_layer(layer, |renderer| {
            emit(renderer, origin, self.metrics, &painter.commands);
        });
        // La estela va en la capa de encima y fuera de la huella: animarla no
        // obliga a repintar el terminal entero en cada frame.
        if let Some(options) = self.trail {
            let mut trail = Painter::new(self.metrics);
            state
                .trail
                .draw(&mut trail, Instant::now(), options.opacity);
            painter.overlay.extend(trail.commands);
        }
        if let Some(options) = self.power {
            let now = Instant::now();
            let half = options.size / 2.0;
            let mut sparks = Painter::new(self.metrics);
            for (x, y, alpha) in state.power.points(now, options.life) {
                sparks.rect(
                    Point::new(x - half, y - half),
                    Size::new(options.size, options.size),
                    Color {
                        a: alpha,
                        ..state.power_color
                    },
                );
            }
            painter.overlay.extend(sparks.commands);
        }
        // Los cursores que no son de bloque van encima del texto.
        if !painter.overlay.is_empty() {
            renderer.with_layer(clip_layer(bounds, bounds, viewport), |renderer| {
                emit(renderer, origin, self.metrics, &painter.overlay);
            });
        }
    }

    /// Antes de cada frame mira si el cursor saltó y, mientras dura la
    /// estela, pide el siguiente frame.
    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &iced::Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let now = *now;
        let current = (self.trail.is_some() || self.power.is_some())
            .then(|| self.trail_cursor())
            .flatten();
        let state = tree.state.downcast_mut::<PaintState>();
        self.update_power(state, current, now, shell);
        let trail = &mut state.trail;
        let Some(options) = self.trail else {
            *trail = Trail::default();
            return;
        };
        if let (Some(old), Some(new)) = (trail.cursor, current)
            && old.session == new.session
            && old.jumped_to(&new, options.threshold)
        {
            let from = trail.tail(now).unwrap_or(old.bounds);
            trail.from = limit_trail(from, new.bounds, options.length);
            trail.start = Some(now);
            trail.duration = options.duration;
        }
        trail.cursor = current;
        if trail.start.is_some() {
            // Un frame más tras acabar, para borrar la estela.
            if trail.progress(now).is_none() {
                trail.start = None;
            }
            shell.request_redraw();
        }
    }

    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<PaintState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(PaintState::default())
    }

    /// Transparente al ratón: el cursor lo decide el canvas de debajo.
    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
    }
}

impl<'a, Message: 'a> From<TerminalPaint<'a>> for Element<'a, Message> {
    fn from(paint: TerminalPaint<'a>) -> Self {
        Element::new(paint)
    }
}

/// Estado de [`TerminalPaint`] entre frames.
#[derive(Default)]
struct PaintState {
    /// Huella de lo último que se dibujó.
    signature: Cell<u64>,
    /// Cuenta los cambios de contenido; alarga la capa para forzar un
    /// repintado completo.
    generation: Cell<u8>,
    /// Estela del cursor (plugin `CursorTrail`).
    trail: Trail,
    /// Partículas de «Power type», su color (el del cursor) y la última
    /// sesión y cuenta de teclas vistas.
    power: Particles,
    power_color: Color,
    power_seen: Option<(SessionId, u64)>,
}

/// Ajustes de las partículas de «Power type» (menú de configuración).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerOptions {
    /// Partículas por tecla.
    pub count: usize,
    /// Lo que tarda cada una en desvanecerse.
    pub life: Duration,
    /// Lado de cada partícula, en px.
    pub size: f32,
    /// Velocidad inicial máxima, en px/s.
    pub speed: f32,
}

/// ¿Hay que soltar una explosión? Solo si es la misma sesión que en el frame
/// anterior y su contador de teclas subió (cambiar de pestaña no cuenta).
fn burst_due<K: PartialEq>(seen: Option<(K, u64)>, now: (K, u64)) -> bool {
    matches!(seen, Some((key, count)) if key == now.0 && now.1 > count)
}

/// Ajustes de la estela del cursor (menú de configuración).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailOptions {
    /// Lo que tarda la cola en alcanzar al cursor y desvanecerse.
    pub duration: Duration,
    /// Saltos de hasta estas celdas (escribir, borrar) no dejan estela; como
    /// el `cursor_trail_start_threshold` de Kitty.
    pub threshold: f32,
    /// Opacidad junto al cursor, de 0 a 1.
    pub opacity: f32,
    /// Longitud máxima, en celdas: en saltos más largos la cola empieza más
    /// cerca del cursor.
    pub length: f32,
}

/// Acerca `from` hasta que quede a lo sumo a `length` celdas de `to`.
fn limit_trail(from: Rectangle, to: Rectangle, length: f32) -> Rectangle {
    let dx = (from.x - to.x) / to.width.max(1.0);
    let dy = (from.y - to.y) / to.height.max(1.0);
    let distance = dx.hypot(dy);
    if distance <= length {
        return from;
    }
    let k = length / distance;
    Rectangle {
        x: to.x + (from.x - to.x) * k,
        y: to.y + (from.y - to.y) * k,
        ..from
    }
}
/// Tope de rectángulos con los que se dibuja la estela (dos por celda).
const TRAIL_MAX_STEPS: usize = 96;

/// Cursor visible, tal como lo sigue la estela.
#[derive(Clone, Copy)]
struct TrailCursor {
    session: SessionId,
    /// Posición en el grid (no en la vista: desplazarse no es saltar).
    line: i32,
    column: usize,
    /// Celda del cursor en la vista, relativa al terminal.
    bounds: Rectangle,
    color: Color,
}

impl TrailCursor {
    fn jumped_to(&self, other: &TrailCursor, threshold: f32) -> bool {
        let dy = (other.line - self.line) as f32;
        let dx = other.column as f32 - self.column as f32;
        dx.hypot(dy) > threshold
    }
}

/// Estela que va del sitio de donde saltó el cursor hasta el cursor: su cola
/// lo alcanza en [`TrailOptions::duration`] mientras se desvanece.
#[derive(Default)]
struct Trail {
    /// Cursor del último frame.
    cursor: Option<TrailCursor>,
    /// Donde empieza la cola.
    from: Rectangle,
    /// Inicio de la animación en curso.
    start: Option<Instant>,
    /// Duración de la animación en curso.
    duration: Duration,
}

impl Trail {
    /// Avance de la animación en `[0, 1)`; `None` si no hay ninguna.
    fn progress(&self, now: Instant) -> Option<f32> {
        let t = now.saturating_duration_since(self.start?).as_secs_f32()
            / self.duration.as_secs_f32().max(f32::EPSILON);
        (t < 1.0).then_some(t)
    }

    /// Posición de la cola: sale despacio hacia el cursor y frena al llegar.
    fn tail(&self, now: Instant) -> Option<Rectangle> {
        let t = self.progress(now)?;
        let to = self.cursor?.bounds;
        let k = 1.0 - (1.0 - t).powi(3);
        let lerp = |a: f32, b: f32| a + (b - a) * k;
        Some(Rectangle {
            x: lerp(self.from.x, to.x),
            y: lerp(self.from.y, to.y),
            width: lerp(self.from.width, to.width),
            height: lerp(self.from.height, to.height),
        })
    }

    /// Rectángulos de la cola al cursor, más opacos cerca del cursor.
    fn draw(&self, painter: &mut Painter, now: Instant, opacity: f32) {
        let (Some(t), Some(tail), Some(cursor)) = (self.progress(now), self.tail(now), self.cursor)
        else {
            return;
        };
        let to = cursor.bounds;
        // Dos rectángulos por celda recorrida, para que se solapen sin rayas.
        let cells = ((to.x - tail.x) / to.width.max(1.0))
            .abs()
            .max(((to.y - tail.y) / to.height.max(1.0)).abs());
        let steps = ((cells * 2.0).ceil() as usize).clamp(1, TRAIL_MAX_STEPS);
        for i in 0..steps {
            let k = i as f32 / steps as f32;
            let lerp = |a: f32, b: f32| a + (b - a) * k;
            painter.rect(
                Point::new(lerp(tail.x, to.x), lerp(tail.y, to.y)),
                Size::new(lerp(tail.width, to.width), lerp(tail.height, to.height)),
                Color {
                    a: opacity * (k + 1.0 / steps as f32) * (1.0 - t),
                    ..cursor.color
                },
            );
        }
    }
}

/// Alargues distintos de la capa (en píxeles) antes de repetir uno: más que
/// los buffers que puede tener la superficie.
const LAYER_CYCLE: u8 = 8;

/// Una primitiva a dibujar, en coordenadas relativas al terminal.
enum Command {
    Rect {
        bounds: Rectangle,
        color: Color,
    },
    /// Rectángulo de esquinas redondeadas con borde (globos de los bloques).
    RoundRect {
        bounds: Rectangle,
        color: Color,
        radius: f32,
        border_width: f32,
        border_color: Color,
    },
    /// Texto de una fila, recortado a sus celdas (`bounds`).
    Text {
        content: String,
        bounds: Rectangle,
        color: Color,
        font: Font,
    },
}

/// Recoge lo que hay que dibujar, para saber si cambió antes de mandarlo
/// al renderizador.
struct Painter {
    metrics: CellMetrics,
    commands: Vec<Command>,
    /// Lo que va en una capa por encima del texto (cursores finos).
    overlay: Vec<Command>,
}

impl Painter {
    fn new(metrics: CellMetrics) -> Self {
        Self {
            metrics,
            commands: Vec::new(),
            overlay: Vec::new(),
        }
    }

    fn rect(&mut self, position: Point, size: Size, color: Color) {
        self.commands.push(Command::Rect {
            bounds: Rectangle::new(position, size),
            color,
        });
    }

    fn round_rect(
        &mut self,
        bounds: Rectangle,
        color: Color,
        radius: f32,
        border_width: f32,
        border_color: Color,
    ) {
        self.commands.push(Command::RoundRect {
            bounds,
            color,
            radius,
            border_width,
            border_color,
        });
    }

    /// Texto de `cells` celdas de ancho en una fila.
    fn text(&mut self, content: String, position: Point, cells: usize, color: Color, font: Font) {
        let size = Size::new(cells as f32 * self.metrics.width, self.metrics.height);
        self.commands.push(Command::Text {
            content,
            bounds: Rectangle::new(position, size),
            color,
            font,
        });
    }

    /// Huella de todo lo recogido, para detectar cambios entre frames.
    fn signature(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let rect = |hasher: &mut DefaultHasher, r: &Rectangle| {
            for v in [r.x, r.y, r.width, r.height] {
                hasher.write_u32(v.to_bits());
            }
        };
        let paint = |hasher: &mut DefaultHasher, c: &Color| {
            hasher.write(&c.into_rgba8());
        };
        for (layer, commands) in [&self.commands, &self.overlay].into_iter().enumerate() {
            hasher.write_usize(layer);
            for command in commands {
                match command {
                    Command::Rect { bounds, color } => {
                        hasher.write_u8(0);
                        rect(&mut hasher, bounds);
                        paint(&mut hasher, color);
                    }
                    Command::RoundRect {
                        bounds,
                        color,
                        radius,
                        border_width,
                        border_color,
                    } => {
                        hasher.write_u8(2);
                        rect(&mut hasher, bounds);
                        paint(&mut hasher, color);
                        hasher.write_u32(radius.to_bits());
                        hasher.write_u32(border_width.to_bits());
                        paint(&mut hasher, border_color);
                    }
                    Command::Text {
                        content,
                        bounds,
                        color,
                        font,
                    } => {
                        hasher.write_u8(1);
                        content.hash(&mut hasher);
                        rect(&mut hasher, bounds);
                        paint(&mut hasher, color);
                        font.hash(&mut hasher);
                    }
                }
            }
        }
        // Las medidas de celda cambian el tamaño del texto sin mover nada.
        hasher.write_u32(self.metrics.font_size.to_bits());
        hasher.finish()
    }
}

/// Manda las primitivas al renderizador, desplazadas a `origin`.
fn emit(renderer: &mut Renderer, origin: Point, metrics: CellMetrics, commands: &[Command]) {
    let offset = Vector::new(origin.x, origin.y);
    for command in commands {
        match command {
            Command::Rect { bounds, color } => renderer.fill_quad(
                renderer::Quad {
                    bounds: *bounds + offset,
                    ..renderer::Quad::default()
                },
                *color,
            ),
            Command::RoundRect {
                bounds,
                color,
                radius,
                border_width,
                border_color,
            } => renderer.fill_quad(
                renderer::Quad {
                    bounds: *bounds + offset,
                    border: iced::Border {
                        color: *border_color,
                        width: *border_width,
                        radius: (*radius).into(),
                    },
                    ..renderer::Quad::default()
                },
                *color,
            ),
            Command::Text {
                content,
                bounds,
                color,
                font,
            } => {
                let bounds = *bounds + offset;
                renderer.fill_text(
                    core_text::Text {
                        content: content.clone(),
                        bounds: bounds.size(),
                        size: Pixels(metrics.font_size),
                        line_height: LineHeight::Absolute(Pixels(metrics.height)),
                        font: *font,
                        align_x: core_text::Alignment::Default,
                        align_y: alignment::Vertical::Top,
                        shaping: Shaping::Advanced,
                        wrapping: Wrapping::None,
                    },
                    bounds.position(),
                    *color,
                    bounds,
                );
            }
        }
    }
}

/// Filas que se miran hacia arriba para saber a qué bloque pertenece la
/// primera fila visible.
const BLOCK_LOOKBACK: i32 = 2000;

/// Lo más que asoma un globo por cada lado del terminal, dentro del padding.
const BUBBLE_SIDE: f32 = 6.0;
/// Fracción del padding que puede ocupar un globo; el resto lo separa del borde
/// del terminal.
const BUBBLE_SHARE: f32 = 0.45;

/// Cuánto asoma un globo dentro de un padding dado.
fn bubble_side(padding: f32) -> f32 {
    (padding * BUBBLE_SHARE).clamp(0.0, BUBBLE_SIDE)
}

/// Fracción de una fila en blanco vecina que ocupa un globo para no pegarse
/// al texto (fish deja una línea en blanco entre bloques: los dos globos
/// vecinos se la reparten y queda un hueco entre ellos).
const BUBBLE_ROOM: f32 = 0.35;

/// Cómo acaba un globo por arriba o por abajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BubbleEdge {
    /// El bloque sigue fuera de lo visible: el globo se alarga fuera para que
    /// no se vean esas esquinas.
    Clipped,
    /// Hay una fila en blanco al lado: el globo se mete en parte en ella.
    Room,
    /// Empieza en la primera fila: asoma al padding, lo mismo que a los lados.
    Start,
    /// Pegado a otro texto: el globo se ajusta a sus filas, menos `gap`.
    Tight,
}

/// Etiqueta de estado de un bloque: `(fila, columna, texto, color)`.
type BlockLabel = (i32, usize, String, Rgb);

impl TerminalPaint<'_> {
    /// Cuánto asoman los globos a cada lado (0 con la barra lateral).
    fn bubble_side(&self) -> f32 {
        match self.block_style.shape {
            BlockShape::Bubble => bubble_side(self.bleed),
            BlockShape::Bar => 0.0,
        }
    }

    /// Marca los bloques de comandos visibles según el estilo elegido: una
    /// barra a la izquierda o un globo alrededor de cada bloque (verde si el
    /// comando salió bien, rojo si no), resaltando el bloque con el foco y,
    /// si hay hueco al final de la línea de órdenes, su estado y duración.
    /// Devuelve esas etiquetas para dibujarlas como texto.
    fn draw_blocks<T>(
        &self,
        painter: &mut Painter,
        term: &Term<T>,
        offset: i32,
        size: Size,
        cursor_row: Option<i32>,
    ) -> Vec<BlockLabel> {
        // Los programas a pantalla completa (`vim`, `btop`…) no tienen bloques.
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return Vec::new();
        }
        let cell = Size::new(self.metrics.width, self.metrics.height);
        let screen_lines = term.screen_lines() as i32;
        let columns = term.columns();
        let marks: Vec<Option<u64>> = (0..screen_lines)
            .map(|row| session::row_block(term, Line(row - offset)))
            .collect();
        if marks.iter().all(Option::is_none) && term.grid().history_size() == 0 {
            return Vec::new();
        }

        // Bloque de la fila de arriba si su prompt quedó por encima (si la
        // primera fila ya tiene marca no hace falta buscarlo).
        let mut current = None;
        if marks.first().copied().flatten().is_none() {
            let top = -offset;
            let lowest = (top - BLOCK_LOOKBACK).max(term.topmost_line().0);
            current = (lowest..top)
                .rev()
                .find_map(|line| session::row_block(term, Line(line)));
        }
        // Bloque de cada fila visible.
        let owners: Vec<Option<u64>> = marks
            .iter()
            .map(|mark| {
                if mark.is_some() {
                    current = *mark;
                }
                current
            })
            .collect();

        let style = self.block_style;
        let focused = self.session.focused_block();
        let mut labels = Vec::new();
        for (row, mark) in marks.iter().enumerate() {
            let row = row as i32;
            let Some(id) = owners[row as usize] else {
                continue;
            };
            let Some(finished) = self.session.block_status(id) else {
                continue;
            };
            if !style.label {
                continue;
            }
            // Etiqueta en la última fila de la línea de órdenes, si cabe.
            let last_command_row =
                mark.is_some() && marks.get(row as usize + 1).copied().flatten() != Some(id);
            if last_command_row {
                let text = finished.label();
                let width = text.chars().count() + 1;
                if let Some(column) = columns.checked_sub(width)
                    && free_cells(term, Line(row - offset), column.saturating_sub(1), columns)
                {
                    let rgb = style.status_color(self.scheme, Some(finished.success()));
                    labels.push((row, column, text, rgb));
                }
            }
        }

        match style.shape {
            BlockShape::Bar => self.draw_bars(painter, &owners, focused, columns, cell),
            BlockShape::Bubble => {
                // Un globo por cada tramo de filas del mismo bloque.
                let mut row = 0;
                while row < owners.len() {
                    let Some(id) = owners[row] else {
                        row += 1;
                        continue;
                    };
                    let first = row;
                    while row < owners.len() && owners[row] == Some(id) {
                        row += 1;
                    }
                    let blank = |row: usize| {
                        cursor_row != Some(row as i32)
                            && free_cells(term, Line(row as i32 - offset), 0, columns)
                    };
                    // Sin las filas en blanco de los extremos: la que fish
                    // escribe antes de cada prompt y el hueco debajo del
                    // último (la del cursor nunca cuenta como blanco).
                    let clipped_top = first == 0 && marks[0] != Some(id);
                    let mut start = first;
                    while !clipped_top && start + 1 < row && blank(start) {
                        start += 1;
                    }
                    let mut end = row;
                    while end > start + 1 && blank(end - 1) {
                        end -= 1;
                    }
                    let top = if clipped_top {
                        BubbleEdge::Clipped
                    } else if start == 0 {
                        BubbleEdge::Start
                    } else if blank(start - 1) {
                        BubbleEdge::Room
                    } else {
                        BubbleEdge::Tight
                    };
                    // Abajo del todo (sin desplazar) el bloque acaba en la
                    // última fila: se cierra dentro de la vista.
                    let bottom = if row == owners.len() && end == row && offset > 0 {
                        BubbleEdge::Clipped
                    } else if end == owners.len() || blank(end) {
                        BubbleEdge::Room
                    } else {
                        BubbleEdge::Tight
                    };
                    self.draw_bubble(
                        painter,
                        id,
                        focused == Some(id),
                        (start, end),
                        (top, bottom),
                        size,
                        cell,
                    );
                }
            }
        }
        labels
    }

    /// Barra lateral: una barra fina a la izquierda de cada fila de un bloque
    /// terminado y un fondo tenue en las filas del bloque con el foco.
    fn draw_bars(
        &self,
        painter: &mut Painter,
        owners: &[Option<u64>],
        focused: Option<u64>,
        columns: usize,
        cell: Size,
    ) {
        let bar = self.block_style.border.max(1.0);
        for (row, owner) in owners.iter().enumerate() {
            let Some(id) = *owner else { continue };
            let y = row as f32 * cell.height;
            if focused == Some(id) {
                painter.rect(
                    Point::new(0.0, y),
                    Size::new(columns as f32 * cell.width, cell.height),
                    Color {
                        a: 0.35,
                        ..color(self.scheme.selection_background)
                    },
                );
            }
            let Some(finished) = self.session.block_status(id) else {
                continue;
            };
            let rgb = self
                .block_style
                .status_color(self.scheme, Some(finished.success()));
            painter.rect(
                Point::new(0.0, y),
                Size::new(bar, cell.height),
                Color {
                    a: 0.8,
                    ..color(rgb)
                },
            );
        }
    }

    /// Globo: un rectángulo redondeado detrás de las filas `start..end` de
    /// un bloque. Cada borde (arriba, abajo) se ajusta según [`BubbleEdge`].
    #[allow(clippy::too_many_arguments)]
    fn draw_bubble(
        &self,
        painter: &mut Painter,
        id: u64,
        focused: bool,
        (start, end): (usize, usize),
        (top_edge, bottom_edge): (BubbleEdge, BubbleEdge),
        size: Size,
        cell: Size,
    ) {
        let style = self.block_style;
        let success = self.session.block_status(id).map(|f| f.success());
        let status = color(style.status_color(self.scheme, success));
        let half_gap = style.gap / 2.0;
        let overflow = style.radius + style.border + 1.0;
        let room = cell.height * BUBBLE_ROOM;
        let side = self.bubble_side();
        let top = match top_edge {
            BubbleEdge::Clipped => -overflow - side,
            BubbleEdge::Start => -side,
            BubbleEdge::Room => start as f32 * cell.height - room,
            BubbleEdge::Tight => start as f32 * cell.height + half_gap,
        };
        let bottom = match bottom_edge {
            BubbleEdge::Clipped => size.height + overflow,
            BubbleEdge::Room => (end as f32 * cell.height + room).min(size.height - style.border),
            // `Start` solo se da por arriba.
            BubbleEdge::Tight | BubbleEdge::Start => end as f32 * cell.height - half_gap,
        };
        let bounds = Rectangle::new(
            Point::new(-side, top),
            Size::new(size.width + 2.0 * side, (bottom - top).max(1.0)),
        );
        let fill = if focused {
            Color {
                a: 0.35,
                ..color(self.scheme.selection_background)
            }
        } else {
            Color {
                a: style.fill,
                ..status
            }
        };
        // El bloque en curso (el prompt) lleva el borde más tenue.
        let border_alpha = if success.is_some() { 0.8 } else { 0.5 };
        painter.round_rect(
            bounds,
            fill,
            style.radius.min(bounds.height / 2.0),
            style.border,
            Color {
                a: border_alpha,
                ..status
            },
        );
    }

    /// Suelta una explosión en el cursor si la shell recibió una tecla y
    /// mantiene los frames mientras quedan partículas vivas.
    fn update_power<Message>(
        &self,
        state: &mut PaintState,
        cursor: Option<TrailCursor>,
        now: Instant,
        shell: &mut iced::advanced::Shell<'_, Message>,
    ) {
        let Some(options) = self.power else {
            state.power.clear();
            state.power_seen = None;
            return;
        };
        let keys = (self.session.id(), self.session.keystrokes());
        if state.power_seen.is_some_and(|(id, _)| id != keys.0) {
            state.power.clear();
        }
        if burst_due(state.power_seen, keys)
            && !self
                .session
                .term()
                .lock()
                .mode()
                .contains(TermMode::ALT_SCREEN)
            && let Some(cursor) = cursor
        {
            let center = cursor.bounds.center();
            state.power_color = cursor.color;
            state
                .power
                .spawn((center.x, center.y), options.count, options.speed, now);
        }
        state.power_seen = Some(keys);
        state.power.retain(now, options.life);
        if !state.power.is_empty() {
            shell.request_redraw();
        }
    }

    /// Cursor visible para la estela; `None` si está oculto o fuera de la vista.
    fn trail_cursor(&self) -> Option<TrailCursor> {
        let term = self.session.term().lock();
        let content = term.renderable_content();
        let cursor = content.cursor;
        let row = cursor.point.line.0 + content.display_offset as i32;
        if cursor.shape == CursorShape::Hidden
            || !(0..term.grid().screen_lines() as i32).contains(&row)
        {
            return None;
        }
        let resolver = Resolver {
            scheme: self.scheme,
            overrides: content.colors,
        };
        let cell = Size::new(self.metrics.width, self.metrics.height);
        Some(TrailCursor {
            session: self.session.id(),
            line: cursor.point.line.0,
            column: cursor.point.column.0,
            bounds: Rectangle::new(
                Point::new(
                    cursor.point.column.0 as f32 * cell.width,
                    row as f32 * cell.height,
                ),
                cell,
            ),
            color: color(resolver.named(alacritty_terminal::vte::ansi::NamedColor::Cursor)),
        })
    }

    fn paint(&self, painter: &mut Painter, size: Size) {
        let metrics = self.metrics;
        let cell = Size::new(metrics.width, metrics.height);

        let term = self.session.term().lock();
        let content = term.renderable_content();
        let resolver = Resolver {
            scheme: self.scheme,
            overrides: content.colors,
        };
        let default_bg = self.scheme.background;
        let offset = content.display_offset as i32;
        let mut cursor = content.cursor;
        if !self.focused && cursor.shape != CursorShape::Hidden {
            cursor.shape = CursorShape::HollowBlock;
        }
        let selection = content.selection;
        let cursor_row = cursor.point.line.0 + offset;
        let cursor_visible = cursor.shape != CursorShape::Hidden
            && (0..term.grid().screen_lines() as i32).contains(&cursor_row);

        painter.rect(Point::ORIGIN, size, color(default_bg));
        let labels = self.draw_blocks(
            painter,
            &term,
            offset,
            size,
            cursor_visible.then_some(cursor_row),
        );

        // El cursor de bloque va debajo del texto (los quads de una capa se
        // pintan antes que su texto); el carácter que tapa se escribe con el
        // color de fondo.
        if cursor_visible && cursor.shape == CursorShape::Block {
            let position = Point::new(
                cursor.point.column.0 as f32 * cell.width,
                cursor_row as f32 * cell.height,
            );
            let cursor_color = resolver.named(alacritty_terminal::vte::ansi::NamedColor::Cursor);
            painter.rect(position, cell, color(cursor_color));
        }

        let mut run = TextRun::default();
        let mut background = BackgroundRun::default();
        for indexed in content.display_iter {
            let row = indexed.point.line.0 + offset;
            let column = indexed.point.column.0;
            let cell_flags = indexed.cell.flags;

            if cell_flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }

            let mut colors = resolver.cell(indexed.cell.fg, indexed.cell.bg, cell_flags);
            if selection.is_some_and(|s| s.contains_cell(&indexed, cursor.point, cursor.shape)) {
                colors.bg = self.scheme.selection_background;
                if let Some(fg) = self.scheme.selection_foreground {
                    colors.fg = fg;
                }
            }
            if cursor_visible && cursor.shape == CursorShape::Block && indexed.point == cursor.point
            {
                colors.fg = default_bg;
            }
            let position = Point::new(column as f32 * cell.width, row as f32 * cell.height);
            let cells = if cell_flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };

            // Fondo, agrupado en tramos del mismo color. El de la celda del
            // cursor de bloque no se pinta para no taparlo.
            let under_cursor = cursor_visible
                && cursor.shape == CursorShape::Block
                && indexed.point == cursor.point;
            if colors.bg != default_bg && !under_cursor {
                background.add(painter, row, column, cells, colors.bg);
            } else {
                background.flush(painter);
            }

            let decoration = cell_flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
            if decoration {
                let thickness = (metrics.font_size / 14.0).max(1.0);
                let width = cell.width * cells as f32;
                if cell_flags.intersects(Flags::ALL_UNDERLINES) {
                    let y = position.y + cell.height - thickness * 2.0;
                    painter.rect(
                        Point::new(position.x, y),
                        Size::new(width, thickness),
                        color(colors.fg),
                    );
                }
                if cell_flags.contains(Flags::STRIKEOUT) {
                    let y = position.y + cell.height / 2.0;
                    painter.rect(
                        Point::new(position.x, y),
                        Size::new(width, thickness),
                        color(colors.fg),
                    );
                }
            }

            let c = indexed.cell.c;
            if c == ' ' || c == '\t' || cell_flags.contains(Flags::HIDDEN) {
                run.flush(painter);
                continue;
            }

            let font = cell_font(metrics.font, cell_flags);
            // Los caracteres anchos se dibujan solos para no descuadrar la
            // rejilla; el resto se agrupa en tramos del mismo estilo.
            let wide = cells > 1;
            if wide || !run.continues(row, column, colors.fg, font) {
                run.flush(painter);
                run.start(row, column, position, colors.fg, font);
            }
            run.push(c, indexed.cell.zerowidth(), cells);
            if wide {
                run.flush(painter);
            }
        }
        run.flush(painter);
        background.flush(painter);

        for (row, column, text, rgb) in labels {
            let cells = text.chars().count();
            painter.text(
                text,
                Point::new(column as f32 * cell.width, row as f32 * cell.height),
                cells,
                Color {
                    a: 0.75,
                    ..color(rgb)
                },
                metrics.font,
            );
        }

        // Los demás cursores y el subrayado del enlace van encima del texto,
        // en una capa propia.
        let mut overlay = Painter::new(metrics);
        if let Some(link) = self.link {
            let thickness = (metrics.font_size / 14.0).max(1.0);
            let rows = 0..term.grid().screen_lines() as i32;
            for &(line, start, end) in &link.segments {
                let row = line + offset;
                if !rows.contains(&row) {
                    continue;
                }
                overlay.rect(
                    Point::new(
                        start as f32 * cell.width,
                        (row + 1) as f32 * cell.height - thickness,
                    ),
                    Size::new(end.saturating_sub(start) as f32 * cell.width, thickness),
                    color(self.scheme.foreground),
                );
            }
        }
        if cursor_visible && cursor.shape != CursorShape::Block {
            let position = Point::new(
                cursor.point.column.0 as f32 * cell.width,
                cursor_row as f32 * cell.height,
            );
            let cursor_color = resolver.named(alacritty_terminal::vte::ansi::NamedColor::Cursor);
            draw_cursor(
                &mut overlay,
                cursor.shape,
                position,
                cell,
                cursor_color,
                metrics,
            );
        }
        painter.overlay = overlay.commands;
    }
}

/// ¿Están vacías las celdas `from..to` de la fila `line`?
fn free_cells<T>(term: &Term<T>, line: Line, from: usize, to: usize) -> bool {
    let row = &term.grid()[line];
    (from..to).all(|column| {
        let cell = &row[Column(column)];
        cell.c == ' ' && !cell.flags.contains(Flags::WIDE_CHAR_SPACER)
    })
}

fn draw_cursor(
    painter: &mut Painter,
    shape: CursorShape,
    position: Point,
    cell: Size,
    cursor_color: Rgb,
    metrics: CellMetrics,
) {
    let fill = color(cursor_color);
    let thin = (metrics.font_size / 8.0).max(1.0).round();
    match shape {
        CursorShape::Block => painter.rect(position, cell, fill),
        CursorShape::Beam => painter.rect(position, Size::new(thin, cell.height), fill),
        CursorShape::Underline => painter.rect(
            Point::new(position.x, position.y + cell.height - thin),
            Size::new(cell.width, thin),
            fill,
        ),
        CursorShape::HollowBlock => {
            let (x, y, w, h) = (position.x, position.y, cell.width, cell.height);
            painter.rect(Point::new(x, y), Size::new(w, thin), fill);
            painter.rect(Point::new(x, y + h - thin), Size::new(w, thin), fill);
            painter.rect(Point::new(x, y), Size::new(thin, h), fill);
            painter.rect(Point::new(x + w - thin, y), Size::new(thin, h), fill);
        }
        CursorShape::Hidden => {}
    }
}

/// Celdas consecutivas de una fila con el mismo color de fondo, pintadas con
/// un solo rectángulo.
#[derive(Default)]
struct BackgroundRun {
    row: i32,
    start: usize,
    end: usize,
    color: Option<Rgb>,
}

impl BackgroundRun {
    fn add(&mut self, painter: &mut Painter, row: i32, column: usize, cells: usize, bg: Rgb) {
        if self.color != Some(bg) || self.row != row || self.end != column {
            self.flush(painter);
            self.row = row;
            self.start = column;
            self.color = Some(bg);
        }
        self.end = column + cells;
    }

    fn flush(&mut self, painter: &mut Painter) {
        let Some(bg) = self.color.take() else {
            return;
        };
        let metrics = painter.metrics;
        painter.rect(
            Point::new(
                self.start as f32 * metrics.width,
                self.row as f32 * metrics.height,
            ),
            Size::new(
                (self.end - self.start) as f32 * metrics.width,
                metrics.height,
            ),
            color(bg),
        );
    }
}

/// Tramo de caracteres consecutivos con el mismo estilo, dibujado de una vez.
#[derive(Default)]
struct TextRun {
    text: String,
    row: i32,
    next_column: usize,
    cells: usize,
    position: Point,
    fg: Option<Rgb>,
    font: Font,
}

impl TextRun {
    fn continues(&self, row: i32, column: usize, fg: Rgb, font: Font) -> bool {
        !self.text.is_empty()
            && self.row == row
            && self.next_column == column
            && self.fg == Some(fg)
            && self.font == font
    }

    fn start(&mut self, row: i32, column: usize, position: Point, fg: Rgb, font: Font) {
        self.row = row;
        self.next_column = column;
        self.cells = 0;
        self.position = position;
        self.fg = Some(fg);
        self.font = font;
    }

    fn push(&mut self, c: char, zerowidth: Option<&[char]>, cells: usize) {
        self.text.push(c);
        if let Some(extra) = zerowidth {
            self.text.extend(extra);
        }
        self.next_column += cells;
        self.cells += cells;
    }

    fn flush(&mut self, painter: &mut Painter) {
        if self.text.is_empty() {
            return;
        }
        let Some(fg) = self.fg else {
            self.text.clear();
            return;
        };
        painter.text(
            std::mem::take(&mut self.text),
            self.position,
            self.cells,
            color(fg),
            self.font,
        );
    }
}

fn cell_font(base: Font, flags: Flags) -> Font {
    Font {
        weight: if flags.contains(Flags::BOLD) {
            Weight::Bold
        } else {
            base.weight
        },
        style: if flags.contains(Flags::ITALIC) {
            Style::Italic
        } else {
            base.style
        },
        ..base
    }
}

pub fn color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.r, rgb.g, rgb.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics() -> CellMetrics {
        CellMetrics {
            font: Font::MONOSPACE,
            font_size: 15.0,
            width: 10.0,
            height: 20.0,
        }
    }

    #[test]
    fn el_globo_deja_sitio_hasta_el_borde() {
        assert_eq!(bubble_side(14.0), BUBBLE_SIDE);
        assert_eq!(bubble_side(40.0), BUBBLE_SIDE);
        assert_eq!(bubble_side(0.0), 0.0);
        // Con poco padding queda más hueco fuera que dentro.
        assert!(bubble_side(8.0) < 4.0);
    }

    #[test]
    fn ignora_cambio_de_sesion() {
        let (a, b) = (1_u64, 2_u64);
        assert!(!burst_due(Some((a, 5)), (b, 9)));
    }

    #[test]
    fn dispara_al_subir() {
        let a = 1_u64;
        assert!(burst_due(Some((a, 5)), (a, 6)));
        assert!(!burst_due(Some((a, 6)), (a, 6)));
        assert!(!burst_due(None, (a, 3)));
    }

    #[test]
    fn la_estela_no_pasa_de_su_longitud() {
        let to = Rectangle::new(Point::new(0.0, 0.0), Size::new(10.0, 20.0));
        // 3 celdas a la derecha: dentro del límite, no se toca.
        let near = Rectangle::new(Point::new(30.0, 0.0), to.size());
        assert_eq!(limit_trail(near, to, 5.0), near);
        // 100 filas abajo con límite 5: queda a 5 filas.
        let far = Rectangle::new(Point::new(0.0, 2000.0), to.size());
        assert_eq!(limit_trail(far, to, 5.0).y, 100.0);
    }

    #[test]
    fn convierte_posiciones_en_celdas() {
        let cell = cell_at(Vector::new(23.0, 41.0), metrics());
        assert_eq!((cell.column, cell.row, cell.side), (2, 2, Side::Left));

        let cell = cell_at(Vector::new(27.0, 19.0), metrics());
        assert_eq!((cell.column, cell.row, cell.side), (2, 0, Side::Right));

        // Fuera del área por arriba/izquierda se limita a 0.
        let cell = cell_at(Vector::new(-50.0, -5.0), metrics());
        assert_eq!((cell.column, cell.row), (0, 0));
    }

    #[test]
    fn cuenta_dobles_y_triples_clics() {
        let mut state = ViewState::default();
        let a = cell_at(Vector::new(5.0, 5.0), metrics());
        let b = cell_at(Vector::new(55.0, 5.0), metrics());
        let t0 = Instant::now();

        assert_eq!(state.register_click(a, t0), 1);
        assert_eq!(state.register_click(a, t0 + Duration::from_millis(100)), 2);
        assert_eq!(state.register_click(a, t0 + Duration::from_millis(200)), 3);
        // Después del triple clic se vuelve a empezar.
        assert_eq!(state.register_click(a, t0 + Duration::from_millis(300)), 1);
        // Otra celda o demasiado tiempo: clic simple.
        assert_eq!(state.register_click(b, t0 + Duration::from_millis(350)), 1);
        assert_eq!(state.register_click(b, t0 + Duration::from_secs(2)), 1);
    }
}
