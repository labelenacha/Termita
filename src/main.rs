//! Termita: emulador de terminal de uso personal.

mod about;
mod app;
mod background_blur;
mod block_styles;
mod blocks;
mod colors;
mod config;
mod file_tree;
mod fonts;
mod gogh;
mod history;
mod input;
mod keybindings;
mod links;
mod motion;
mod pane_motion;
mod pane_view;
mod panel_resize;
mod panes;
mod plugin_panel;
mod plugins;
mod power_type;
mod reveal;
mod session;
mod settings;
mod settings_panel;
mod sidebar;
mod store;
mod store_panel;
mod tab_bar;
mod tab_strip;
mod terminal_view;
mod themes;
mod translucency;
mod window_frame;
mod workspace;

use app::Termita;
use config::{Config, Renderer};

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    let config = Config::load();
    select_renderer(config.renderer);

    // `daemon` permite varias ventanas; Termita sale cuando se cierra la última.
    iced::daemon(
        move || Termita::boot(config.clone()),
        Termita::update,
        Termita::view,
    )
    .title(Termita::title)
    .subscription(Termita::subscription)
    .theme(Termita::theme)
    .style(Termita::style)
    .antialiasing(true)
    .run()
}

/// Elige el motor de dibujo de iced, que solo se puede fijar por variables de
/// entorno. Si el usuario ya las definió, se respetan.
fn select_renderer(renderer: Renderer) {
    let mut vars = vec![];
    match renderer {
        // `wgpu` queda de respaldo por si el software no pudiera arrancar.
        Renderer::Software => vars.push(("ICED_BACKEND", "tiny-skia,wgpu")),
        Renderer::Gpu => {
            vars.push(("ICED_BACKEND", "wgpu,tiny-skia"));
            // OpenGL y la GPU integrada: para un terminal sobra y ahorra
            // batería. Con Vulkan, iced elige alfa premultiplicado y en
            // Hyprland la ventana sale vacía (Radeon/RADV) o translúcida
            // (NVIDIA); OpenGL se ve bien y gasta ~10 MB más.
            vars.push(("WGPU_BACKEND", "gl"));
            vars.push(("WGPU_POWER_PREF", "low"));
        }
    }
    for (key, value) in vars {
        if std::env::var_os(key).is_none() {
            // SAFETY: se llama al principio de `main`, antes de que exista
            // ningún otro hilo que pueda leer o escribir el entorno.
            unsafe { std::env::set_var(key, value) };
        }
    }
}
