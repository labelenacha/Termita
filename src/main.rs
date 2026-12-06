//! Termita: emulador de terminal de uso personal.

mod app;
mod colors;
mod config;
mod input;
mod session;
mod terminal_view;

use app::Termita;
use config::Config;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    let config = Config::load();
    let window_size = (config.window.width, config.window.height);

    iced::application(
        move || Termita::new(config.clone()),
        Termita::update,
        Termita::view,
    )
    .title(Termita::title)
    .subscription(Termita::subscription)
    .theme(Termita::theme)
    .window_size(window_size)
    .antialiasing(true)
    .run()
}
