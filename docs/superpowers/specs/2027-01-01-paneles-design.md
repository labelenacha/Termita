# Paneles dentro de una pestaña (Hito 6)

**Qué y por qué.** Dividir una pestaña en varios terminales con el aspecto de Rex
(Superlogical) y poder crear paneles arrastrando pestañas o ventanas de una sola
pestaña sobre el terminal. Diseño aprobado en la conversación.

## Diseño

- Con un panel, la pestaña se ve como siempre. Con varios, cada uno es una tarjeta
  (radio 10, hueco 7) con cabecera: título y, en el que tiene el foco, dividir a la
  derecha, dividir abajo, maximizar y cerrar. El foco se marca en el borde; los demás
  paneles se atenúan y su cursor queda hueco.
- Clic = foco. Carpetas, copiar, pegar y los atajos siguen al panel con foco.
- Arrastrar el hueco cambia el reparto (un solo cambio de tamaño, al soltar); doble
  clic los iguala.
- Cerrar un panel cede el sitio a los demás; con el último se cierra la pestaña.
- Atajos: `Ctrl+Shift+E`/`S` dividir, `Alt+Shift+flechas` foco, `Ctrl+Shift+Enter`
  maximizar, `Ctrl+Shift+W` cerrar. Los de Rex con `Alt` chocan con fish.
- Arrastrar una pestaña sobre el terminal ilumina la mitad donde caerá. La cabecera de
  un panel se arrastra a otro panel, a la barra (pestaña nueva) o fuera (ventana nueva).
- Entre ventanas se coge la pestaña, no la barra: al mover una ventana, Wayland no
  dice dónde se suelta. El botón pulsado retiene el puntero en la ventana de origen;
  al soltarlo, la ventana de Termita que recibe el puntero es la de destino. Si ninguna
  lo recibe en 150 ms, se abre una ventana nueva. Sin resalte en la de destino.
- Fuera: paneles flotantes, guardar la disposición entre arranques.

## Enfoques considerados

1. **Modelo puro propio + widget que coloca** (elegido): las sesiones siguen fuera de la
   vista y la misma geometría sirve para dibujar y para soltar.
2. `pane_grid` de iced: trae divisores y arrastre, pero no acepta pestañas de fuera ni
   de otra ventana.
3. Arrastrar y soltar de Wayland (`wl_data_device`): daría resalte entre ventanas a
   cambio de mucho protocolo a mano.

## Plan

1. `src/panes.rs`: `PaneLayout<T>` (árbol, foco, maximizado) con `split`, `insert`,
   `remove`, `neighbor`, `rects`, `dividers`, `set_ratio`, `balance`; tests.
2. `TabId` en `workspace.rs`; la app guarda `layouts: HashMap<TabId, PaneLayout<SessionId>>`.
3. `src/pane_view.rs`: widget que coloca tarjetas, divisores, foco y zona de destino.
4. Acciones nuevas en `keybindings.rs` y cierre por panel.
5. Arrastre: destino (`DropTarget`) a partir de la posición; soltar entre ventanas.
6. Prueba en KWin virtual, documentación, merge e instalación.

Casos a vigilar: la shell de un panel termina sola; se cierra un panel durante un
arrastre; se suelta un panel sobre sí mismo; pestaña única arrastrada a su propio
terminal; panel maximizado al dividir, cerrar o mover el foco.
