//! Diálogo «Acerca de Termita»: logo, versión, descripción y licencia.
//!
//! Se abre desde el menú de Termita, centrado sobre la ventana; `app.rs` lo
//! cierra con Escape o con un clic fuera, igual que los menús.

use iced::widget::canvas::{self, Frame, Geometry, Path, Program, gradient::Linear};
use iced::widget::{button, column, container, opaque, text};
use iced::{
    Alignment, Background, Border, Element, Fill, Point, Rectangle, Renderer, Size, Theme,
    color as hex, mouse, window,
};

use crate::app::Message;
use crate::config::ColorScheme;
use crate::sidebar::{Palette, row_style};
use crate::terminal_view::color;

const WIDTH: f32 = 340.0;
const LOGO_SIZE: f32 = 128.0;

pub fn view<'a>(window: window::Id, scheme: &ColorScheme, text_size: f32) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size);
    let logo_size = palette.scale(LOGO_SIZE);
    let dim = |content: &'static str| {
        text(content)
            .size(palette.text_size)
            .color(color(palette.dim_text))
            .center()
    };
    let close = button(text("Cerrar").size(palette.text_size))
        .padding([5, 16])
        .on_press(Message::CloseMenu(window))
        .style(move |_theme, status| button::Style {
            text_color: color(palette.text),
            ..row_style(status, true, palette)
        });

    let card = container(
        column![
            canvas::Canvas::new(Logo).width(logo_size).height(logo_size),
            text("Termita")
                .size(palette.text_size * 1.8)
                .color(color(palette.text)),
            dim(concat!("Versión ", env!("CARGO_PKG_VERSION"))),
            dim("Emulador de terminal gráfico escrito en Rust"),
            dim(concat!("Licencia ", env!("CARGO_PKG_LICENSE"))),
            close,
        ]
        .spacing(10)
        .width(Fill)
        .align_x(Alignment::Center),
    )
    .width(palette.scale(WIDTH))
    .padding(20)
    .style(move |_theme| container::Style {
        background: Some(Background::Color(color(palette.background))),
        border: Border {
            color: color(palette.text.mix(palette.background, 0.8)),
            width: 1.0,
            radius: 10.0.into(),
        },
        // Sin sombra: por software, iced la repinta sin recortar en cada zona
        // dañada y oscurece el contenido del diálogo.
        ..container::Style::default()
    });

    // `opaque`: un clic dentro del diálogo no llega a la capa que lo cierra.
    container(opaque(card)).center(Fill).into()
}

/// Logo de `assets/termita.svg` (sin sombras ni reborde), en sus coordenadas
/// de 512 × 512. Si cambia el SVG, hay que actualizar también este dibujo.
struct Logo;

impl<M> Program<M> for Logo {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.scale(bounds.width / 512.0);
        let p = Point::new;

        let base = Path::rounded_rectangle(p(20.0, 20.0), Size::new(472.0, 472.0), 106.0.into());
        frame.fill(
            &base,
            Linear::new(p(0.0, 20.0), p(0.0, 492.0))
                .add_stop(0.0, hex!(0x45413e))
                .add_stop(0.55, hex!(0x3c3836))
                .add_stop(1.0, hex!(0x34312f)),
        );

        let bottom_blade = Path::new(|path| {
            path.move_to(p(118.0, 358.0));
            path.bezier_curve_to(p(122.0, 384.0), p(152.0, 390.0), p(174.0, 374.0));
            path.line_to(p(288.0, 286.0));
            path.bezier_curve_to(p(304.0, 273.0), p(304.0, 249.0), p(288.0, 236.0));
            path.line_to(p(244.0, 256.0));
            path.line_to(p(136.0, 334.0));
            path.bezier_curve_to(p(122.0, 344.0), p(116.0, 350.0), p(118.0, 358.0));
            path.close();
        });
        frame.fill(
            &bottom_blade,
            Linear::new(p(118.0, 236.0), p(300.0, 384.0))
                .add_stop(0.0, hex!(0xd65d0e))
                .add_stop(1.0, hex!(0xaf3a03)),
        );

        let top_blade = Path::new(|path| {
            path.move_to(p(118.0, 154.0));
            path.bezier_curve_to(p(122.0, 128.0), p(152.0, 122.0), p(174.0, 138.0));
            path.line_to(p(288.0, 226.0));
            path.bezier_curve_to(p(304.0, 239.0), p(304.0, 273.0), p(288.0, 286.0));
            path.line_to(p(236.0, 286.0));
            path.line_to(p(136.0, 178.0));
            path.bezier_curve_to(p(122.0, 168.0), p(116.0, 162.0), p(118.0, 154.0));
            path.close();
        });
        frame.fill(
            &top_blade,
            Linear::new(p(118.0, 128.0), p(300.0, 286.0))
                .add_stop(0.0, hex!(0xfabd2f))
                .add_stop(0.45, hex!(0xfe8019))
                .add_stop(1.0, hex!(0xd65d0e)),
        );

        let cursor = Path::rounded_rectangle(p(272.0, 336.0), Size::new(136.0, 44.0), 22.0.into());
        frame.fill(
            &cursor,
            Linear::new(p(0.0, 336.0), p(0.0, 380.0))
                .add_stop(0.0, hex!(0xfbf1c7))
                .add_stop(1.0, hex!(0xd5c4a1)),
        );
        vec![frame.into_geometry()]
    }
}
