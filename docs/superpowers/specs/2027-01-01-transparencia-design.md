# Barra y paneles translúcidos — diseño corto

Estado: aprobado el 2027-01-01. Prototipo probado en KWin 6.8.4 (rama `prueba-desenfoque`): el desenfoque funciona sobre la superficie de `winit`, y cerrar una de dos ventanas desde el compositor no afecta a la otra. Una región sin recortar asoma por las esquinas redondeadas.

## Intención
Que Termita tenga el aspecto medio acrílico de Dolphin (Kvantum, WhiteSurDark) sin perder legibilidad en el terminal: se ve el escritorio, desenfocado, a través de la barra y los paneles.

## Objetivos
- **Translúcidos:** la barra de pestañas, las pestañas en segundo plano, los paneles laterales (izquierdo y derechos, con sus tarjetas) y el margen de la ventana.
- **Opacos:** el terminal, la pestaña activa (se funde con él), una pestaña mientras se arrastra, los menús, los diálogos y todo el texto e iconos.
- Desenfoque de lo que hay detrás, pedido al compositor y ceñido a la forma de la ventana, esquinas redondeadas incluidas.
- En Configuración → Apariencia: «Opacidad de la barra y los paneles» (30–100 %, paso 5) y el interruptor «Desenfocar el fondo». Se aplican al momento en todas las ventanas.
- Base en `[window]` de `config.toml`: `opacity = 70` y `blur = true`. 70 equivale a lo que usa Dolphin (el usuario lo eligió de fábrica al probarlo; el diseño inicial proponía 100).
- Con la ventana maximizada se mantiene el efecto, con esquinas rectas.

## No objetivos
- Terminal translúcido (descartado por el usuario).
- Transparencia en X11 o con `renderer = "gpu"`: la ventana sigue opaca.
- Ajustar la intensidad del desenfoque: la decide el compositor.

## Anti-objetivos
- Que con opacidad 100 cambie algún color respecto a la versión actual.
- Que las capas sumen opacidad y se noten zonas o costuras más oscuras.
- Que asome desenfoque fuera de las esquinas redondeadas.
- Que un compositor sin soporte impida arrancar o cierre Termita.

## Enfoques
1. **Transparencia y desenfoque pedido por Termita con `ext-background-effect-v1` (elegido).** El mismo resultado que Dolphin; cuesta un módulo y dos dependencias directas.
2. **Solo transparencia.** Descartado: el fondo nítido distrae.
3. **Regla de opacidad de KWin.** Descartado: también vuelve translúcido el texto y no desenfoca.

La opción `blur` de `iced` no sirve aquí: `winit` 0.30.13 solo habla `org_kde_kwin_blur_manager`, que KWin 6.8.4 no anuncia en este equipo. Sí anuncia `ext_background_effect_manager_v1`.

## Cómo

### Pintado
- El fondo que `Termita::view` pinta bajo toda la ventana ya tiene el mismo color que la barra y los paneles. Pasa a llevar la opacidad elegida y es el **único** que la aplica.
- Con opacidad menor que 100, la barra y los paneles dejan de pintar su fondo, para no sumar capas.
- Las pestañas en segundo plano y las tarjetas se pintan como un tinte suave sobre ese fondo, calculado para dar el color actual con opacidad 100.
- El terminal y las curvas que lo unen a la pestaña activa se pintan encima, opacos, como ahora.
- La ventana se crea transparente siempre que haya soporte, no solo con esquinas redondeadas: así el ajuste funciona sin reiniciar. `rounded_corners_supported` pasa a llamarse según lo que comprueba: si se admite transparencia.

### Desenfoque
- Módulo nuevo `src/background_blur.rs`, único que habla con Wayland. Obtiene la superficie con `iced::window::run` y usa la conexión que ya abrió `winit`, con su propia cola de eventos.
- Comprueba que el compositor anuncia el protocolo y la capacidad `blur`. Si falta, lo anota en el log y queda la transparencia sin desenfoque.
- La región es el rectángulo de la ventana con las esquinas recortadas por filas. Ese cálculo es lógica pura con tests.
- La región se renueva al abrir, redimensionar, maximizar o cambiar los ajustes, y se retira con opacidad 100 o el desenfoque apagado. Solo surte efecto en el siguiente `commit` de la superficie, así que hay que asegurar un redibujado.
- La región solo se cambia dentro de `window::run`, que no se ejecuta si la ventana ya no existe: hacerlo con la superficie destruida es un error de protocolo que cerraría todas las ventanas. El objeto del efecto se destruye al recibir `WindowClosed`, algo que el protocolo sí permite.

### Dependencias nuevas
`wayland-client` (con `system`) y `wayland-protocols` (con `client` y `staging`). Ambas ya se compilan a través de `winit`; se usan las mismas versiones de `Cargo.lock`.

## Orden de trabajo
1. **Prueba desechable** del desenfoque en KWin: confirma que se puede usar la superficie de `winit` y que cerrar y redimensionar ventanas es seguro. Si falla, se para y se revisa el enfoque.
2. Ajustes y configuración.
3. Pintado translúcido.
4. Desenfoque definitivo.
5. Documentación: `README.md`, `CLAUDE.md` e hito nuevo en `HITOS.md`.

## Comprobación
- Tests: región con esquinas, tintes iguales a los colores actuales con opacidad 100, y lectura y guardado de los ajustes.
- Capturas en un KWin aparte con opacidad 100 (comparada con la versión actual) y 70, con paneles abiertos y cerrados, y maximizada.
- Memoria (`VmRSS`, en release) y fluidez al escribir y al redimensionar, antes y después.
- A mano, por el usuario: arrastrar pestañas, sacarlas a otra ventana y cerrar una de varias ventanas.

## Para quien lo construya
- El aspecto exacto del interruptor, el texto del log y cómo forzar el redibujado.
