# Tienda de plugins y temas de Gogh — diseño corto

## Intención
Una tienda dentro de Termita desde la que añadir funciones. La primera: instalar temas de [Gogh](https://github.com/Gogh-Co/Gogh) con un asistente paso a paso, sin escribir archivos a mano.

## Objetivos
- Pestaña «Tienda» en el panel derecho, siempre disponible, con una ficha por funcionalidad.
- Ficha «Temas de Gogh»: dice qué se descarga, de dónde y dónde se guarda. Asistente: conectar → descargar → traducir → **elegir** → instalar. Los pasos avanzan solos salvo elegir; se puede cancelar.
- Elegir: lista con buscador (nombre, «claro», «oscuro»), muestra de colores, marcar y quitar todos los que coinciden.
- Si un paso falla, se ve el motivo y «Reintentar». Lo ya instalado no se toca hasta tener todo escrito.
- Los temas mal formados se omiten y se cuentan.
- Los temas instalados salen en «Temas» marcados como «Gogh». «Cambiar o actualizar» repite el asistente con los instalados ya marcados; «Desinstalar» los quita. Si el tema en uso desaparece, vuelve el predeterminado.

## No objetivos
- Plugins de terceros con código, catálogo remoto de la tienda, actualizaciones automáticas.

## Anti-objetivos
- Conectarse a Internet sin que el usuario lo pida.
- Bloquear la terminal o hacerla lenta con cientos de temas.
- Tocar los temas propios del usuario.

## Enfoques
1. **Clonar el repositorio con `git`.** 13 MB para usar 1; exige `git`. Descartado.
2. **Descargar `data/themes.json` del repositorio con `curl` (elegido).** 1,1 MB, todos los temas ya normalizados. Exige `curl`, presente en casi cualquier Linux.
3. **Cliente HTTP en Rust (`ureq` + TLS).** Sin programa externo, pero añade muchas dependencias. Descartado.

El usuario eligió instalar una selección en vez de todos.

## Cómo
- `gogh.rs` (sin `iced`): descarga, traducción (`serde_json`, única dependencia nueva), instalación en `~/.config/termita/themes/gogh/` escribiendo una carpeta nueva e intercambiándola, y desinstalación.
- `store.rs` (sin `iced`): etapas del asistente y selección. Es global, no por ventana; cada ejecución lleva un número para descartar mensajes de una cancelada.
- `store_panel.rs`: vista de la pestaña.
- `themes.rs`: `ThemeId::Gogh(archivo)`, clave `gogh:<archivo>`.
- El color de selección, que Gogh no trae, es el fondo mezclado un 20 % con el texto.
- «Temas» y la lista de elegir solo crean las filas visibles, como el historial.

## Plan
1. `gogh.rs` con tests de traducción, instalación, conservación y desinstalación.
2. `themes.rs`: identificador y lectura de la carpeta `gogh`.
3. `store.rs` con tests de las etapas.
4. `store_panel.rs`, filas visibles en «Temas» e integración en `app.rs`.
5. Prueba con la red real y en la ventana; README, HITOS y CLAUDE.md.
