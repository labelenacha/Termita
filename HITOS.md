# Hitos

Hoja de ruta de Termita por hitos. Se trabaja siempre dentro del hito activo y no se adelanta funcionalidad de hitos posteriores salvo que se pida.

**Hito activo: ninguno.** Hitos 1, 2, 3, 4, 5, 6, 9, 10, 11, 12 y 13 completados.

## Hito 1 — Ventana con consola funcional (COMPLETADO)
- Abrir una ventana nativa.
- Lanzar la shell del usuario (`$SHELL`) dentro de un PTY.
- Renderizar la salida de la shell en la ventana e interpretar las secuencias de escape básicas.
- Enviar la entrada del teclado al PTY.
- Criterio de aceptación: se pueden ejecutar comandos básicos (`ls`, `cd`, `echo`, `cat`) y ver su salida correctamente.

## Hito 2 — Pestañas (COMPLETADO)
- Varias pestañas por ventana, cada una con su propia sesión de shell/PTY independiente.
- Crear, cambiar y cerrar pestañas.
- Reordenar las pestañas arrastrándolas por la barra y, si no caben todas, desplazarlas con la rueda o un deslizador.
- Sacar una pestaña de su ventana para crear una ventana nueva con esa pestaña, **sin reiniciar la sesión** (la sesión debe poder moverse entre ventanas).
- Animaciones: las pestañas se despliegan al abrirse y dejan un hueco que se cierra al cerrarlas o sacarlas; los paneles laterales se deslizan. Duración en `[ui] animation_duration`.

## Hito 3 — Selección de texto y portapapeles (COMPLETADO)
- Seleccionar texto con el ratón: arrastrar (carácter a carácter), doble clic (palabra), triple clic (línea). La selección vive en el `Term` de alacritty (coordenadas del grid), así que sobrevive al desplazamiento por el historial.
- `Ctrl+Shift+C` copia la selección al portapapeles; `Ctrl+Shift+V` pega (con bracketed paste si la shell lo pide).
- Al terminar de seleccionar, el texto va también a la selección primaria (convención de Linux).
- Escribir en el terminal descarta la selección.

## Hito 4 — Panel lateral de carpetas (COMPLETADO)
- Panel lateral izquierdo con la estructura del directorio/proyecto actual en forma de árbol.
- Carpetas expandibles/colapsables.
- El árbol sigue al directorio de trabajo de la pestaña activa: su raíz es ese directorio.
- Menú contextual de los archivos: abrir, abrir su carpeta, escribir la ruta en la terminal y copiar nombre, ruta relativa o ruta absoluta.
- Ancho de los paneles izquierdo y derecho ajustable arrastrando su borde, recordado entre arranques.
- Menú contextual de las carpetas: entrar en ella con la shell y copiar nombre, ruta relativa o ruta absoluta.

## Hito 5 — Plugins (COMPLETADO)
- Sistema de plugins para extender la terminal.
- Plugins iniciales: temas (colores, fuentes) y ajustes de pequeños aspectos de la terminal (cursor, márgenes, opacidad, etc.).

## Hito 6 — Paneles divididos (COMPLETADO)
- Dividir una pestaña en varios paneles (horizontal y vertical), cada uno con su propia sesión.
- Cambiar el foco entre paneles, redimensionarlos y cerrarlos.
- Un panel solo referencia un `SessionId` (como las pestañas en el Hito 2); el árbol del panel lateral sigue al panel con foco.
- Aspecto inspirado en Rex: tarjetas redondeadas con cabecera (título, dividir, maximizar, cerrar), borde en el panel con foco y los demás atenuados. Con un solo panel la pestaña se ve como siempre.
- Los paneles son islas: entre ellos se ve el fondo translúcido de la ventana, como en el margen.
- Efecto al abrir un panel (rebote, elástico, gelatina, caída, deslizamiento, zoom, desvanecimiento o ninguno), con duración e intensidad, en Configuración → Apariencia (`[panes]`).
- Arrastrar una pestaña sobre el terminal la añade como panel, también en otra ventana; la cabecera de un panel se arrastra para recolocarlo, hacerlo pestaña o sacarlo.
- Pendiente para otro momento: paneles flotantes y recordar la disposición entre arranques.

## Hito 7 — Paleta de comandos
- Atajo (p. ej. `Ctrl+Shift+P`) que abre un buscador difuso de acciones: nueva pestaña, dividir panel, abrir/cerrar panel lateral, cambiar tema, etc.
- Registro central de acciones, para que los plugins (Hito 5) puedan añadir las suyas.

## Hito 8 — Bloques de comandos (EN CURSO)
- Agrupar cada comando con su salida en un bloque, usando las marcas de shell integration (OSC 133) que emite `fish`.
- Saltar entre bloques, copiar solo la salida de un bloque y mostrar su estado (código de salida, duración).

## Hito 9 — Historial de comandos (COMPLETADO)
- Historial de los comandos ejecutados, capturado con las marcas del Hito 8 (comando, directorio, código de salida, fecha).
- Buscador del historial (difuso, como la paleta) para insertar o volver a ejecutar un comando.
- Persistencia en disco (`~/.local/share/termita/`) compartida entre pestañas y ventanas.

## Hito 10 — Menú de configuración (COMPLETADO)
- Panel lateral derecho que se abre desde «Configuración» del menú de Termita (`MenuItem::Settings`), igual que «Plugins» abre su panel.
- Ajustes iniciales, aplicados al momento en todas las ventanas sin reiniciar las sesiones y recordados entre arranques:
  - Tamaño de la fuente del terminal (vuelve a medir `CellMetrics`).
  - Tamaño del texto de la interfaz (barra de pestañas, menús y paneles; `[ui] font_size`). Las medidas fijas de cabeceras, menús y paneles se escalan con `Palette::scale` (pensadas para `BASE_TEXT_SIZE` = 13).
  - Atajos de teclado: ver y reasignar las combinaciones de las acciones (nueva pestaña, cerrar, copiar, pegar, etc.).
  - Tamaño de las pestañas de la barra.
  - Padding (margen interior) del texto del terminal.
- Los valores parten de `config.toml` y los cambios hechos desde el menú se guardan aparte en `~/.config/termita/`, sin reescribir el archivo del usuario.

## Hito 11 — Estilos de bloques de comandos (COMPLETADO)
- Elegir el diseño con el que se dibujan los bloques del Hito 8, gestionado desde los plugins igual que los temas: nuevo plugin (p. ej. `Plugin::BlockStyles`) con su pestaña en `plugin_panel.rs` (lista con una muestra dibujada de cada estilo); el elegido se guarda en `PluginStates` y se aplica al momento en todas las ventanas.
- Estilos incorporados:
  - «Barra lateral»: el actual (barra verde/roja a la izquierda, fondo del bloque con foco).
  - «Globo»: el bloque (prompt, orden y salida) dentro de un recuadro de esquinas redondeadas, sin barra lateral; el estado se indica con el color del borde o de la etiqueta.
- Estilos propios en `*.toml` de `~/.config/termita/block_styles/`, con el mismo esquema que `themes.rs` (entrada válida o rota con su error).
- La descripción del estilo (forma, radio, borde, colores, margen) es lógica pura sin `iced`; `terminal_view.rs` solo la interpreta al dibujar. Ojo con el coste de dibujar por software: las esquinas redondeadas no deben romper el repintado en una sola zona de `TerminalPaint`.

## Hito 12 — Tienda de plugins (COMPLETADO)
- Pestaña «Tienda» en el panel derecho, siempre disponible, con una ficha por funcionalidad instalable.
- Primera ficha: temas de Gogh. Asistente paso a paso (conectar, descargar, traducir, elegir, instalar) con buscador, selección, cancelación y reintento; después permite cambiar la selección, actualizar y desinstalar.
- Los temas se instalan en `~/.config/termita/themes/gogh/`, separados de los propios. Termita solo se conecta cuando el usuario lo pide.

## Hito 13 — Barra y paneles translúcidos (COMPLETADO)
- Barra de pestañas, paneles laterales y margen de la ventana translúcidos, con el terminal opaco; opacidad en Configuración → Apariencia (`[window] opacity`, 70 % de fábrica).
- Desenfoque del fondo pedido al compositor con `ext-background-effect-v1`, ceñido a las esquinas redondeadas y con su interruptor (`[window] blur`).
- Solo en Wayland con dibujo por software, como las esquinas redondeadas.
