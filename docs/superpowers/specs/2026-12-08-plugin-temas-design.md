# Plugin de temas — diseño

Fecha: 2026-12-08 · Hito 5 (plugins iniciales: temas)

## Intención

Poder cambiar la paleta de colores de Termita desde la propia aplicación,
eligiendo entre temas incorporados y temas propios guardados como archivos,
sin reiniciar ni perder las sesiones.

## Objetivos

- El panel lateral derecho (el de «Plugins») pasa a tener pestañas, como el
  izquierdo: **Plugins** (los interruptores actuales) y **Temas**.
- La pestaña Temas lista los temas disponibles; un clic aplica el tema a todas
  las ventanas al instante (terminal, pestañas, paneles).
- Temas de dos orígenes:
  - **Incorporados** en el binario. El primero es «Predeterminado»: los
    `[colors]` de `config.toml` (o los de serie si no hay).
  - **Del usuario:** cada `*.toml` de `~/.config/termita/themes/`.
- El tema elegido se recuerda entre arranques.

## No objetivos

- Fuentes en los temas (requiere volver a medir celdas y redimensionar los
  PTY): queda para un paso posterior. El formato deja sitio para `[font]`.
- Ajustes de cursor, márgenes, opacidad (otro plugin del Hito 5).
- Refresco automático de la carpeta con `notify`.
- Editor de temas dentro de la aplicación.

## Anti-objetivos

- Que la vista previa no coincida con lo que se aplica.
- Que un archivo de tema roto impida arrancar o deje la paleta a medias.

## Enfoques considerados

1. **El tema sustituye la paleta entera** — *elegido.* `[colors]` de
   `config.toml` es el tema «Predeterminado»; elegir otro reemplaza toda la
   paleta. Simple y predecible: lo que se ve en la vista previa es lo que se
   aplica.
2. **Tema como base + `config.toml` encima.** Permite retoques sobre cualquier
   tema, pero cambiar de tema no cambia algunos colores y la vista previa
   miente. Descartado.

## Diseño

### Panel derecho con pestañas

- `plugin_panel.rs` gana un selector de pestañas en la cabecera (mismo estilo
  que las pestañas del panel izquierdo): `Plugins` y `Temas`.
- La pestaña Temas solo existe si el plugin `Themes` está activo. Si se
  desactiva estando en ella, el panel vuelve a Plugins. Activo por defecto.
- La pestaña elegida vive por ventana (como la apertura del panel).
- Desactivar el plugin `Themes` vuelve a la paleta «Predeterminado».

### Lista de temas

- Cada fila: nombre, origen (incorporado / archivo) y una tira de muestras
  (fondo + 8 colores ANSI normales), con el tema activo resaltado.
- Archivos con errores: aparecen en la lista atenuados, con el motivo, sin
  poder aplicarse.
- La carpeta se vuelve a leer cada vez que se abre la pestaña Temas, y con un
  botón `⟳` en la cabecera.

### Formato de archivo

```toml
name = "Mi tema"          # opcional; si falta, el nombre del archivo
[colors]                  # mismos campos que [colors] de config.toml
background = "#1d1f21"
foreground = "#c5c8c6"
normal = ["#282a2e", "#a54242", "#8c9440", "#de935f", "#5f819d", "#85678f", "#5e8d87", "#707880"]
```

Los campos ausentes toman los valores por defecto de `ColorScheme`. Campos
desconocidos → error (como `config.toml`).

### Persistencia

- La elección se guarda en `plugins.toml` como identificador estable:
  `builtin:<id>` o `file:<nombre-de-archivo>`.
- Si al arrancar el tema guardado no existe o tiene errores: se usa
  «Predeterminado» y se avisa en el log (sin borrar la elección guardada).

### Aplicación

- `Termita` mantiene la paleta efectiva aparte de `config.colors`; todas las
  vistas leen la efectiva. Cambiar de tema solo cambia esa paleta (no hay que
  tocar sesiones ni PTY).

### Código

- Nuevo `src/themes.rs` (sin `iced`): `Theme`, `ThemeId`, temas incorporados,
  lectura de la carpeta (`ThemeEntry` = tema válido o error), parseo desde
  TOML. Con tests unitarios.
- `plugins.rs`: nuevo `Plugin::Themes`; `PluginStates` guarda también el tema
  elegido.
- `plugin_panel.rs`: pestañas y lista de temas.
- `app.rs`: mensajes (cambiar pestaña del panel, refrescar temas, aplicar
  tema), paleta efectiva.
- README (hoja de ruta + sección de temas con el formato) y CLAUDE.md
  (tabla de módulos).

## A criterio del constructor

- Qué temas incorporados además de «Predeterminado» (propuesta: un par de
  oscuros y uno claro, con paletas de licencia libre).
- Detalles visuales de la fila y de las pestañas, siguiendo el estilo actual
  derivado de la paleta.
