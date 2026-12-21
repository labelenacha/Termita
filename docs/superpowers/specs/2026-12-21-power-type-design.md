# Plugin «Power type» — diseño corto

## Intención
Que escribir en Termita sea más divertido, como el «power mode» de los editores: cada tecla escrita suelta una pequeña explosión de partículas donde aparece la letra.

## Objetivos
- Plugin `Plugin::PowerType` («Power type»), inactivo por defecto, con interruptor en el panel de Plugins.
- Cada tecla que escribe algo en el PTY (incluidos Enter y Retroceso) suelta 8–12 partículas cuadradas en la celda del cursor; saltan hacia arriba y a los lados, caen por gravedad y se desvanecen.
- Color: el del cursor del tema.
- Ajustes en Configuración → Apariencia, sección «Power type» visible solo con el plugin activo: partículas por tecla, vida (ms), tamaño (px) y fuerza. Base en `[power_type]` de `config.toml`.

## No objetivos
- Temblor de pantalla y contador de combo (descartados por el usuario).

## Anti-objetivos
- Que la salida de los programas, los atajos de Termita o la pantalla alternativa (`vim`, `btop`) disparen partículas.
- Que animar las partículas obligue a repintar el terminal entero en cada frame, o que escribir muy rápido ralentice la pantalla (tope de partículas vivas).

## Enfoques
1. **Detectar el movimiento del cursor** en `TerminalPaint::update` (como la estela). Descartado: también dispara con la salida de los programas.
2. **La app avisa de cada pulsación (elegido):** `app.rs` cuenta las teclas que envía al PTY por sesión y pasa el contador a la vista; cuando cambia, `TerminalPaint::update` suelta partículas en la celda del cursor. Solo dispara al escribir.
3. **Partículas en el estado de la app** con una suscripción de frames. Descartado: repintaría vía `update`/`view` de toda la app en cada frame.

## Cómo (decidido)
- Mismo camino que la estela del cursor: `PowerTypeConfig` en `config.rs`, `Setting::Power*` con rango en `settings.rs` (+ `Setting::POWER` para la sección), `PowerOptions` en `terminal_view.rs`, partículas en `PaintState`, dibujadas en la capa superior fuera de la huella, frames pedidos solo mientras queden partículas.
- Nada en la pantalla alternativa.

## Para quien lo construya
- Rangos y valores por defecto de los ajustes, la forma exacta de la explosión y el tope de partículas vivas.
- La lógica de las partículas (generar, avanzar, caducar) sin `iced`, con tests.
