# softbuffer 0.4.8 con transparencia en Wayland

Copia de [`softbuffer`](https://github.com/rust-windowing/softbuffer) 0.4.8 con
un único cambio en el código: en `src/backends/wayland/buffer.rs` los búferes se
crean en `Argb8888` en lugar de `Xrgb8888`. Sin él, el compositor ignora el canal
alfa y las esquinas redondeadas de la ventana saldrían negras.

También se quitaron los *benches* y las dependencias de desarrollo.

`Cargo.toml` de Termita la usa con `[patch.crates-io]`. Si `iced` pasa a otra
versión de `softbuffer`, hay que repetir el cambio sobre la nueva o quitar el
parche si ya admite transparencia.
