//! Widget de `iced` que dibuja una [`Session`] y avisa cuando cambia el
//! espacio disponible para el terminal.

use std::time::{Duration, Instant};

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::CursorShape;
use iced::advanced::text::{self as core_text, Paragraph as _};
use iced::alignment;
use iced::font::{Style, Weight};
use iced::keyboard::{self, Modifiers};
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Program};
use iced::widget::text::{LineHeight, Shaping, Wrapping};
use iced::{Color, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector};

use crate::colors::Resolver;
use crate::config::{ColorScheme, Rgb};
use crate::input::{self, MouseAction, MouseButton, MouseEncoding};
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

        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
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
        _state: &ViewState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) && !self.mouse_mode() {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &ViewState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let t0 = Instant::now();
        let geometry = self.draw_inner(renderer, bounds);
        crate::perf::draw(t0.elapsed());
        geometry
    }
}

/// Filas que se miran hacia arriba para saber a qué bloque pertenece la
/// primera fila visible.
const BLOCK_LOOKBACK: i32 = 2000;

impl<Message> TerminalView<'_, Message> {
    /// Marca los bloques de comandos visibles: una barra fina a la izquierda
    /// (verde si el comando salió bien, roja si no), un fondo tenue en el
    /// bloque con el foco y, si hay hueco al final de la línea de órdenes, su
    /// estado y duración. Devuelve esas etiquetas para dibujarlas encima del
    /// texto: `(fila, columna, texto, color)`.
    fn draw_blocks<T>(
        &self,
        frame: &mut Frame,
        term: &Term<T>,
        offset: i32,
        cell: Size,
    ) -> Vec<(i32, usize, String, Rgb)> {
        // Los programas a pantalla completa (`vim`, `btop`…) no tienen bloques.
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return Vec::new();
        }
        let screen_lines = term.screen_lines() as i32;
        let columns = term.columns();
        let marks: Vec<Option<u64>> = (0..screen_lines)
            .map(|row| session::row_block(term, Line(row - offset)))
            .collect();
        if marks.iter().all(Option::is_none) && term.grid().history_size() == 0 {
            return Vec::new();
        }

        // Bloque de la fila de arriba si su prompt quedó por encima.
        let top = -offset;
        let lowest = (top - BLOCK_LOOKBACK).max(term.topmost_line().0);
        let mut current = (lowest..top)
            .rev()
            .find_map(|line| session::row_block(term, Line(line)));

        let focused = self.session.focused_block();
        let bar = (cell.width * 0.2).clamp(2.0, 4.0);
        let mut labels = Vec::new();
        for (row, mark) in marks.iter().enumerate() {
            let row = row as i32;
            if mark.is_some() {
                current = *mark;
            }
            let Some(id) = current else { continue };
            let y = row as f32 * cell.height;
            if focused == Some(id) {
                frame.fill_rectangle(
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
            let rgb = if finished.success() {
                self.scheme.normal[2]
            } else {
                self.scheme.normal[1]
            };
            frame.fill_rectangle(
                Point::new(0.0, y),
                Size::new(bar, cell.height),
                Color {
                    a: 0.8,
                    ..color(rgb)
                },
            );

            // Etiqueta en la última fila de la línea de órdenes, si cabe.
            let last_command_row =
                mark.is_some() && marks.get(row as usize + 1).copied().flatten() != Some(id);
            if last_command_row {
                let text = finished.label();
                let width = text.chars().count() + 1;
                if let Some(column) = columns.checked_sub(width)
                    && free_cells(term, Line(row - offset), column.saturating_sub(1), columns)
                {
                    labels.push((row, column, text, rgb));
                }
            }
        }
        labels
    }

    fn draw_inner(&self, renderer: &Renderer, bounds: Rectangle) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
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
        let cursor = content.cursor;
        let selection = content.selection;

        frame.fill_rectangle(Point::ORIGIN, bounds.size(), color(default_bg));
        let labels = self.draw_blocks(&mut frame, &term, offset, cell);

        let mut run = TextRun::default();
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
            let position = Point::new(column as f32 * cell.width, row as f32 * cell.height);
            let width_cells = if cell_flags.contains(Flags::WIDE_CHAR) {
                2.0
            } else {
                1.0
            };

            if colors.bg != default_bg {
                frame.fill_rectangle(
                    position,
                    Size::new(cell.width * width_cells, cell.height),
                    color(colors.bg),
                );
            }

            let decoration = cell_flags.intersects(Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
            if decoration {
                let thickness = (metrics.font_size / 14.0).max(1.0);
                let width = cell.width * width_cells;
                if cell_flags.intersects(Flags::ALL_UNDERLINES) {
                    let y = position.y + cell.height - thickness * 2.0;
                    frame.fill_rectangle(
                        Point::new(position.x, y),
                        Size::new(width, thickness),
                        color(colors.fg),
                    );
                }
                if cell_flags.contains(Flags::STRIKEOUT) {
                    let y = position.y + cell.height / 2.0;
                    frame.fill_rectangle(
                        Point::new(position.x, y),
                        Size::new(width, thickness),
                        color(colors.fg),
                    );
                }
            }

            let c = indexed.cell.c;
            if c == ' ' || c == '\t' || cell_flags.contains(Flags::HIDDEN) {
                run.flush(&mut frame, metrics);
                continue;
            }

            let font = cell_font(metrics.font, cell_flags);
            // Los caracteres anchos se dibujan solos para no descuadrar la
            // rejilla; el resto se agrupa en tramos del mismo estilo.
            let wide = width_cells > 1.0;
            if wide || !run.continues(row, column, colors.fg, font) {
                run.flush(&mut frame, metrics);
                run.start(row, column, position, colors.fg, font);
            }
            run.push(c, indexed.cell.zerowidth());
            if wide {
                run.flush(&mut frame, metrics);
            }
        }
        run.flush(&mut frame, metrics);

        for (row, column, text, rgb) in labels {
            frame.fill_text(canvas::Text {
                content: text,
                position: Point::new(column as f32 * cell.width, row as f32 * cell.height),
                color: Color {
                    a: 0.75,
                    ..color(rgb)
                },
                size: Pixels(metrics.font_size),
                line_height: LineHeight::Absolute(Pixels(metrics.height)),
                font: metrics.font,
                shaping: Shaping::Advanced,
                ..canvas::Text::default()
            });
        }

        // Cursor.
        let cursor_row = cursor.point.line.0 + offset;
        if cursor.shape != CursorShape::Hidden
            && (0..term.grid().screen_lines() as i32).contains(&cursor_row)
        {
            let position = Point::new(
                cursor.point.column.0 as f32 * cell.width,
                cursor_row as f32 * cell.height,
            );
            let cursor_color = resolver.named(alacritty_terminal::vte::ansi::NamedColor::Cursor);
            draw_cursor(
                &mut frame,
                cursor.shape,
                position,
                cell,
                cursor_color,
                metrics,
            );

            // En el cursor de bloque, se repinta el carácter con el color de fondo.
            if cursor.shape == CursorShape::Block {
                let under = &term.grid()[cursor.point];
                if under.c != ' ' && under.c != '\t' {
                    frame.fill_text(canvas::Text {
                        content: under.c.to_string(),
                        position,
                        color: color(default_bg),
                        size: Pixels(metrics.font_size),
                        line_height: LineHeight::Absolute(Pixels(metrics.height)),
                        font: cell_font(metrics.font, under.flags),
                        shaping: Shaping::Advanced,
                        ..canvas::Text::default()
                    });
                }
            }
        }

        vec![frame.into_geometry()]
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
    frame: &mut Frame,
    shape: CursorShape,
    position: Point,
    cell: Size,
    cursor_color: Rgb,
    metrics: CellMetrics,
) {
    let fill = color(cursor_color);
    let thin = (metrics.font_size / 8.0).max(1.0).round();
    match shape {
        CursorShape::Block => frame.fill_rectangle(position, cell, fill),
        CursorShape::Beam => frame.fill_rectangle(position, Size::new(thin, cell.height), fill),
        CursorShape::Underline => frame.fill_rectangle(
            Point::new(position.x, position.y + cell.height - thin),
            Size::new(cell.width, thin),
            fill,
        ),
        CursorShape::HollowBlock => {
            let (x, y, w, h) = (position.x, position.y, cell.width, cell.height);
            frame.fill_rectangle(Point::new(x, y), Size::new(w, thin), fill);
            frame.fill_rectangle(Point::new(x, y + h - thin), Size::new(w, thin), fill);
            frame.fill_rectangle(Point::new(x, y), Size::new(thin, h), fill);
            frame.fill_rectangle(Point::new(x + w - thin, y), Size::new(thin, h), fill);
        }
        CursorShape::Hidden => {}
    }
}

/// Tramo de caracteres consecutivos con el mismo estilo, dibujado de una vez.
#[derive(Default)]
struct TextRun {
    text: String,
    row: i32,
    next_column: usize,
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
        self.position = position;
        self.fg = Some(fg);
        self.font = font;
    }

    fn push(&mut self, c: char, zerowidth: Option<&[char]>) {
        self.text.push(c);
        if let Some(extra) = zerowidth {
            self.text.extend(extra);
        }
        self.next_column += 1;
    }

    fn flush(&mut self, frame: &mut Frame, metrics: CellMetrics) {
        if self.text.is_empty() {
            return;
        }
        let Some(fg) = self.fg else {
            self.text.clear();
            return;
        };
        frame.fill_text(canvas::Text {
            content: std::mem::take(&mut self.text),
            position: self.position,
            color: color(fg),
            size: Pixels(metrics.font_size),
            line_height: LineHeight::Absolute(Pixels(metrics.height)),
            font: self.font,
            shaping: Shaping::Advanced,
            ..canvas::Text::default()
        });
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
