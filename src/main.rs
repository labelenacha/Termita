//! Termita: emulador de terminal de uso personal.

mod app;
mod colors;
mod config;
mod file_tree;
mod input;
mod session;
mod sidebar;
mod tab_bar;
mod terminal_view;
mod workspace;

use app::Termita;
use config::Config;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    let config = Config::load();

    // `daemon` permite varias ventanas; Termita sale cuando se cierra la última.
    iced::daemon(
        move || Termita::boot(config.clone()),
        Termita::update,
        Termita::view,
    )
    .title(Termita::title)
    .subscription(Termita::subscription)
    .theme(Termita::theme)
    .antialiasing(true)
    .run()
}
