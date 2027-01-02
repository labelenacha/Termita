//! Panel lateral derecho de configuración.
//!
//! Se abre desde «Configuración» del menú de Termita. Tiene dos pestañas:
//! «Apariencia» (tamaño de la fuente, padding y tamaño de las pestañas, con un
//! deslizador y botones `−`/`+`) y «Atajos» (la combinación de cada acción;
//! un clic en ella espera la nueva). Los cambios se aplican al momento en
//! todas las ventanas; la app los guarda en `settings.toml`.

use iced::widget::text::Shaping;
use iced::widget::{Space, button, column, container, row, scrollable, slider, text, toggler};
use iced::{Alignment, Background, Border, Element, Fill, window};

use crate::app::Message;
use crate::config::{ColorScheme, Config};
use crate::keybindings::{Action, Keymap};
use crate::pane_motion::PaneEffect;
use crate::plugin_panel::{card_style, flat_button, toggler_style};
use crate::settings::{Setting, Settings};
use crate::sidebar::{BASE_TEXT_SIZE, Palette, row_style};
use crate::terminal_view::color;
use crate::translucency::Translucency;

/// Ancho del panel en píxeles lógicos.
pub const WIDTH: f32 = 320.0;

/// Ancho de fábrica del panel con un tamaño de texto dado.
pub fn width(text_size: f32) -> f32 {
    WIDTH * text_size / BASE_TEXT_SIZE
}
const HEADER_HEIGHT: f32 = 30.0;

/// Pestañas del panel de configuración.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Shortcuts,
}

impl SettingsTab {
    const ALL: [SettingsTab; 2] = [SettingsTab::Appearance, SettingsTab::Shortcuts];

    fn label(self) -> &'static str {
        match self {
            SettingsTab::Appearance => "APARIENCIA",
            SettingsTab::Shortcuts => "ATAJOS",
        }
    }
}

/// Lo que muestra el panel.
pub struct SettingsContent<'a> {
    pub tab: SettingsTab,
    pub settings: &'a Settings,
    pub config: &'a Config,
    pub keymap: &'a Keymap,
    /// Acción cuyo atajo se está esperando en esta ventana.
    pub capturing: Option<Action>,
    /// Plugin «Estela del cursor» activo: se muestran sus ajustes.
    pub trail: bool,
    /// Plugin «Power type» activo: se muestran sus ajustes.
    pub power: bool,
    /// ¿Puede ser transparente la ventana? Si no, no se muestran sus ajustes.
    pub transparency: bool,
}

pub fn view<'a>(
    window: window::Id,
    content: SettingsContent<'a>,
    scheme: &ColorScheme,
    text_size: f32,
    // Radio de la esquina de la ventana que toca el panel.
    corner_radius: f32,
    translucency: Translucency,
) -> Element<'a, Message> {
    let palette = Palette::from_scheme(scheme, text_size).with_translucency(translucency);

    let tabs = SettingsTab::ALL
        .into_iter()
        .map(|tab| tab_button(window, tab, tab == content.tab, palette));
    let close = button(
        text("×")
            .size(palette.text_size + 2.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 7])
    .on_press(Message::ToggleSettingsPanel(window))
    .style(move |_theme, status| flat_button(status, palette));
    let header = container(
        row![]
            .extend(tabs)
            .spacing(2)
            .align_y(Alignment::Center)
            .push(Space::new().width(Fill))
            .push(close),
    )
    .padding(iced::Padding::new(0.0).left(6).right(6))
    .height(palette.scale(HEADER_HEIGHT))
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = match content.tab {
        SettingsTab::Appearance => {
            let card = |setting| setting_card(setting, content.settings, content.config, palette);
            let mut cards = column![]
                .extend(
                    Setting::ALL
                        .into_iter()
                        .filter(|setting| {
                            !Setting::TRAIL.contains(setting)
                                && !Setting::PANES.contains(setting)
                                && !Setting::POWER.contains(setting)
                                && *setting != Setting::Opacity
                        })
                        .map(card),
                )
                .extend(
                    content
                        .transparency
                        .then(|| {
                            [
                                card(Setting::Opacity),
                                blur_card(content.settings, content.config, palette),
                            ]
                        })
                        .into_iter()
                        .flatten(),
                )
                .spacing(6)
                .padding([0, 8]);
            let effect = content.settings.pane_effect(content.config);
            cards = cards
                .push(
                    container(
                        text("Paneles de una pestaña")
                            .size(palette.text_size - 1.0)
                            .color(color(palette.dim_text)),
                    )
                    .padding(iced::Padding::new(0.0).top(8)),
                )
                .push(pane_effect_card(content.settings, effect, palette));
            if effect != PaneEffect::None {
                cards = cards.push(card(Setting::PaneDuration));
            }
            if effect.has_strength() {
                cards = cards.push(card(Setting::PaneStrength));
            }
            if content.trail {
                cards = cards
                    .push(
                        container(
                            text("Estela del cursor")
                                .size(palette.text_size - 1.0)
                                .color(color(palette.dim_text)),
                        )
                        .padding(iced::Padding::new(0.0).top(8)),
                    )
                    .extend(Setting::TRAIL.into_iter().map(card));
            }
            if content.power {
                cards = cards
                    .push(
                        container(
                            text("Power type")
                                .size(palette.text_size - 1.0)
                                .color(color(palette.dim_text)),
                        )
                        .padding(iced::Padding::new(0.0).top(8)),
                    )
                    .extend(Setting::POWER.into_iter().map(card));
            }
            cards.into()
        }
        SettingsTab::Shortcuts => shortcuts(window, &content, palette),
    };

    let reset_all = container(
        button(
            text("Restablecer todo")
                .size(palette.text_size - 1.0)
                .color(color(palette.dim_text)),
        )
        .padding([4, 10])
        .on_press(Message::ResetAllSettings)
        .style(move |_theme, status| flat_button(status, palette)),
    )
    .width(Fill)
    .padding(8)
    .align_x(Alignment::End);

    container(column![
        header,
        scrollable(body).width(Fill).height(Fill),
        reset_all
    ])
    .width(Fill)
    .height(Fill)
    .style(move |_theme| container::Style {
        background: palette
            .translucency
            .same(palette.background)
            .map(Background::Color),
        border: Border {
            radius: iced::border::bottom_right(corner_radius),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

fn tab_button<'a>(
    window: window::Id,
    tab: SettingsTab,
    active: bool,
    palette: Palette,
) -> Element<'a, Message> {
    let label = text(tab.label())
        .size(palette.text_size - 2.0)
        .color(color(if active {
            palette.text
        } else {
            palette.dim_text
        }))
        .font(iced::Font {
            weight: if active {
                iced::font::Weight::Bold
            } else {
                iced::font::Weight::Normal
            },
            ..iced::Font::default()
        });
    button(label)
        .padding([3, 7])
        .on_press(Message::SettingsTabSelected(window, tab))
        .style(move |_theme, status| row_style(status, active, palette))
        .into()
}

/// Botón `↺` que vuelve al valor de `config.toml`.
fn reset_button<'a>(on_press: Message, palette: Palette) -> Element<'a, Message> {
    button(
        text("↺")
            .size(palette.text_size)
            .shaping(Shaping::Advanced)
            .color(color(palette.dim_text)),
    )
    .padding([0, 6])
    .on_press(on_press)
    .style(move |_theme, status| flat_button(status, palette))
    .into()
}

fn small_button<'a>(
    label: &'static str,
    on_press: Message,
    palette: Palette,
) -> Element<'a, Message> {
    button(
        text(label)
            .size(palette.text_size + 1.0)
            .shaping(Shaping::Advanced)
            .color(color(palette.text)),
    )
    .padding([0, 8])
    .on_press(on_press)
    .style(move |_theme, status| flat_button(status, palette))
    .into()
}

fn setting_card<'a>(
    setting: Setting,
    settings: &Settings,
    config: &Config,
    palette: Palette,
) -> Element<'a, Message> {
    let value = settings.value(setting, config);
    let (min, max, step) = setting.range();

    let mut title = row![
        text(setting.label())
            .size(palette.text_size)
            .color(color(palette.text))
            .width(Fill),
        text(format!("{value:.0} {}", setting.unit()))
            .size(palette.text_size - 1.0)
            .color(color(palette.dim_text)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if settings.is_changed(setting) {
        title = title.push(reset_button(Message::ResetSetting(setting), palette));
    }

    let control = row![
        small_button("−", Message::CommitSetting(setting, value - step), palette),
        slider(min..=max, value, move |v| Message::ChangeSetting(
            setting, v
        ))
        .step(step)
        .on_release(Message::SaveSettings)
        .style(move |_theme, status| slider_style(status, palette)),
        small_button("+", Message::CommitSetting(setting, value + step), palette),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let origin = if settings.is_changed(setting) {
        format!(
            "config.toml: {:.0} {}",
            setting.base(config),
            setting.unit()
        )
    } else {
        "valor de config.toml".to_owned()
    };

    card(
        column![
            title,
            control,
            text(origin)
                .size(palette.text_size - 2.0)
                .color(color(palette.dim_text))
        ]
        .spacing(6)
        .into(),
        palette,
    )
}

/// Interruptor del desenfoque de lo que se ve a través de la ventana.
fn blur_card<'a>(settings: &Settings, config: &Config, palette: Palette) -> Element<'a, Message> {
    let mut title = row![
        text("Desenfocar el fondo")
            .size(palette.text_size)
            .color(color(palette.text))
            .width(Fill),
        toggler(settings.blur(config))
            .size(16)
            .on_toggle(Message::SetBlur)
            .style(move |_theme, status| toggler_style(status, palette)),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if settings.is_blur_changed() {
        title = title.push(reset_button(Message::ResetBlur, palette));
    }
    let description =
        text("Solo se nota con menos del 100 % de opacidad y si el escritorio lo admite.")
            .size(palette.text_size - 2.0)
            .color(color(palette.dim_text));
    card(column![title, description].spacing(6).into(), palette)
}

/// Efecto con el que aparece un panel nuevo.
fn pane_effect_card<'a>(
    settings: &Settings,
    current: PaneEffect,
    palette: Palette,
) -> Element<'a, Message> {
    let mut title = row![
        text("Efecto al abrir un panel")
            .size(palette.text_size)
            .color(color(palette.text))
            .width(Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if settings.is_pane_effect_changed() {
        title = title.push(reset_button(Message::SetPaneEffect(None), palette));
    }
    let choices = PaneEffect::ALL.into_iter().map(|effect| {
        let active = effect == current;
        button(
            text(effect.label())
                .size(palette.text_size - 1.0)
                .color(color(if active {
                    palette.text
                } else {
                    palette.dim_text
                })),
        )
        .padding([4, 9])
        .on_press(Message::SetPaneEffect(Some(effect)))
        .style(move |_theme, status| key_style(status, active, palette))
        .into()
    });
    let choices = row(choices).spacing(4).wrap().vertical_spacing(4);
    let description = text(format!(
        "{} Con varios paneles abiertos, al elegirlo se ve en el activo.",
        current.description()
    ))
    .size(palette.text_size - 2.0)
    .color(color(palette.dim_text));
    card(
        column![title, choices, description].spacing(8).into(),
        palette,
    )
}

fn shortcuts<'a>(
    window: window::Id,
    content: &SettingsContent<'a>,
    palette: Palette,
) -> Element<'a, Message> {
    let hint = text(
        "Clic en un atajo y pulsa la nueva combinación. \
         Escape cancela; Retroceso deja la acción sin atajo.",
    )
    .size(palette.text_size - 2.0)
    .color(color(palette.dim_text));

    let rows = Action::ALL.into_iter().map(|action| {
        let capturing = content.capturing == Some(action);
        let label = if capturing {
            "Pulsa una tecla…".to_owned()
        } else {
            content
                .keymap
                .combo(action)
                .map_or_else(|| "—".to_owned(), ToString::to_string)
        };
        let combo = button(
            text(label)
                .size(palette.text_size - 1.0)
                .shaping(Shaping::Advanced)
                .color(color(if capturing {
                    palette.accent
                } else {
                    palette.text
                })),
        )
        .padding([3, 8])
        .on_press(Message::CaptureBinding(window, action))
        .style(move |_theme, status| key_style(status, capturing, palette));

        let mut line = row![
            text(action.label())
                .size(palette.text_size - 1.0)
                .color(color(palette.text))
                .width(Fill),
            combo,
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        line = if content.settings.is_binding_changed(action) {
            line.push(reset_button(Message::ResetBinding(action), palette))
        } else {
            // Mismo hueco que el botón, para que las combinaciones se alineen.
            line.push(Space::new().width(26))
        };
        container(line).padding([3, 4]).into()
    });

    column![container(hint).padding([2, 4])]
        .extend(rows)
        .spacing(2)
        .padding([0, 8])
        .into()
}

fn card<'a>(content: Element<'a, Message>, palette: Palette) -> Element<'a, Message> {
    container(content)
        .width(Fill)
        .padding([8, 10])
        .style(move |_theme| card_style(palette))
        .into()
}

/// Combinación con aspecto de tecla; resaltada mientras espera una nueva.
fn key_style(status: button::Status, capturing: bool, palette: Palette) -> button::Style {
    let surface = palette.background.mix(palette.text, 0.08);
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => surface.mix(palette.text, 0.08),
        button::Status::Active | button::Status::Disabled => surface,
    };
    button::Style {
        background: Some(Background::Color(color(background))),
        border: Border {
            color: color(if capturing {
                palette.accent
            } else {
                palette.text.mix(palette.background, 0.8)
            }),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..button::Style::default()
    }
}

fn slider_style(status: slider::Status, palette: Palette) -> slider::Style {
    let handle = match status {
        slider::Status::Active => palette.text,
        slider::Status::Hovered | slider::Status::Dragged => palette.text.mix(palette.accent, 0.3),
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(color(palette.accent)),
                Background::Color(color(palette.text.mix(palette.background, 0.75))),
            ),
            width: 4.0,
            border: Border {
                radius: 2.0.into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.0 },
            background: Background::Color(color(handle)),
            border_width: 0.0,
            border_color: iced::Color::TRANSPARENT,
        },
    }
}
