//! Aplicación `iced` multiventana: estado, mensajes, actualización y vista.
//!
//! Estructura: las sesiones viven en `sessions`, independientes de cualquier
//! ventana. El [`Workspace`] dice qué pestañas tiene cada ventana y su
//! [`PaneLayout`], qué sesiones muestra cada pestaña, así que mover una pestaña o
//! un panel no reinicia su shell.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use anyhow::Context;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key, Modifiers};
use iced::mouse::{self, ScrollDelta};
use iced::widget::{column, container, mouse_area, pin, row, stack};
use iced::{
    Animation, Border, Element, Event, Fill, Padding, Point, Rectangle, Size, Subscription, Task,
    Theme, Vector, window,
};

use crate::about;
use crate::background_blur::{self, BlurShape};
use crate::block_styles::{self, BlockStyle, BlockStyleEntry, BlockStyleId};
use crate::config::{ColorScheme, Config};
use crate::file_tree::{FileTree, TreeOptions};
use crate::fonts;
use crate::gogh;
use crate::history::History;
use crate::input;
use crate::keybindings::{Action, KeyCombo, Keymap};
use crate::links::Link;
use crate::motion::{self, Slot, TabMotion};
use crate::pane_motion::PaneEffect;
use crate::pane_view::{self, PaneAction, PaneContent, PaneStyle};
use crate::panel_resize::{self, PanelDrag, PanelResize, PanelSide};
use crate::panes::{GAP, PaneLayout, Side};
use crate::plugin_panel::{self, PanelContent, PanelTab};
use crate::plugins::{Plugin, PluginStates};
use crate::reveal::{Anchor, Inner, reveal};
use crate::session::{
    FISH_INTEGRATION, Session, SessionEvent, SessionId, SessionOptions, TerminalSize,
};
use crate::settings::{Setting, Settings};
use crate::settings_panel::{self, SettingsContent, SettingsTab};
use crate::sidebar::{self, MenuTarget, SidebarContent, SidebarTab, TreeAction};
use crate::store::{Stage, Store, StoreEvent, StoreMessage};
use crate::store_panel::{self, StoreContent};
use crate::tab_bar::{self, BarState, MenuItem, TabLabel, TabSize, TerminalJoin};
use crate::tab_strip::{StripState, TabStrip};
use crate::terminal_view::{
    self, CellMetrics, PowerOptions, SelectionEvent, TerminalView, TrailOptions,
};
use crate::themes::{self, ThemeEntry, ThemeId};
use crate::translucency::Translucency;
use crate::window_frame::{self, FrameAction};
use crate::workspace::{Removed, TabId, Workspace};

const APP_NAME: &str = "Termita";
/// Píxeles que hay que mover una pestaña pulsada para empezar a arrastrarla.
const TAB_DRAG_THRESHOLD: f32 = 5.0;
/// Tope del tiempo entre dos frames al desplazar las pestañas, para no dar un
/// salto si uno tarda.
const MAX_FRAME_TIME: f32 = 0.05;
/// Radio de las esquinas inferiores del terminal cuando la ventana lleva margen.
const TERMINAL_RADIUS: f32 = 10.0;
/// Margen mínimo del texto dentro de la tarjeta de un panel.
const MIN_PANE_PADDING: f32 = 4.0;
/// Al soltar algo fuera de su ventana, lo que se espera a que el puntero entre en
/// otra ventana de Termita antes de abrir una nueva.
const DROP_TIMEOUT: Duration = Duration::from_millis(150);
const DEFAULT_TAB_TITLE: &str = "Terminal";

/// Estado de la aplicación.
pub struct Termita {
    config: Config,
    /// Paleta efectiva: la del tema elegido o, sin él, `config.colors`.
    colors: ColorScheme,
    /// Temas disponibles (incorporados y de la carpeta del usuario).
    themes: Vec<ThemeEntry>,
    /// Tienda de plugins: el asistente es común a todas las ventanas.
    store: Store,
    /// Descarga en marcha de la tienda, para cortarla al cancelar.
    store_download: Option<iced::task::Handle>,
    /// Familias monoespaciadas instaladas (plugin «Fuentes»).
    fonts: Vec<String>,
    /// Estilos de bloques disponibles (incorporados y de la carpeta).
    block_styles: Vec<BlockStyleEntry>,
    /// Estilo efectivo de los bloques: el elegido o, sin él, la barra lateral.
    block_style: BlockStyle,
    /// Enlace bajo el puntero con Ctrl (plugin «Enlaces»), para subrayarlo.
    hovered_link: Option<(SessionId, Link)>,
    /// Teclas modificadoras pulsadas ahora (Ctrl + clic en el árbol).
    modifiers: Modifiers,
    /// Qué plugins están activos (común a todas las ventanas).
    plugins: PluginStates,
    /// Cambios del menú de configuración (encima de `config.toml`).
    settings: Settings,
    /// Atajos efectivos (fábrica ← `config.toml` ← menú).
    keymap: Keymap,
    /// Historial de comandos; `None` con el plugin desactivado.
    history: Option<History>,
    /// Medidas de la celda con la fuente efectiva: la elegida en el plugin
    /// «Fuentes» o, sin ella, la de `config.toml`.
    metrics: CellMetrics,
    /// Todas las sesiones abiertas, sea cual sea su ventana.
    sessions: HashMap<SessionId, Terminal>,
    /// Qué pestañas tiene cada ventana y cuál está activa.
    workspace: Workspace<window::Id, TabId>,
    /// Paneles de cada pestaña.
    layouts: HashMap<TabId, PaneLayout<SessionId>>,
    next_tab: u64,
    /// Sube cada vez que hay que repetir el efecto de los paneles como muestra.
    effect_preview: u64,
    /// Estado de interfaz de cada ventana.
    windows: HashMap<window::Id, WindowState>,
    /// Pestaña o panel que se está arrastrando, si hay alguno.
    drag: Option<Drag>,
    /// Lo que se soltó fuera de su ventana, mientras no se sabe dónde cayó.
    pending_drop: Option<PendingDrop>,
    /// ¿Admiten transparencia las ventanas? (esquinas redondeadas, barra y
    /// paneles translúcidos).
    transparency: bool,
    /// Momento del último mensaje. Las animaciones se dibujan y se dan por
    /// terminadas con este mismo reloj, para no dejar ninguna a medias.
    now: Instant,
}

/// Una sesión y su título.
pub struct Terminal {
    session: Session,
    title: Option<String>,
}

struct WindowState {
    /// Tamaño de la ventana en píxeles lógicos.
    size: Size,
    /// ¿Está maximizada? (cambia el icono del botón y quita los bordes).
    maximized: bool,
    /// ¿Existe ya en el escritorio?
    opened: bool,
    /// Último desenfoque pedido al compositor.
    blur: Option<BlurShape>,
    /// Tamaño en celdas del área del terminal (para crear pestañas nuevas).
    terminal: Option<TerminalSize>,
    /// Última posición conocida del cursor durante un arrastre.
    cursor: Option<Point>,
    cursor_left: bool,
    /// Desplazamiento de las pestañas de la barra.
    tab_scroll: f32,
    /// Pestaña activa, ancho disponible y ancho de la pestaña la última vez que
    /// se colocó la barra: si cambian, se desplaza hasta mostrar la activa.
    tab_shown: Option<(TabId, f32, f32)>,
    /// ¿Está abierto el panel lateral?
    sidebar_open: bool,
    /// Pestaña elegida del panel lateral.
    sidebar_tab: SidebarTab,
    /// Resultado de la última exportación del historial (se muestra en el
    /// panel hasta cambiar de pestaña del panel).
    history_export: Option<Result<PathBuf, String>>,
    /// Desplazamiento vertical de la lista del historial del panel lateral.
    history_scroll: f32,
    /// Árbol de carpetas del panel. Se crea al abrirlo por primera vez.
    tree: Option<FileTree>,
    /// Última posición del puntero sobre el panel lateral.
    sidebar_cursor: Point,
    /// Menú contextual abierto: entrada del árbol y posición en la ventana.
    menu: Option<(MenuTarget, Point)>,
    /// ¿Está desplegado el menú de Termita (flecha de la barra)?
    app_menu: bool,
    /// ¿Está abierto el diálogo «Acerca de Termita»?
    about: bool,
    /// ¿Está abierto el panel derecho de plugins?
    plugin_panel: bool,
    /// Pestaña elegida del panel derecho.
    plugin_panel_tab: PanelTab,
    /// Texto del buscador de temas.
    theme_query: String,
    /// Desplazamiento vertical de la lista del panel derecho de plugins.
    panel_scroll: f32,
    /// ¿Tiene el buscador de temas (o el de la tienda) el foco del teclado? Entonces las teclas
    /// no llegan al terminal.
    theme_search_focused: bool,
    /// ¿Está abierto el panel derecho de configuración?
    settings_panel: bool,
    /// Pestaña elegida del panel de configuración.
    settings_tab: SettingsTab,
    /// Acción cuyo nuevo atajo se espera (la próxima tecla pulsada).
    capturing: Option<Action>,
    /// Pestañas que se despliegan o se pliegan.
    tab_motion: TabMotion<TabId>,
    /// Cuánto asoma el panel lateral. Sigue a `sidebar_open`.
    sidebar_motion: Animation<bool>,
    /// Cuánto asoma el panel derecho. Sigue a `plugin_panel`/`settings_panel`.
    right_motion: Animation<bool>,
    /// Último panel derecho abierto: el que se ve mientras se cierra.
    right_panel: RightPanel,
    /// Borde de un panel que se está arrastrando.
    panel_drag: Option<PanelDrag>,
}

impl WindowState {
    fn new(size: Size, animation: Duration) -> Self {
        Self {
            size,
            maximized: false,
            opened: false,
            blur: None,
            terminal: None,
            cursor: None,
            cursor_left: false,
            tab_scroll: 0.0,
            tab_shown: None,
            sidebar_open: false,
            sidebar_tab: SidebarTab::Folders,
            history_export: None,
            history_scroll: 0.0,
            tree: None,
            sidebar_cursor: Point::ORIGIN,
            menu: None,
            app_menu: false,
            about: false,
            plugin_panel: false,
            plugin_panel_tab: PanelTab::Plugins,
            theme_query: String::new(),
            panel_scroll: 0.0,
            theme_search_focused: false,
            settings_panel: false,
            settings_tab: SettingsTab::Appearance,
            capturing: None,
            tab_motion: TabMotion::default(),
            sidebar_motion: motion::fade(false, animation),
            right_motion: motion::fade(false, animation),
            right_panel: RightPanel::Plugins,
            panel_drag: None,
        }
    }

    /// Panel derecho abierto.
    fn open_panel(&self) -> Option<RightPanel> {
        if self.plugin_panel {
            Some(RightPanel::Plugins)
        } else if self.settings_panel {
            Some(RightPanel::Settings)
        } else {
            None
        }
    }

    /// Pone en marcha los paneles que se han abierto o cerrado y olvida las
    /// animaciones terminadas.
    fn sync_motion(&mut self, now: Instant) {
        if self.sidebar_motion.value() != self.sidebar_open {
            self.sidebar_motion.go_mut(self.sidebar_open, now);
        }
        let open = self.open_panel();
        if let Some(panel) = open {
            self.right_panel = panel;
        }
        if self.right_motion.value() != open.is_some() {
            self.right_motion.go_mut(open.is_some(), now);
        }
        self.tab_motion.prune(now);
    }

    fn is_animating(&self, now: Instant) -> bool {
        !self.tab_motion.is_idle()
            || self.sidebar_motion.is_animating(now)
            || self.right_motion.is_animating(now)
    }

    /// ¿Está el cursor fuera de la ventana?
    fn cursor_outside(&self) -> bool {
        self.cursor_left
            || self.cursor.is_some_and(|p| {
                p.x < 0.0 || p.y < 0.0 || p.x > self.size.width || p.y > self.size.height
            })
    }
}

/// Ejecuta un trabajo de la tienda (red o disco) en su propio hilo. `work`
/// recibe una función para avisar del avance, que devuelve `false` si nadie
/// escucha ya, y termina con el aviso final.
fn store_work(
    window: window::Id,
    run: u64,
    work: impl FnOnce(&dyn Fn(StoreEvent) -> bool) -> anyhow::Result<StoreEvent> + Send + 'static,
) -> Task<Message> {
    let (sender, events) = futures::channel::mpsc::unbounded();
    let failed = sender.clone();
    let thread = std::thread::Builder::new()
        .name("tienda".to_owned())
        .spawn(move || {
            let send = |event| sender.unbounded_send(event).is_ok();
            let last = work(&send).unwrap_or_else(|err| StoreEvent::Failed(format!("{err:#}")));
            send(last);
        });
    if let Err(err) = thread {
        let _ = failed.unbounded_send(StoreEvent::Failed(format!("no se pudo empezar: {err}")));
    }
    Task::run(events, move |event| {
        Message::Store(window, StoreMessage::Event(run, event))
    })
}

/// Paneles del lado derecho de una ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightPanel {
    Plugins,
    Settings,
}

/// Lo que se puede arrastrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragItem {
    Tab(TabId),
    Pane(SessionId),
}

/// Dónde cae lo que se suelta en una ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DropTarget {
    /// Junto a un panel de la pestaña activa.
    Pane(SessionId, Side),
    Bar,
}

#[derive(Debug, Clone, Copy)]
struct PendingDrop {
    from: window::Id,
    item: DragItem,
    deadline: Instant,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    window: window::Id,
    item: DragItem,
    /// Al arrastrar una pestaña sobre el terminal, la que se muestra debajo para
    /// soltarla en ella.
    host: Option<TabId>,
    /// Dónde se pulsó, en la ventana.
    origin: Point,
    /// Punto de la pestaña por el que se ha cogido, desde su borde izquierdo.
    grab: f32,
    /// ¿Se ha movido ya lo suficiente para no ser un simple clic?
    moving: bool,
    /// Último frame del desplazamiento automático en curso.
    last_frame: Option<Instant>,
    /// Otra ventana de Termita en la que ha entrado el puntero. Con el botón
    /// pulsado no puede entrar en ninguna, así que ya se soltó allí: `iced` agrupa
    /// los eventos por ventana y este puede llegar antes que el de soltar.
    landed: Option<(window::Id, Point, Instant)>,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Un frame más de las animaciones en marcha.
    AnimationFrame,
    /// Ya está en pantalla la ventana de una pestaña sacada de otra.
    WindowOpened(window::Id),
    Session(SessionId, SessionEvent),
    KeyPressed {
        window: window::Id,
        key: Key,
        modifiers: Modifiers,
        text: Option<String>,
        /// La tecla como combinación de atajo, si puede serlo.
        combo: Option<KeyCombo>,
        /// ¿La usó ya un widget de la interfaz?
        captured: bool,
    },
    Wheel(window::Id, ScrollDelta),
    /// El área del terminal de una sesión cambió de tamaño.
    Resized(SessionId, Size),
    Paste(SessionId, Option<String>),
    /// Selección de texto con el ratón en una sesión.
    Select(SessionId, SelectionEvent),
    /// Bytes para el PTY de una sesión (reportes de ratón).
    Input(SessionId, Vec<u8>),
    /// Cambió el enlace bajo el puntero con Ctrl pulsado.
    LinkHover(SessionId, Option<Link>),
    /// Ctrl + clic en un enlace: abrirlo con la aplicación del sistema.
    OpenLink(String),
    NewTab(window::Id),
    NewWindow(window::Id),
    /// Cierra una pestaña con todos sus paneles.
    CloseTab(TabId),
    /// Algo que se hizo en los paneles de la pestaña activa.
    Pane(window::Id, PaneAction),
    /// Un frame mientras se espera a saber dónde cayó lo soltado.
    DropFrame(Instant),
    /// Botón izquierdo sobre una pestaña, en un punto de la ventana.
    TabPressed(window::Id, TabId, Point),
    /// Nuevo desplazamiento de las pestañas (rueda o deslizador).
    TabsScrolled(window::Id, f32),
    /// Un frame mientras se arrastra una pestaña en un extremo de la barra.
    TabDragFrame(Instant),
    Detach(TabId),
    CursorMoved(window::Id, Point),
    CursorLeft(window::Id),
    MouseReleased(window::Id),
    WindowResized(window::Id, Size),
    WindowClosed(window::Id),
    /// Se pidió al compositor otro desenfoque para una ventana.
    BlurUpdated,
    /// Botones, arrastre y bordes del marco propio de la ventana.
    Frame(window::Id, FrameAction),
    /// Si la ventana quedó maximizada tras cambiar de tamaño.
    WindowMaximized(window::Id, bool),
    /// Arrastre o doble clic en el borde de un panel lateral.
    PanelResize(window::Id, PanelResize),
    /// Abre o cierra el panel lateral de una ventana.
    ToggleSidebar(window::Id),
    /// Cambia la pestaña del panel lateral (carpetas, historial).
    SidebarTabSelected(window::Id, SidebarTab),
    /// Clic en una entrada del árbol de carpetas (con Ctrl en un archivo,
    /// lo abre con la aplicación del sistema).
    TreeClicked(window::Id, PathBuf),
    /// Doble clic en un archivo del árbol: escribe su ruta en la terminal.
    TreeFileDoubleClicked(window::Id, PathBuf),
    ModifiersChanged(Modifiers),
    /// Volver a leer el árbol de carpetas del disco.
    TreeRefresh(window::Id),
    /// Subir la raíz del árbol a su carpeta superior.
    TreeUp(window::Id),
    /// Clic derecho en una entrada del árbol: abre su menú contextual.
    TreeContextMenu(window::Id, MenuTarget),
    /// Acción elegida en el menú contextual de un archivo o una carpeta.
    TreeMenuAction(window::Id, PathBuf, TreeAction),
    /// El puntero se movió sobre el panel lateral (posición relativa a él).
    SidebarCursor(window::Id, Point),
    CloseMenu(window::Id),
    /// Abre o cierra el menú de Termita de la barra de pestañas.
    ToggleAppMenu(window::Id),
    /// Entrada elegida en el menú de Termita.
    AppMenuSelected(window::Id, MenuItem),
    /// Escribe un comando del historial en la línea de la pestaña activa,
    /// sin ejecutarlo.
    InsertCommand(window::Id, String),
    /// Exporta el historial a un archivo (botón del disquete).
    ExportHistory(window::Id),
    /// Se desplazó la lista del historial (desplazamiento vertical en px).
    HistoryScrolled(window::Id, f32),
    /// Hacer `cd` a una carpeta en la pestaña activa.
    EnterDirectory(window::Id, PathBuf),
    /// Abre o cierra el panel de plugins de una ventana.
    TogglePluginPanel(window::Id),
    /// Activa o desactiva un plugin.
    SetPluginEnabled(Plugin, bool),
    /// Cambia la pestaña del panel derecho (plugins, temas).
    PluginPanelTabSelected(window::Id, PanelTab),
    /// Volver a leer los temas de su carpeta.
    RefreshThemes,
    /// Pestaña «Tienda» del panel derecho.
    Store(window::Id, StoreMessage),
    /// Se desplazó la lista del panel derecho (desplazamiento vertical en px).
    PanelScrolled(window::Id, f32),
    ThemeQueryChanged(window::Id, String),
    /// Clic izquierdo en la ventana: el buscador de temas pudo ganar o perder
    /// el foco.
    MousePressed(window::Id),
    ThemeSearchFocused(window::Id, bool),
    /// Aplica un tema a todas las ventanas.
    ApplyTheme(ThemeId),
    /// Cambia la fuente de todas las ventanas; `None` es la predeterminada.
    ApplyFont(Option<String>),
    /// Volver a leer los estilos de bloques de su carpeta.
    RefreshBlockStyles,
    /// Aplica un estilo de bloques a todas las ventanas.
    ApplyBlockStyle(BlockStyleId),
    /// Abre o cierra el panel de configuración de una ventana.
    ToggleSettingsPanel(window::Id),
    /// Cambia la pestaña del panel de configuración.
    SettingsTabSelected(window::Id, SettingsTab),
    /// Cambia un ajuste sin guardarlo (mientras se arrastra el deslizador).
    ChangeSetting(Setting, f32),
    /// Cambia un ajuste y lo guarda.
    CommitSetting(Setting, f32),
    /// Guarda los ajustes en disco (al soltar el deslizador).
    SaveSettings,
    /// Vuelve un ajuste al valor de `config.toml`.
    ResetSetting(Setting),
    /// Activa o desactiva el desenfoque del fondo.
    SetBlur(bool),
    ResetBlur,
    /// Cambia el efecto de los paneles nuevos; `None`, el de `config.toml`.
    SetPaneEffect(Option<PaneEffect>),
    /// Descarta todos los cambios del menú de configuración.
    ResetAllSettings,
    /// Espera la próxima tecla de esa ventana como atajo de la acción.
    CaptureBinding(window::Id, Action),
    /// Vuelve el atajo de una acción al de `config.toml`.
    ResetBinding(Action),
}

impl Termita {
    /// Crea el estado y abre la primera ventana.
    pub fn boot(config: Config) -> (Self, Task<Message>) {
        let settings = Settings::load();
        let keymap = settings.keymap(&config);
        let metrics = CellMetrics::measure(
            fonts::font_for(config.font.family.as_deref()),
            settings.value(Setting::FontSize, &config),
        );

        let plugins = PluginStates::load();
        let history = plugins.is_enabled(Plugin::History).then(History::load);
        let themes = themes::load_all(&config.colors, themes::themes_dir().as_deref());
        let colors = config.colors.clone();
        let mut app = Self {
            config,
            colors,
            themes,
            store: Store::default(),
            store_download: None,
            fonts: fonts::system_monospace_families(),
            block_styles: block_styles::load_all(block_styles::block_styles_dir().as_deref()),
            block_style: block_styles::default_style(),
            hovered_link: None,
            modifiers: Modifiers::empty(),
            plugins,
            settings,
            keymap,
            history,
            metrics,
            sessions: HashMap::new(),
            workspace: Workspace::default(),
            layouts: HashMap::new(),
            next_tab: 0,
            effect_preview: 0,
            windows: HashMap::new(),
            drag: None,
            pending_drop: None,
            transparency: window_frame::transparency_supported(),
            now: Instant::now(),
        };
        if app.plugins.is_enabled(Plugin::Themes) {
            let saved = app.plugins.theme();
            if !app.apply_saved_theme() {
                tracing::warn!(
                    "el tema guardado «{}» no existe o tiene errores; se usa el predeterminado",
                    saved.key()
                );
            }
        }
        app.apply_font();
        app.apply_block_style();

        let size = app.default_window_size();
        let task = match app.spawn_session(std::env::current_dir().ok(), None, size) {
            Some(session) => {
                let tab = app.add_layout(PaneLayout::new(session));
                app.open_window(tab, size)
            }
            // Sin shell no hay nada que mostrar: el error ya está en el log.
            None => iced::exit(),
        };
        (app, task)
    }

    pub fn title(&self, window: window::Id) -> String {
        let title = self
            .focused(window)
            .and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.title.as_deref())
            .filter(|title| !title.is_empty());
        match title {
            Some(title) => format!("{title} — {APP_NAME}"),
            None => APP_NAME.to_owned(),
        }
    }

    pub fn theme(&self, _window: window::Id) -> Theme {
        Theme::Dark
    }

    /// Donde se admite, la ventana es transparente (fuera de las esquinas
    /// redondeadas y a través de la barra y los paneles translúcidos); el
    /// fondo de la ventana lo pinta `view`.
    pub fn style(&self, theme: &Theme) -> iced::theme::Style {
        let mut style = iced::theme::default(theme);
        if self.transparency {
            style.background_color = iced::Color::TRANSPARENT;
        }
        style
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        let task = self.handle(message);
        for state in self.windows.values_mut() {
            state.sync_motion(self.now);
        }
        self.sync_tab_scroll();
        self.sync_trees();
        let blur = self.sync_blur();
        if blur.units() == 0 {
            return task;
        }
        Task::batch([task, blur])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            // El reloj ya avanzó en `update`. Las pestañas se mueven bajo el
            // puntero, así que la arrastrada puede cambiar de puesto.
            Message::AnimationFrame => self.reorder_dragged(),
            Message::WindowOpened(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.opened = true;
                    state.tab_motion.start(self.now);
                }
            }
            Message::Session(id, event) => {
                let Some(tab) = self.sessions.get_mut(&id) else {
                    return Task::none();
                };
                match event {
                    // El redibujado ocurre automáticamente tras cada mensaje.
                    SessionEvent::Wakeup | SessionEvent::Bell => {}
                    SessionEvent::CommandFinished { command, status } => {
                        if let Some(history) = &mut self.history {
                            history.record(command, status);
                        }
                    }
                    SessionEvent::Title(title) => tab.title = Some(title),
                    SessionEvent::ResetTitle => tab.title = None,
                    SessionEvent::Exited => return self.close_pane(id),
                }
            }
            Message::KeyPressed {
                window,
                key,
                captured: true,
                ..
            } => {
                // La tecla ya la usó un widget (el buscador de temas), que
                // con Escape además suelta el foco.
                if key.as_ref() == Key::Named(Named::Escape)
                    && let Some(state) = self.windows.get_mut(&window)
                {
                    state.theme_search_focused = false;
                }
            }
            Message::KeyPressed {
                window,
                key,
                modifiers,
                text,
                combo,
                captured: false,
            } => return self.handle_key(window, &key, modifiers, text.as_deref(), combo),
            Message::Wheel(window, delta) => {
                if let Some(id) = self.focused(window) {
                    self.scroll_session(id, delta);
                }
            }
            Message::Resized(id, size) => {
                let size = TerminalSize::from_pixels(
                    size.width,
                    size.height,
                    self.metrics.width,
                    self.metrics.height,
                );
                if let Some(tab) = self.sessions.get_mut(&id) {
                    tab.session.resize(size);
                }
                // Con varios paneles no es el tamaño de una pestaña nueva.
                if let Some(state) = self
                    .tab_of(id)
                    .filter(|tab| self.layouts.get(tab).is_some_and(PaneLayout::is_single))
                    .and_then(|tab| self.workspace.window_of(tab))
                    .and_then(|window| self.windows.get_mut(&window))
                {
                    state.terminal = Some(size);
                }
            }
            Message::Paste(id, Some(text)) => {
                if let Some(tab) = self.sessions.get(&id) {
                    let bracketed = tab
                        .session
                        .term()
                        .lock()
                        .mode()
                        .contains(TermMode::BRACKETED_PASTE);
                    tab.session.write(input::paste_bytes(&text, bracketed));
                }
            }
            Message::Paste(_, None) => tracing::debug!("pegar: el portapapeles está vacío"),
            Message::Select(id, event) => {
                let Some(tab) = self.sessions.get(&id) else {
                    return Task::none();
                };
                match event {
                    SelectionEvent::Start(cell, kind) => tab.session.start_selection(cell, kind),
                    SelectionEvent::Update(cell) => tab.session.update_selection(cell),
                    SelectionEvent::Finish { click } => match tab.session.selected_text() {
                        // Convención de Linux: lo seleccionado va también a la
                        // selección primaria (pegar con clic central en otras apps).
                        Some(text) => return iced::clipboard::write_primary(text),
                        None => {
                            tab.session.clear_selection();
                            // Un clic sin arrastrar selecciona el bloque de comandos.
                            if let Some(cell) = click {
                                tab.session.click_block(cell.row);
                            }
                        }
                    },
                }
            }
            Message::Input(id, bytes) => {
                if let Some(tab) = self.sessions.get(&id) {
                    tab.session.write(bytes);
                }
            }
            Message::LinkHover(id, link) => {
                self.hovered_link = link.map(|link| (id, link));
            }
            Message::OpenLink(uri) => {
                if self.plugins.is_enabled(Plugin::Links) {
                    open_link(&uri);
                }
            }
            Message::NewTab(window) => self.new_tab(window),
            Message::NewWindow(from) => {
                let size = self
                    .windows
                    .get(&from)
                    .map_or_else(|| self.default_window_size(), |w| w.size);
                let cwd = self.active_working_directory(from);
                if let Some(session) = self.spawn_session(cwd, None, size) {
                    let tab = self.add_layout(PaneLayout::new(session));
                    return self.open_window(tab, size);
                }
            }
            Message::CloseTab(id) => return self.close_tab(id),
            Message::TabPressed(window, id, position) => {
                let grab = self
                    .tab_slot(window, id)
                    .zip(self.tab_strip(window))
                    .zip(self.windows.get(&window))
                    .map_or(0.0, |((index, strip), state)| {
                        let x = position.x - self.window_margin();
                        strip.to_strip(x, state.tab_scroll) - strip.left(index)
                    });
                let host = self.workspace.companion(id);
                self.workspace.select_tab(id);
                self.start_drag(window, DragItem::Tab(id), host, position, grab);
            }
            Message::TabsScrolled(window, offset) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.tab_scroll = offset;
                }
                // La pestaña arrastrada sigue bajo el puntero.
                self.reorder_dragged();
            }
            Message::TabDragFrame(now) => self.scroll_while_dragging(now),
            Message::Detach(id) => return self.detach(id),
            Message::CursorMoved(window, position) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.cursor = Some(position);
                    state.cursor_left = false;
                }
                if let Some(drag) = &mut self.drag {
                    if drag.window == window {
                        drag.moving |= position.distance(drag.origin) >= TAB_DRAG_THRESHOLD;
                    } else {
                        drag.landed = Some((window, position, self.now));
                    }
                }
                // Con el botón ya suelto, el puntero entra en la ventana que tiene
                // debajo: ahí cayó.
                if let Some(pending) = self.pending_drop.filter(|drop| drop.from != window) {
                    self.pending_drop = None;
                    return self.drop_at(window, position, pending.item);
                }
                self.show_drag_host();
                self.reorder_dragged();
            }
            Message::CursorLeft(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.cursor_left = true;
                }
            }
            Message::MouseReleased(window) => {
                let Some(drag) = self.drag.take() else {
                    return Task::none();
                };
                let Some(state) = self.windows.get(&drag.window) else {
                    return Task::none();
                };
                if drag.window != window || !drag.moving {
                    return Task::none();
                }
                if state.cursor_outside() {
                    if self.windows.len() == 1 {
                        return self.move_to_new_window(drag.item);
                    }
                    if let Some((target, position, at)) = drag.landed
                        && self.now.duration_since(at) < DROP_TIMEOUT
                    {
                        return self.drop_at(target, position, drag.item);
                    }
                    self.pending_drop = Some(PendingDrop {
                        from: window,
                        item: drag.item,
                        deadline: self.now + DROP_TIMEOUT,
                    });
                } else if let Some(cursor) = state.cursor {
                    return self.drop_at(window, cursor, drag.item);
                }
            }
            Message::DropFrame(now) => {
                if let Some(pending) = self.pending_drop
                    && now >= pending.deadline
                {
                    self.pending_drop = None;
                    return self.move_to_new_window(pending.item);
                }
            }
            Message::Pane(window, action) => return self.pane_action(window, action),
            Message::WindowResized(window, size) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.size = size;
                }
                // También se maximiza desde el escritorio (atajos, bordes).
                return window::is_maximized(window)
                    .map(move |maximized| Message::WindowMaximized(window, maximized));
            }
            Message::PanelResize(window, resize) => self.resize_panel(window, resize),
            Message::WindowMaximized(window, maximized) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.maximized = maximized;
                }
            }
            Message::Frame(window, action) => {
                return match action {
                    FrameAction::Minimize => window::minimize(window, true),
                    FrameAction::ToggleMaximize => window::toggle_maximize(window),
                    // Sigue en `WindowClosed`, como al cerrarla desde el escritorio.
                    FrameAction::Close => window::close(window),
                    FrameAction::Move => window::drag(window),
                    FrameAction::Resize(direction) => window::drag_resize(window, direction),
                };
            }
            // El redibujado que sigue a todo mensaje confirma el cambio.
            Message::BlurUpdated => {}
            Message::WindowClosed(window) => {
                background_blur::forget(window);
                for tab in self.workspace.remove_window(window) {
                    for id in self.remove_layout(tab) {
                        self.sessions.remove(&id);
                    }
                }
                self.windows.remove(&window);
                if self.workspace.is_empty() {
                    return iced::exit();
                }
            }
            Message::ToggleSidebar(window) => self.toggle_sidebar(window),
            Message::SidebarTabSelected(window, tab) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.sidebar_tab = tab;
                    state.menu = None;
                    state.history_export = None;
                    // La lista se crea de nuevo, arriba del todo.
                    state.history_scroll = 0.0;
                }
            }
            Message::HistoryScrolled(window, offset) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.history_scroll = offset;
                }
            }
            Message::ModifiersChanged(modifiers) => self.modifiers = modifiers,
            Message::TreeClicked(_, path) if self.modifiers.control() && !path.is_dir() => {
                open_link(&path.to_string_lossy());
            }
            Message::TreeFileDoubleClicked(window, path) => self.insert_tree_path(window, &path),
            Message::TreeMenuAction(window, path, action) => {
                return self.run_tree_action(window, &path, action);
            }
            Message::TreeClicked(window, path) => {
                if let Some(tree) = self.windows.get_mut(&window).and_then(|w| w.tree.as_mut()) {
                    tree.activate(&path);
                }
            }
            Message::TreeRefresh(window) => {
                if let Some(tree) = self.windows.get_mut(&window).and_then(|w| w.tree.as_mut()) {
                    tree.refresh();
                }
            }
            Message::TreeUp(window) => {
                if let Some(tree) = self.windows.get_mut(&window).and_then(|w| w.tree.as_mut()) {
                    tree.go_up();
                }
            }
            Message::SidebarCursor(window, position) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.sidebar_cursor = position;
                }
            }
            Message::TreeContextMenu(window, target) => {
                let margin = self.window_margin();
                let bar_height = self.tab_size().height;
                let menu_scale = self.ui_text_size() / sidebar::BASE_TEXT_SIZE;
                if let Some(state) = self.windows.get_mut(&window) {
                    if let Some(tree) = state.tree.as_mut() {
                        tree.select(target.path());
                    }
                    // El panel empieza bajo la barra de pestañas. El menú se
                    // desplaza si no cabe en la ventana.
                    let cursor = state.sidebar_cursor;
                    let x = (cursor.x + margin)
                        .min(state.size.width - sidebar::MENU_WIDTH * menu_scale)
                        .max(0.0);
                    let y = (cursor.y + margin + bar_height)
                        .min(state.size.height - target.menu_height() * menu_scale)
                        .max(0.0);
                    state.menu = Some((target, Point::new(x, y)));
                }
            }
            Message::CloseMenu(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.menu = None;
                    state.app_menu = false;
                    state.about = false;
                }
            }
            Message::ToggleAppMenu(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.app_menu = !state.app_menu;
                    state.menu = None;
                }
            }
            Message::AppMenuSelected(window, item) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.app_menu = false;
                    state.about = item == MenuItem::About;
                }
                match item {
                    MenuItem::Plugins => self.open_right_panel(window, RightPanel::Plugins),
                    MenuItem::Settings => self.open_right_panel(window, RightPanel::Settings),
                    MenuItem::About => {}
                }
            }
            Message::TogglePluginPanel(window) => {
                if self
                    .windows
                    .get(&window)
                    .is_some_and(|state| state.plugin_panel)
                {
                    self.close_right_panel(window);
                } else {
                    self.open_right_panel(window, RightPanel::Plugins);
                }
            }
            Message::ToggleSettingsPanel(window) => self.toggle_settings_panel(window),
            Message::SettingsTabSelected(window, tab) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.settings_tab = tab;
                    state.capturing = None;
                }
            }
            Message::ChangeSetting(setting, value) => {
                self.settings.set(setting, value, &self.config);
                self.apply_settings();
            }
            Message::CommitSetting(setting, value) => {
                self.settings.set(setting, value, &self.config);
                self.apply_settings();
                self.save_settings();
            }
            Message::SaveSettings => self.save_settings(),
            Message::ResetSetting(setting) => {
                self.settings.reset(setting);
                self.apply_settings();
                self.save_settings();
            }
            Message::SetBlur(on) => {
                self.settings.set_blur(on, &self.config);
                self.save_settings();
            }
            Message::ResetBlur => {
                self.settings.reset_blur();
                self.save_settings();
            }
            Message::SetPaneEffect(effect) => {
                self.settings.set_pane_effect(effect, &self.config);
                self.save_settings();
                self.effect_preview += 1;
            }
            Message::ResetAllSettings => {
                self.settings.reset_all();
                for state in self.windows.values_mut() {
                    state.capturing = None;
                }
                self.apply_settings();
                self.save_settings();
            }
            Message::CaptureBinding(window, action) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    // Un segundo clic en la misma acción cancela la espera.
                    state.capturing = (state.capturing != Some(action)).then_some(action);
                }
            }
            Message::ResetBinding(action) => {
                self.settings.reset_binding(action, &self.config);
                self.apply_settings();
                self.save_settings();
            }
            Message::SetPluginEnabled(plugin, enabled) => self.set_plugin_enabled(plugin, enabled),
            Message::PluginPanelTabSelected(window, tab) => {
                match tab {
                    PanelTab::Themes => self.refresh_themes(),
                    PanelTab::BlockStyles => self.refresh_block_styles(),
                    PanelTab::Plugins | PanelTab::Fonts | PanelTab::Store => {}
                }
                if let Some(state) = self.windows.get_mut(&window) {
                    state.plugin_panel_tab = tab;
                }
                return self.panel_to_top(window);
            }
            Message::RefreshThemes => self.refresh_themes(),
            Message::Store(window, message) => return self.update_store(window, message),
            Message::PanelScrolled(window, offset) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.panel_scroll = offset;
                }
            }
            Message::ThemeQueryChanged(window, query) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.theme_query = query;
                }
            }
            Message::MousePressed(window) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    // Si el buscador no está en pantalla, no hay respuesta.
                    state.theme_search_focused = false;
                    if state.plugin_panel {
                        let search = match state.plugin_panel_tab {
                            PanelTab::Store => store_panel::search_id(window),
                            _ => plugin_panel::theme_search_id(window),
                        };
                        return iced::widget::operation::is_focused(search)
                            .map(move |focused| Message::ThemeSearchFocused(window, focused));
                    }
                }
            }
            Message::ThemeSearchFocused(window, focused) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.theme_search_focused = focused;
                }
            }
            Message::ApplyTheme(id) => {
                if let Some(theme) = themes::find(&self.themes, &id) {
                    self.colors = theme.colors.clone();
                    self.plugins.set_theme(&id);
                    if let Err(err) = self.plugins.save() {
                        tracing::warn!("no se pudo guardar el tema elegido: {err:#}");
                    }
                }
            }
            Message::RefreshBlockStyles => self.refresh_block_styles(),
            Message::ApplyBlockStyle(id) => {
                if block_styles::find(&self.block_styles, &id).is_some() {
                    self.plugins.set_block_style(&id);
                    self.apply_block_style();
                    if let Err(err) = self.plugins.save() {
                        tracing::warn!("no se pudo guardar el estilo de bloques: {err:#}");
                    }
                }
            }
            Message::ApplyFont(family) => {
                self.plugins.set_font(family.as_deref());
                self.apply_font();
                if let Err(err) = self.plugins.save() {
                    tracing::warn!("no se pudo guardar la fuente elegida: {err:#}");
                }
            }
            Message::InsertCommand(window, command) => {
                if let Some(tab) = self.focused_terminal(window)
                    && !tab.session.insert_command(&command)
                {
                    tracing::info!(
                        "historial: hay otro programa en primer plano; no se escribe nada"
                    );
                }
            }
            Message::ExportHistory(window) => {
                let result = match (&self.history, History::export_dir()) {
                    (Some(history), Some(dir)) => {
                        history.export_to(&dir).map_err(|err| format!("{err:#}"))
                    }
                    (None, _) => return Task::none(),
                    (_, None) => Err("no se encontró la carpeta personal".to_owned()),
                };
                if let Err(err) = &result {
                    tracing::warn!("no se pudo exportar el historial: {err}");
                }
                if let Some(state) = self.windows.get_mut(&window) {
                    state.history_export = Some(result);
                }
            }
            Message::EnterDirectory(window, path) => {
                if let Some(state) = self.windows.get_mut(&window) {
                    state.menu = None;
                }
                if let Some(tab) = self.focused_terminal(window)
                    && !tab.session.change_directory(&path)
                {
                    tracing::info!("cd: hay otro programa en primer plano; no se escribe nada");
                }
            }
        }
        Task::none()
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        let background = terminal_view::color(self.colors.background);

        let Some(tabs) = self.workspace.window(window) else {
            return container(column![]).into();
        };

        let state = self.windows.get(&window);
        let now = self.now;
        let labels: Vec<TabLabel> = state
            .map(|state| state.tab_motion.arrange(tabs.tabs(), now))
            .unwrap_or_default()
            .into_iter()
            .map(|(slot, progress)| match slot {
                Slot::Tab(id) => TabLabel {
                    id: Some(id),
                    title: self.tab_title(id),
                    progress,
                },
                Slot::Ghost(title) => TabLabel {
                    id: None,
                    title: title.to_owned(),
                    progress,
                },
            })
            .collect();
        let sidebar_tabs = self.sidebar_tabs();
        let has_sidebar = !sidebar_tabs.is_empty();
        let sidebar_open = has_sidebar && state.is_some_and(|state| state.sidebar_open);
        let tab_size = self.tab_size();
        let ui_text = self.ui_text_size();
        let app_menu_open = state.is_some_and(|state| state.app_menu);
        let maximized = state.is_some_and(|state| state.maximized);
        let corner_radius = self.window_radius(maximized);
        let margin = self.window_margin();
        let translucency = self.translucency();
        // Con margen, el contenido ya no toca las esquinas de la ventana.
        let inner_radius = if margin > 0.0 { 0.0 } else { corner_radius };
        // Bordes del terminal entre los paneles abiertos.
        let width = state.map_or(0.0, |state| state.size.width) - margin * 2.0;
        // Lo que asoma cada panel: todo, nada o una parte mientras se desliza.
        let sidebar_width = state.map_or(0.0, |state| self.panel_width(state, PanelSide::Left));
        let sidebar_visible = state.filter(|_| has_sidebar).map_or(0.0, |state| {
            motion::visible(sidebar_width, motion::progress(&state.sidebar_motion, now))
        });
        let right_open = state.is_some_and(|state| state.open_panel().is_some());
        let right_width = state.map_or(0.0, |state| self.panel_width(state, PanelSide::Right));
        let right_visible = state.map_or(0.0, |state| {
            motion::visible(right_width, motion::progress(&state.right_motion, now))
        });
        let edges = (sidebar_visible, width - right_visible);
        // El terminal toma desde el principio el tamaño que tendrá al final:
        // la shell recibe un solo cambio de tamaño, no uno por frame. Al
        // arrastrar el borde de un panel, conserva el suyo hasta soltarlo.
        let panel_drag = state.and_then(|state| state.panel_drag);
        let settled = |side: PanelSide, open: bool, width: f32| match panel_drag {
            _ if !open => 0.0,
            Some(drag) if drag.side == side => drag.start,
            _ => width,
        };
        let pending = (sidebar_visible - settled(PanelSide::Left, sidebar_open, sidebar_width))
            + (right_visible - settled(PanelSide::Right, right_open, right_width));
        let strip = tab_bar::tab_strip(
            labels.iter().map(|tab| tab.width(tab_size)).collect(),
            has_sidebar,
            tab_size,
            width,
        );
        let scroll = strip.clamp(state.map_or(0.0, |state| state.tab_scroll));
        let dragged = self
            .drag
            .filter(|drag| drag.window == window)
            .and_then(|drag| {
                let index = labels
                    .iter()
                    .position(|tab| tab.id.map(DragItem::Tab) == Some(drag.item))?;
                Some((index, self.dragged_left(&drag)?))
            });
        let active_tab = tabs.active();
        let active = labels
            .iter()
            .position(|tab| tab.id.is_some() && tab.id == active_tab);
        let shown = active.and_then(|active| {
            let left = match dragged {
                Some((index, left)) if index == active => left,
                _ => strip.left(active),
            };
            strip.visible(left, strip.width(active), scroll)
        });
        let active_layout = active_tab.and_then(|tab| self.layouts.get(&tab));
        // Con varios paneles, cada uno es una isla sobre el fondo de la ventana y
        // la pestaña tampoco se une a ellos.
        let islands = active_layout.is_some_and(|layout| !layout.is_single());
        let join = TerminalJoin::new(shown.filter(|_| !islands), edges);
        let bar = tab_bar::view(
            window,
            labels,
            active,
            BarState {
                sidebar_open: has_sidebar.then_some(sidebar_open),
                menu_open: app_menu_open,
                maximized,
                corner_radius: inner_radius,
                translucency,
                join,
                strip: StripState {
                    geometry: strip,
                    offset: scroll,
                    dragged,
                },
            },
            tab_size,
            &self.colors,
        );

        let terminal: Element<'_, Message> = match active_layout {
            Some(layout) => {
                let panes = layout
                    // Solo importa qué paneles están a la vista.
                    .rects(Size::ZERO)
                    .into_iter()
                    .filter_map(|(id, _)| self.pane(layout, id))
                    .collect();
                let drop = self
                    .drag
                    .filter(|drag| drag.window == window && drag.moving)
                    .and_then(|drag| self.drop_target(window, state?.cursor?, drag.item));
                let drop = match drop {
                    Some(DropTarget::Pane(id, side)) => Some((id, side)),
                    _ => None,
                };
                let style = PaneStyle {
                    scheme: &self.colors,
                    text_size: ui_text,
                    inset: self.pane_inset(layout.is_single()),
                    effect: self.settings.pane_effect(&self.config),
                    duration: Duration::from_millis(
                        self.settings.value(Setting::PaneDuration, &self.config) as u64,
                    ),
                    strength: self.settings.value(Setting::PaneStrength, &self.config) / 100.0,
                    preview: self.effect_preview,
                };
                pane_view::view(window, active_tab, layout, panes, drop, style)
            }
            None => column![].into(),
        };

        // El contenido de una pestaña nueva aparece desde el color de fondo.
        let progress = state
            .zip(active_tab)
            .map_or(1.0, |(state, id)| state.tab_motion.progress(id, now));
        let mut terminal = stack![terminal];
        if progress < 1.0 && !islands {
            let veil = background.scale_alpha(1.0 - progress);
            terminal = terminal.push(
                container(column![])
                    .width(Fill)
                    .height(Fill)
                    .style(move |_theme| container::background(veil)),
            );
        }
        let terminal = container(reveal(terminal, Fill, Inner::Offset(pending), Anchor::Left))
            .width(Fill)
            .height(Fill)
            .style(move |_theme| container::Style {
                background: (!islands).then_some(background.into()),
                border: Border {
                    radius: iced::border::bottom(if margin > 0.0 {
                        TERMINAL_RADIUS
                    } else {
                        inner_radius
                    })
                    .top_left(join.corners.0)
                    .top_right(join.corners.1),
                    ..Border::default()
                },
                ..container::Style::default()
            });

        let mut body = row![];
        if sidebar_visible > 0.0
            && let Some(state) = state
        {
            let active = self.sidebar_tab(state, &sidebar_tabs);
            let content = SidebarContent {
                tabs: sidebar_tabs,
                active,
                tree: state.tree.as_ref(),
                history: self.history.as_ref(),
                history_export: state.history_export.as_ref(),
                history_scroll: state.history_scroll,
                // Cota superior del alto de la lista: el de la ventana.
                history_height: state.size.height,
            };
            let panel = sidebar::view(
                window,
                content,
                sidebar_width,
                &self.colors,
                ui_text,
                inner_radius,
                translucency,
            );
            body = body.push(
                reveal(
                    panel,
                    sidebar_visible,
                    Inner::Fixed(sidebar_width),
                    Anchor::Right,
                )
                .interactive(sidebar_open),
            );
        }
        body = body.push(terminal);
        let right_panel = state
            .filter(|_| right_visible > 0.0)
            .map(|state| (state, state.right_panel));
        let slide = |panel| {
            reveal(
                panel,
                right_visible,
                Inner::Fixed(right_width),
                Anchor::Left,
            )
            .interactive(right_open)
        };
        if let Some((state, RightPanel::Plugins)) = right_panel {
            let themes_enabled = self.plugins.is_enabled(Plugin::Themes);
            let fonts_enabled = self.plugins.is_enabled(Plugin::Fonts);
            let block_styles_enabled = self.plugins.is_enabled(Plugin::BlockStyles);
            let tab = match state.plugin_panel_tab {
                PanelTab::Themes if !themes_enabled => PanelTab::Plugins,
                PanelTab::Fonts if !fonts_enabled => PanelTab::Plugins,
                PanelTab::BlockStyles if !block_styles_enabled => PanelTab::Plugins,
                tab => tab,
            };
            let active_theme = self.plugins.theme();
            body = body.push(slide(plugin_panel::view(
                window,
                PanelContent {
                    tab,
                    themes_enabled,
                    states: &self.plugins,
                    themes: &self.themes,
                    theme_query: &state.theme_query,
                    active_theme,
                    fonts_enabled,
                    fonts: &self.fonts,
                    active_font: self.chosen_font(),
                    default_font: self.config.font.family.as_deref(),
                    block_styles_enabled,
                    block_styles: &self.block_styles,
                    active_block_style: self.block_style.id.clone(),
                    store: StoreContent {
                        store: &self.store,
                        installed: self.installed_gogh().count(),
                        scroll: state.panel_scroll,
                        height: state.size.height,
                    },
                },
                &self.colors,
                ui_text,
                inner_radius,
                translucency,
            )));
        }
        if let Some((state, RightPanel::Settings)) = right_panel {
            body = body.push(slide(settings_panel::view(
                window,
                SettingsContent {
                    tab: state.settings_tab,
                    settings: &self.settings,
                    config: &self.config,
                    keymap: &self.keymap,
                    capturing: state.capturing,
                    trail: self.plugins.is_enabled(Plugin::CursorTrail),
                    power: self.plugins.is_enabled(Plugin::PowerType),
                    transparency: self.transparency,
                },
                &self.colors,
                ui_text,
                inner_radius,
                translucency,
            )));
        }

        // Los bordes se pueden arrastrar con el panel abierto y quieto.
        let handle = |open: bool, visible: f32, width: f32| {
            (open && visible > 0.0 && visible == width).then_some(width)
        };
        let handles = panel_resize::handles(
            window,
            handle(sidebar_open, sidebar_visible, sidebar_width),
            handle(right_open, right_visible, right_width),
        );
        let body = stack![body, tab_bar::panel_fillets(join, &self.colors), handles]
            .width(Fill)
            .height(Fill);

        // Un fondo bajo toda la ventana: pinta el margen y evita que, con escalas
        // fraccionarias, se vea el escritorio por las juntas de las partes.
        let frame = translucency.frame(tab_bar::frame_color(&self.colors));
        // El margen de arriba también mueve la ventana, como la barra.
        let top = container(window_frame::drag_area(window, Fill)).height(margin);
        let content = container(column![top, bar, body])
            .width(Fill)
            .height(Fill)
            .padding(Padding::new(margin).top(0))
            .style(move |_theme| container::Style {
                background: Some(frame.into()),
                border: iced::border::rounded(corner_radius),
                ..container::Style::default()
            });
        let menu: Option<(Element<'_, Message>, Point)> = match state {
            Some(state) if state.app_menu => {
                let x = tab_bar::menu_x(state.size.width - margin, ui_text);
                Some((
                    tab_bar::app_menu(window, &self.colors, ui_text),
                    Point::new(x, margin + tab_size.height),
                ))
            }
            Some(state) => state.menu.as_ref().map(|(target, position)| {
                (
                    sidebar::context_menu(window, target, &self.colors, ui_text),
                    *position,
                )
            }),
            None => None,
        };
        let overlay: Option<Element<'_, Message>> = match menu {
            Some((menu, position)) => {
                Some(pin(menu).position(position).width(Fill).height(Fill).into())
            }
            None => state
                .filter(|state| state.about)
                .map(|_| about::view(window, &self.colors, ui_text)),
        };
        let content: Element<'_, Message> = match overlay {
            Some(overlay) => {
                // Una capa que cubre la ventana: un clic fuera del menú o del
                // diálogo lo cierra.
                let layer = mouse_area(overlay)
                    .on_press(Message::CloseMenu(window))
                    .on_right_press(Message::CloseMenu(window))
                    .on_middle_press(Message::CloseMenu(window));
                stack![content, layer].into()
            }
            None => content.into(),
        };
        // Encima de todo, para poder redimensionar también con un menú abierto.
        stack![content, window_frame::resize_edges(window, !maximized)].into()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let input = iced::event::listen_with(|event, status, window| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                text,
                ..
            }) => Some(Message::KeyPressed {
                window,
                combo: KeyCombo::from_key(&key, physical_key, modifiers),
                key,
                modifiers,
                text: text.map(|t| t.to_string()),
                captured: status == iced::event::Status::Captured,
            }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                Some(Message::MousePressed(window))
            }
            // Si otro widget (la lista del panel lateral) ya usó la rueda, el
            // terminal no se desplaza.
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if status == iced::event::Status::Ignored =>
            {
                Some(Message::Wheel(window, delta))
            }
            Event::Window(window::Event::Resized(size)) => {
                Some(Message::WindowResized(window, size))
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                Some(Message::ModifiersChanged(modifiers))
            }
            _ => None,
        });

        // El seguimiento del ratón solo hace falta mientras se arrastra una
        // pestaña; así no se procesa un mensaje por cada movimiento.
        let drag = if self.drag.is_some() || self.pending_drop.is_some() {
            iced::event::listen_with(|event, _status, window| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Message::CursorMoved(window, position))
                }
                Event::Mouse(mouse::Event::CursorLeft) => Some(Message::CursorLeft(window)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Message::MouseReleased(window))
                }
                _ => None,
            })
        } else {
            Subscription::none()
        };

        // Solo se piden frames mientras algo se mueve.
        let animating = self
            .windows
            .values()
            .any(|state| state.is_animating(self.now));
        let frames = if animating {
            window::frames().map(|_| Message::AnimationFrame)
        } else {
            Subscription::none()
        };

        // Solo mientras una pestaña arrastrada empuja un extremo de la barra.
        let drag_frames = if self.drag_scroll_speed() != 0.0 {
            window::frames().map(Message::TabDragFrame)
        } else {
            Subscription::none()
        };

        let drop_frames = if self.pending_drop.is_some() {
            window::frames().map(Message::DropFrame)
        } else {
            Subscription::none()
        };

        let sessions = self.sessions.values().map(|tab| {
            Subscription::run_with(
                SessionEvents {
                    id: tab.session.id(),
                    receiver: tab.session.events_handle(),
                },
                session_stream,
            )
        });

        Subscription::batch(
            [
                input,
                drag,
                frames,
                drag_frames,
                drop_frames,
                window::close_events().map(Message::WindowClosed),
            ]
            .into_iter()
            .chain(sessions),
        )
    }

    // --- Acciones -----------------------------------------------------------

    /// Atajos de Termita; el resto de teclas va a la pestaña activa.
    fn handle_key(
        &mut self,
        window: window::Id,
        key: &Key,
        modifiers: Modifiers,
        text: Option<&str>,
        combo: Option<KeyCombo>,
    ) -> Task<Message> {
        if let Some(state) = self.windows.get_mut(&window) {
            // Con un menú o el diálogo «Acerca de» abierto, Escape lo cierra.
            if (state.menu.is_some() || state.app_menu || state.about)
                && key.as_ref() == Key::Named(Named::Escape)
            {
                state.menu = None;
                state.app_menu = false;
                state.about = false;
                return Task::none();
            }
            // Escape cancela el arrastre de una pestaña o un panel.
            if self.drag.is_some_and(|drag| drag.moving)
                && key.as_ref() == Key::Named(Named::Escape)
            {
                if let Some(Drag {
                    item: DragItem::Tab(tab),
                    ..
                }) = self.drag.take()
                {
                    self.workspace.select_tab(tab);
                }
                return Task::none();
            }
            // El panel de configuración espera un atajo nuevo: la tecla no
            // llega al terminal.
            if let Some(action) = state.capturing {
                return self.capture_binding(window, action, key, modifiers, combo);
            }
        }

        if let Some(action) = combo
            .as_ref()
            .and_then(|combo| self.keymap.action_for(combo))
        {
            let release = self.release_theme_search();
            return Task::batch([release, self.run_action(window, action)]);
        }

        // Atajos fijos (no reasignables).
        match key.as_ref() {
            Key::Named(Named::PageDown) if modifiers.control() => {
                self.workspace.cycle(window, 1);
                return Task::none();
            }
            Key::Named(Named::PageUp) if modifiers.control() => {
                self.workspace.cycle(window, -1);
                return Task::none();
            }
            Key::Character(c) if modifiers.alt() && !modifiers.control() => {
                if let Ok(digit @ 1..=9) = c.parse::<usize>() {
                    self.workspace.select(window, digit - 1);
                    return Task::none();
                }
            }
            _ => {}
        }

        // Enter, Tab o Ctrl+D no los usa el buscador, pero tampoco son para la
        // shell mientras se escribe en él.
        if self
            .windows
            .get(&window)
            .is_some_and(|state| state.theme_search_focused)
        {
            return Task::none();
        }

        let Some(tab) = self.focused_terminal(window) else {
            return Task::none();
        };
        let app_cursor = tab
            .session
            .term()
            .lock()
            .mode()
            .contains(TermMode::APP_CURSOR);
        if let Some(bytes) = input::key_to_bytes(key, modifiers, text, app_cursor) {
            // Escribir descarta la selección, como en la mayoría de terminales.
            tab.session.clear_selection();
            tab.session.note_keystroke();
            tab.session.write(bytes);
        }
        Task::none()
    }

    /// Devuelve el teclado al terminal si lo tenía un buscador de temas.
    fn release_theme_search(&mut self) -> Task<Message> {
        let mut focused = false;
        for state in self.windows.values_mut() {
            focused |= std::mem::take(&mut state.theme_search_focused);
        }
        if focused {
            // Enfocar un identificador que no existe quita el foco a todos.
            iced::widget::operation::focus(iced::widget::Id::unique())
        } else {
            Task::none()
        }
    }

    /// Ejecuta la acción de un atajo en una ventana.
    fn run_action(&mut self, window: window::Id, action: Action) -> Task<Message> {
        let active = self.focused(window);
        match action {
            Action::NewTab => self.new_tab(window),
            Action::CloseTab => return active.map_or_else(Task::none, |id| self.close_pane(id)),
            Action::NewWindow => return self.handle(Message::NewWindow(window)),
            Action::DetachTab => {
                let tab = self.workspace.active_tab(window);
                return tab.map_or_else(Task::none, |tab| self.detach(tab));
            }
            Action::SplitRight | Action::SplitDown => {
                let side = if action == Action::SplitRight {
                    Side::Right
                } else {
                    Side::Down
                };
                if let Some(pane) = active {
                    self.split_pane(window, pane, side);
                }
            }
            Action::FocusLeft => self.focus_toward(window, Side::Left),
            Action::FocusRight => self.focus_toward(window, Side::Right),
            Action::FocusUp => self.focus_toward(window, Side::Up),
            Action::FocusDown => self.focus_toward(window, Side::Down),
            Action::ZoomPane => {
                if let Some(layout) = self.active_layout(window) {
                    layout.toggle_zoom();
                }
            }
            Action::NextTab => self.workspace.cycle(window, 1),
            Action::PreviousTab => self.workspace.cycle(window, -1),
            Action::Copy => return self.copy_selection(active),
            Action::PreviousBlock | Action::NextBlock => {
                if let Some(tab) = self.focused_terminal(window) {
                    tab.session.jump_to_block(action == Action::NextBlock);
                }
            }
            Action::CopyBlockOutput => {
                return self
                    .focused_terminal(window)
                    .and_then(|tab| tab.session.block_output())
                    .map_or_else(Task::none, iced::clipboard::write);
            }
            Action::Paste => {
                return active.map_or_else(Task::none, |id| {
                    iced::clipboard::read().map(move |text| Message::Paste(id, text))
                });
            }
            Action::ToggleSidebar => self.toggle_sidebar(window),
            Action::OpenSettings => self.toggle_settings_panel(window),
            Action::ScrollPageUp | Action::ScrollPageDown => {
                if let Some(tab) = self.focused_terminal(window) {
                    let page = tab.session.size().lines as i32;
                    let lines = if action == Action::ScrollPageUp {
                        page
                    } else {
                        -page
                    };
                    tab.session.scroll(lines);
                }
            }
        }
        Task::none()
    }

    /// Tecla pulsada mientras el panel de configuración espera un atajo:
    /// Escape cancela, Retroceso deja la acción sin atajo y cualquier otra
    /// combinación se asigna (los modificadores sueltos se ignoran).
    fn capture_binding(
        &mut self,
        window: window::Id,
        action: Action,
        key: &Key,
        modifiers: Modifiers,
        combo: Option<KeyCombo>,
    ) -> Task<Message> {
        let plain = modifiers.is_empty();
        let done = match key.as_ref() {
            Key::Named(Named::Escape) if plain => true,
            Key::Named(Named::Backspace) if plain => {
                self.settings.unbind(action);
                true
            }
            _ => match combo {
                Some(combo) => {
                    self.settings.bind(action, &combo, &self.config);
                    true
                }
                None => false,
            },
        };
        if done {
            if let Some(state) = self.windows.get_mut(&window) {
                state.capturing = None;
            }
            self.apply_settings();
            self.save_settings();
        }
        Task::none()
    }

    /// Pestañas del panel lateral según los plugins activos.
    fn sidebar_tabs(&self) -> Vec<SidebarTab> {
        SidebarTab::ALL
            .into_iter()
            .filter(|tab| self.plugins.is_enabled(tab.plugin()))
            .collect()
    }

    /// Pestaña que muestra el panel de una ventana: la elegida, o la primera
    /// disponible si su plugin se desactivó.
    fn sidebar_tab(&self, state: &WindowState, tabs: &[SidebarTab]) -> SidebarTab {
        if tabs.contains(&state.sidebar_tab) {
            state.sidebar_tab
        } else {
            tabs.first().copied().unwrap_or(state.sidebar_tab)
        }
    }

    /// Ancho de un panel lateral en una ventana: el del arrastre en curso, el
    /// guardado o el de fábrica, sin dejar al terminal sin sitio.
    fn panel_width(&self, state: &WindowState, side: PanelSide) -> f32 {
        if let Some(drag) = state.panel_drag.filter(|drag| drag.side == side) {
            return drag.width;
        }
        let width =
            self.settings
                .panel_width(side)
                .unwrap_or_else(|| match (side, state.right_panel) {
                    (PanelSide::Left, _) => self.config.sidebar.width,
                    (_, RightPanel::Plugins) => plugin_panel::width(self.ui_text_size()),
                    (_, RightPanel::Settings) => settings_panel::width(self.ui_text_size()),
                });
        let available = state.size.width - self.window_margin() * 2.0;
        panel_resize::fit(width, available, side.min_width())
    }

    /// Atiende al borde de un panel. El ancho se aplica a las demás ventanas y
    /// se guarda al soltar.
    fn resize_panel(&mut self, window: window::Id, resize: PanelResize) {
        let has_sidebar = !self.sidebar_tabs().is_empty();
        let Some(state) = self.windows.get(&window) else {
            return;
        };
        let (drag, saved) = match resize {
            PanelResize::Start(side) => {
                let width = self.panel_width(state, side);
                let drag = PanelDrag {
                    side,
                    start: width,
                    width,
                };
                (Some(drag), None)
            }
            PanelResize::To(side, width) => {
                let Some(drag) = state.panel_drag.filter(|drag| drag.side == side) else {
                    return;
                };
                let other = match side {
                    PanelSide::Left if state.open_panel().is_some() => {
                        self.panel_width(state, PanelSide::Right)
                    }
                    PanelSide::Right if has_sidebar && state.sidebar_open => {
                        self.panel_width(state, PanelSide::Left)
                    }
                    _ => 0.0,
                };
                let available = state.size.width - self.window_margin() * 2.0 - other;
                let width = panel_resize::drag_width(side, width, available);
                (Some(PanelDrag { width, ..drag }), None)
            }
            PanelResize::End => {
                let changed = state.panel_drag.filter(|drag| drag.width != drag.start);
                (None, changed.map(|drag| (drag.side, Some(drag.width))))
            }
            PanelResize::Reset(side) => (None, Some((side, None))),
        };
        if let Some(state) = self.windows.get_mut(&window) {
            state.panel_drag = drag;
        }
        if let Some((side, width)) = saved {
            self.settings.set_panel_width(side, width);
            self.save_settings();
        }
    }

    fn toggle_sidebar(&mut self, window: window::Id) {
        // Sin plugins de panel no hay panel lateral que abrir.
        if self.sidebar_tabs().is_empty() {
            return;
        }
        let Some(state) = self.windows.get_mut(&window) else {
            return;
        };
        state.sidebar_open = !state.sidebar_open;
        state.menu = None;
        state.app_menu = false;
        state.history_scroll = 0.0;
        // El árbol, si hace falta, lo crea `sync_trees` tras este mensaje.
    }

    /// Abre un panel derecho; solo hay uno abierto a la vez.
    fn open_right_panel(&mut self, window: window::Id, panel: RightPanel) {
        if let Some(state) = self.windows.get_mut(&window) {
            state.plugin_panel = panel == RightPanel::Plugins;
            state.panel_scroll = 0.0;
            state.settings_panel = panel == RightPanel::Settings;
            state.capturing = None;
        }
    }

    fn close_right_panel(&mut self, window: window::Id) {
        if let Some(state) = self.windows.get_mut(&window) {
            state.plugin_panel = false;
            state.settings_panel = false;
            state.capturing = None;
        }
    }

    fn toggle_settings_panel(&mut self, window: window::Id) {
        if self
            .windows
            .get(&window)
            .is_some_and(|state| state.settings_panel)
        {
            self.close_right_panel(window);
        } else {
            self.open_right_panel(window, RightPanel::Settings);
        }
    }

    /// Aplica los ajustes del menú a todas las ventanas: atajos y medidas de
    /// la celda. El padding y el tamaño de las pestañas se leen al dibujar;
    /// cada terminal nota el cambio de tamaño y recalcula filas y columnas.
    /// Ajustes de la estela del cursor, para la vista del terminal.
    fn trail_options(&self) -> TrailOptions {
        let value = |setting| self.settings.value(setting, &self.config);
        TrailOptions {
            duration: Duration::from_millis(value(Setting::TrailDuration) as u64),
            threshold: value(Setting::TrailThreshold),
            opacity: value(Setting::TrailOpacity) / 100.0,
            length: value(Setting::TrailLength),
        }
    }

    /// Ajustes de las partículas de «Power type», para la vista del terminal.
    fn power_options(&self) -> PowerOptions {
        let value = |setting| self.settings.value(setting, &self.config);
        PowerOptions {
            count: value(Setting::PowerCount) as usize,
            life: Duration::from_millis(value(Setting::PowerLife) as u64),
            size: value(Setting::PowerSize),
            speed: value(Setting::PowerForce) / 100.0 * 300.0,
        }
    }

    fn apply_settings(&mut self) {
        self.keymap = self.settings.keymap(&self.config);
        self.apply_font();
    }

    fn save_settings(&self) {
        if let Err(err) = self.settings.save() {
            tracing::warn!("no se pudieron guardar los ajustes: {err:#}");
        }
    }

    /// Tamaño del texto de la interfaz (barra, menús y paneles).
    fn ui_text_size(&self) -> f32 {
        self.settings.value(Setting::UiFontSize, &self.config)
    }

    fn tab_size(&self) -> TabSize {
        TabSize {
            width: self.settings.value(Setting::TabWidth, &self.config),
            // La barra nunca es más baja que su texto.
            height: self
                .settings
                .value(Setting::TabHeight, &self.config)
                .max((self.ui_text_size() * 1.85).ceil()),
            text_size: self.ui_text_size(),
        }
    }

    /// Sitio de las pestañas en la barra de una ventana.
    fn tab_strip(&self, window: window::Id) -> Option<TabStrip> {
        let tabs = self.workspace.window(window)?.tabs();
        let state = self.windows.get(&window)?;
        let size = self.tab_size();
        let widths = state
            .tab_motion
            .arrange(tabs, self.now)
            .into_iter()
            .map(|(_, progress)| motion::visible(size.width, progress))
            .collect();
        let width = state.size.width - self.window_margin() * 2.0;
        let has_sidebar = !self.sidebar_tabs().is_empty();
        Some(tab_bar::tab_strip(widths, has_sidebar, size, width))
    }

    /// Lugar de una pestaña en la barra, contando los huecos que se cierran.
    fn tab_slot(&self, window: window::Id, tab: TabId) -> Option<usize> {
        let tabs = self.workspace.window(window)?.tabs();
        let motion = &self.windows.get(&window)?.tab_motion;
        motion
            .arrange(tabs, self.now)
            .iter()
            .position(|(slot, _)| *slot == Slot::Tab(tab))
    }

    /// Posición en la tira de la pestaña que se arrastra: la del puntero, sin
    /// salirse de la parte visible. `None` si aún es un simple clic.
    fn dragged_left(&self, drag: &Drag) -> Option<f32> {
        let DragItem::Tab(_) = drag.item else {
            return None;
        };
        let state = self.windows.get(&drag.window)?;
        let cursor = state.cursor.filter(|_| drag.moving)?;
        if self.over_host(drag) {
            return None;
        }
        let strip = self.tab_strip(drag.window)?;
        let offset = strip.clamp(state.tab_scroll);
        let left = strip.to_strip(cursor.x - self.window_margin(), offset) - drag.grab;
        Some(strip.clamp_dragged(left, offset))
    }

    /// Lleva la pestaña arrastrada al puesto sobre el que está.
    fn reorder_dragged(&mut self) {
        if let Some(drag) = self.drag
            && let DragItem::Tab(tab) = drag.item
            && let Some(left) = self.dragged_left(&drag)
            && let Some(strip) = self.tab_strip(drag.window)
            && let Some(tabs) = self.workspace.window(drag.window)
        {
            let slot = strip.slot(left, tabs.tabs().len());
            self.workspace.move_tab(tab, slot);
        }
    }

    /// Velocidad a la que el arrastre en curso desplaza las pestañas.
    fn drag_scroll_speed(&self) -> f32 {
        let speed = || {
            let drag = self.drag.filter(|drag| drag.moving)?;
            // Solo con la pestaña en la barra.
            self.dragged_left(&drag)?;
            let state = self.windows.get(&drag.window)?;
            let strip = self.tab_strip(drag.window)?;
            let x = state.cursor?.x - self.window_margin();
            Some(strip.auto_scroll(x, strip.clamp(state.tab_scroll)))
        };
        speed().unwrap_or(0.0)
    }

    fn scroll_while_dragging(&mut self, now: Instant) {
        let speed = self.drag_scroll_speed();
        let Some(drag) = &mut self.drag else {
            return;
        };
        let last = drag.last_frame.replace(now);
        // Tras una pausa, el primer frame solo pone el reloj en marcha.
        let elapsed = last.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        let window = drag.window;
        if let Some(state) = self.windows.get_mut(&window) {
            state.tab_scroll += speed * elapsed.min(MAX_FRAME_TIME);
        }
        self.sync_tab_scroll();
        self.reorder_dragged();
    }

    /// Ajusta el desplazamiento de las pestañas tras cada mensaje: dentro de sus
    /// límites y, si cambió la pestaña activa o el ancho, hasta mostrarla.
    fn sync_tab_scroll(&mut self) {
        let windows: Vec<window::Id> = self.windows.keys().copied().collect();
        for window in windows {
            let Some(strip) = self.tab_strip(window) else {
                continue;
            };
            let Some(active) = self.workspace.active_tab(window) else {
                continue;
            };
            let index = self.tab_slot(window, active).unwrap_or(0);
            // El ancho cuenta: una pestaña nueva sigue a la vista según crece.
            let shown = Some((active, strip.available, strip.width(index)));
            if let Some(state) = self.windows.get_mut(&window) {
                state.tab_scroll = if state.tab_shown == shown {
                    strip.clamp(state.tab_scroll)
                } else {
                    strip.reveal(index, state.tab_scroll)
                };
                state.tab_shown = shown;
            }
        }
    }

    /// Hace que el árbol de cada panel abierto siga al directorio de trabajo
    /// de la pestaña activa de su ventana. Leer el directorio de la shell es
    /// barato (`/proc/<pid>/cwd`), así que se comprueba tras cada mensaje.
    fn sync_trees(&mut self) {
        if !self.plugins.is_enabled(Plugin::Folders) {
            return;
        }
        let options = self.tree_options();
        let tabs = self.sidebar_tabs();
        let open: Vec<window::Id> = self
            .windows
            .iter()
            .filter(|(_, state)| {
                state.sidebar_open && self.sidebar_tab(state, &tabs) == SidebarTab::Folders
            })
            .map(|(id, _)| *id)
            .collect();
        for window in open {
            let Some(cwd) = self.active_working_directory(window) else {
                continue;
            };
            if let Some(state) = self.windows.get_mut(&window) {
                match &mut state.tree {
                    Some(tree) => {
                        tree.follow(cwd);
                    }
                    None => state.tree = Some(FileTree::new(cwd, options)),
                }
            }
        }
    }

    /// Activa o desactiva un plugin en todas las ventanas y lo guarda en disco.
    fn set_plugin_enabled(&mut self, plugin: Plugin, enabled: bool) {
        if self.plugins.is_enabled(plugin) == enabled {
            return;
        }
        self.plugins.set_enabled(plugin, enabled);
        match plugin {
            Plugin::Folders if !enabled => {
                // Se suelta la memoria de los árboles.
                for state in self.windows.values_mut() {
                    state.tree = None;
                    state.menu = None;
                }
            }
            Plugin::Folders => {}
            Plugin::History if enabled => self.history = Some(History::load()),
            // El archivo se conserva; solo se deja de registrar.
            Plugin::History => self.history = None,
            Plugin::Themes if enabled => {
                self.apply_saved_theme();
            }
            Plugin::Themes => {
                self.colors = self.config.colors.clone();
                self.close_panel_tab(PanelTab::Themes);
            }
            Plugin::Fonts => {
                self.apply_font();
                if !enabled {
                    self.close_panel_tab(PanelTab::Fonts);
                }
            }
            Plugin::Links => self.hovered_link = None,
            Plugin::CursorTrail | Plugin::PowerType => {}
            Plugin::BlockStyles => {
                self.apply_block_style();
                if !enabled {
                    self.close_panel_tab(PanelTab::BlockStyles);
                }
            }
        }
        // Sin pestañas que mostrar, el panel se cierra.
        if self.sidebar_tabs().is_empty() {
            for state in self.windows.values_mut() {
                state.sidebar_open = false;
            }
        }
        if let Err(err) = self.plugins.save() {
            tracing::warn!("no se pudo guardar el estado de los plugins: {err:#}");
        }
    }

    /// Las ventanas que muestran esa pestaña del panel derecho vuelven a
    /// «Plugins» (su plugin se acaba de desactivar).
    fn close_panel_tab(&mut self, tab: PanelTab) {
        for state in self.windows.values_mut() {
            if state.plugin_panel_tab == tab {
                state.plugin_panel_tab = PanelTab::Plugins;
                state.theme_search_focused = false;
            }
        }
    }

    /// Fuente elegida en el plugin «Fuentes», si está activo y sigue
    /// instalada. `None` es la predeterminada.
    fn chosen_font(&self) -> Option<&str> {
        if !self.plugins.is_enabled(Plugin::Fonts) {
            return None;
        }
        self.plugins
            .font()
            .filter(|family| self.fonts.iter().any(|known| known == family))
    }

    /// Vuelve a medir la celda con la fuente efectiva. Cada terminal visible
    /// nota el cambio de medidas y recalcula sus filas y columnas; las
    /// pestañas ocultas lo hacen al mostrarse.
    fn apply_font(&mut self) {
        if self.plugins.is_enabled(Plugin::Fonts)
            && let Some(saved) = self.plugins.font()
            && self.chosen_font().is_none()
        {
            tracing::warn!(
                "la fuente guardada «{saved}» no está instalada o no es monoespaciada; \
                 se usa la predeterminada"
            );
        }
        let family = self.chosen_font().or(self.config.font.family.as_deref());
        let size = self.settings.value(Setting::FontSize, &self.config);
        self.metrics = CellMetrics::measure(fonts::font_for(family), size);
    }

    /// Aplica el tema guardado si existe y es válido. Devuelve si se aplicó.
    fn apply_saved_theme(&mut self) -> bool {
        match themes::find(&self.themes, &self.plugins.theme()) {
            Some(theme) => {
                self.colors = theme.colors.clone();
                true
            }
            None => false,
        }
    }

    /// Vuelve a leer la carpeta de temas y reaplica el activo, para que se
    /// vean los cambios de su archivo. Si ahora está roto, se mantiene la
    /// paleta actual.
    fn refresh_themes(&mut self) {
        self.themes = themes::load_all(&self.config.colors, themes::themes_dir().as_deref());
        if self.plugins.is_enabled(Plugin::Themes) && !self.apply_saved_theme() {
            tracing::warn!(
                "el tema «{}» ya no existe o tiene errores; se mantiene la paleta actual",
                self.plugins.theme().key()
            );
        }
    }

    /// Archivos de los temas de Gogh instalados.
    fn installed_gogh(&self) -> impl Iterator<Item = &String> {
        self.themes.iter().filter_map(|entry| match entry.id() {
            ThemeId::Gogh(file_name) => Some(file_name),
            _ => None,
        })
    }

    /// Relee los temas tras instalar o quitar los de Gogh. Si el elegido ya no
    /// está, vuelve el predeterminado.
    fn gogh_themes_changed(&mut self) {
        self.themes = themes::load_all(&self.config.colors, themes::themes_dir().as_deref());
        let chosen = self.plugins.theme();
        if matches!(chosen, ThemeId::Gogh(_)) && themes::find(&self.themes, &chosen).is_none() {
            self.plugins.set_theme(&ThemeId::DEFAULT);
            if let Err(err) = self.plugins.save() {
                tracing::warn!("no se pudo guardar el tema elegido: {err:#}");
            }
        }
        if self.plugins.is_enabled(Plugin::Themes) {
            self.apply_saved_theme();
        }
    }

    /// Mensajes de la pestaña «Tienda».
    fn update_store(&mut self, window: window::Id, message: StoreMessage) -> Task<Message> {
        let step = self.store.step();
        let work = match message {
            StoreMessage::Start => match self.store.start() {
                Some(run) => {
                    let (task, handle) = store_work(window, run, |send| {
                        let catalog =
                            gogh::fetch(&mut |progress| send(StoreEvent::Progress(progress)))?;
                        Ok(StoreEvent::Translated(Arc::new(catalog)))
                    })
                    .abortable();
                    self.store_download = Some(handle);
                    task
                }
                None => Task::none(),
            },
            StoreMessage::Cancel => {
                self.store.cancel();
                // Sin nadie que escuche, el hilo corta la descarga.
                if self.store.step().is_none()
                    && let Some(download) = self.store_download.take()
                {
                    download.abort();
                }
                Task::none()
            }
            StoreMessage::Event(run, event) => {
                let installed = matches!(event, StoreEvent::Installed(_));
                // Los instalados salen marcados al elegir: se releen por si la
                // carpeta cambió por fuera.
                if matches!(event, StoreEvent::Translated(_)) {
                    self.refresh_themes();
                }
                let files = self.installed_gogh().cloned().collect();
                self.store.on_event(run, event, &files);
                if installed {
                    self.gogh_themes_changed();
                }
                Task::none()
            }
            StoreMessage::QueryChanged(query) => {
                self.store.query = query;
                Task::none()
            }
            StoreMessage::Toggle(index) => {
                self.store.toggle(index);
                Task::none()
            }
            StoreMessage::MarkAll(mark) => {
                self.store.mark_all(mark);
                Task::none()
            }
            StoreMessage::Install => match self.store.install() {
                Some((run, selection)) => store_work(window, run, move |_| {
                    let dir = themes::themes_dir().context("no hay directorio de configuración")?;
                    gogh::install(&dir, &selection.catalog, &selection.marked)
                        .map(StoreEvent::Installed)
                }),
                None => Task::none(),
            },
            StoreMessage::Uninstall => {
                let result = themes::themes_dir()
                    .context("no hay directorio de configuración")
                    .and_then(|dir| gogh::uninstall(&dir));
                self.store.stage = Stage::Idle {
                    error: result.err().map(|err| format!("{err:#}")),
                };
                self.gogh_themes_changed();
                Task::none()
            }
            StoreMessage::ShowThemes => {
                self.store.cancel();
                // La pestaña «Temas» la aporta su plugin.
                self.set_plugin_enabled(Plugin::Themes, true);
                if let Some(state) = self.windows.get_mut(&window) {
                    state.plugin_panel_tab = PanelTab::Themes;
                }
                return self.panel_to_top(window);
            }
        };
        if self.store.step() == step {
            return work;
        }
        // Otra etapa es otra pantalla: la lista empieza arriba y el buscador,
        // si estaba, ya no tiene el teclado.
        let showing: Vec<window::Id> = self
            .windows
            .iter()
            .filter(|(_, state)| state.plugin_panel_tab == PanelTab::Store)
            .map(|(window, _)| *window)
            .collect();
        let reset = showing.into_iter().map(|window| self.panel_to_top(window));
        Task::batch(reset.collect::<Vec<_>>().into_iter().chain([work]))
    }

    /// La lista del panel de plugins vuelve arriba (cambió su contenido).
    fn panel_to_top(&mut self, window: window::Id) -> Task<Message> {
        if let Some(state) = self.windows.get_mut(&window) {
            state.panel_scroll = 0.0;
            state.theme_search_focused = false;
        }
        iced::widget::operation::scroll_to(
            plugin_panel::list_id(window),
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        )
    }

    /// Fija el estilo efectivo de los bloques: el guardado si el plugin está
    /// activo y el estilo existe y es válido; si no, la barra lateral.
    fn apply_block_style(&mut self) {
        if !self.plugins.is_enabled(Plugin::BlockStyles) {
            self.block_style = block_styles::default_style();
            return;
        }
        let saved = self.plugins.block_style();
        match block_styles::find(&self.block_styles, &saved) {
            Some(style) => self.block_style = style.clone(),
            None => {
                tracing::warn!(
                    "el estilo de bloques «{}» no existe o tiene errores; se usa la barra lateral",
                    saved.key()
                );
                self.block_style = block_styles::default_style();
            }
        }
    }

    /// Vuelve a leer la carpeta de estilos de bloques y reaplica el activo.
    fn refresh_block_styles(&mut self) {
        self.block_styles = block_styles::load_all(block_styles::block_styles_dir().as_deref());
        self.apply_block_style();
    }

    /// Escribe la ruta de un archivo del árbol en la pestaña activa, relativa
    /// a la carpeta de la shell si está dentro de ella.
    fn insert_tree_path(&mut self, window: window::Id, path: &Path) {
        if let Some(tab) = self.focused_terminal(window) {
            let cwd = tab.session.working_directory().unwrap_or_default();
            let shown = path.strip_prefix(&cwd).unwrap_or(path);
            if !tab.session.insert_path(shown) {
                tracing::info!("árbol: hay otro programa en primer plano; no se escribe nada");
            }
        }
    }

    /// Ejecuta una acción del menú contextual del árbol y lo cierra.
    fn run_tree_action(
        &mut self,
        window: window::Id,
        path: &Path,
        action: TreeAction,
    ) -> Task<Message> {
        let Some(state) = self.windows.get_mut(&window) else {
            return Task::none();
        };
        state.menu = None;
        let copied = match action {
            TreeAction::Open => {
                open_link(&path.to_string_lossy());
                return Task::none();
            }
            TreeAction::OpenFolder => {
                if let Some(folder) = path.parent() {
                    open_link(&folder.to_string_lossy());
                }
                return Task::none();
            }
            TreeAction::InsertPath => {
                self.insert_tree_path(window, path);
                return Task::none();
            }
            TreeAction::CopyName => path.file_name().map(PathBuf::from),
            TreeAction::CopyRelativePath => {
                state.tree.as_ref().map(|tree| tree.relative_path(path))
            }
            TreeAction::CopyAbsolutePath => Some(path.to_path_buf()),
        };
        copied.map_or_else(Task::none, |text| {
            iced::clipboard::write(text.to_string_lossy().into_owned())
        })
    }

    fn tree_options(&self) -> TreeOptions {
        TreeOptions {
            show_hidden: self.config.sidebar.show_hidden,
            respect_gitignore: self.config.sidebar.respect_gitignore,
        }
    }

    /// Copia al portapapeles el texto seleccionado en una pestaña.
    fn copy_selection(&self, tab: Option<SessionId>) -> Task<Message> {
        tab.and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.session.selected_text())
            .map_or_else(Task::none, iced::clipboard::write)
    }

    fn new_tab(&mut self, window: window::Id) {
        let Some(state) = self.windows.get(&window) else {
            return;
        };
        let (size, terminal) = (state.size, state.terminal);
        let cwd = self.active_working_directory(window);
        if let Some(session) = self.spawn_session(cwd, terminal, size) {
            let tab = self.add_layout(PaneLayout::new(session));
            self.workspace.add_tab(window, tab);
            let duration = self.animation_duration();
            if let Some(state) = self.windows.get_mut(&window) {
                state.tab_motion.add(tab, duration);
                state.tab_motion.start(self.now);
            }
        }
    }

    /// Una pestaña va a salir de su ventana (cerrada o sacada a otra): deja un
    /// hueco que se cierra poco a poco.
    fn collapse_tab(&mut self, id: TabId) {
        let Some(window) = self.workspace.window_of(id) else {
            return;
        };
        let index = self
            .workspace
            .window(window)
            .and_then(|tabs| tabs.tabs().iter().position(|tab| *tab == id));
        let title = self.tab_title(id);
        let duration = self.animation_duration();
        if let (Some(index), Some(state)) = (index, self.windows.get_mut(&window)) {
            state
                .tab_motion
                .remove(id, index, title, duration, self.now);
        }
    }

    /// Título de una pestaña: el de su panel con foco.
    fn tab_title(&self, id: TabId) -> String {
        self.layouts
            .get(&id)
            .map_or_else(String::new, |layout| self.pane_title(layout.focus()))
    }

    fn pane_title(&self, id: SessionId) -> String {
        self.sessions
            .get(&id)
            .and_then(|tab| tab.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| DEFAULT_TAB_TITLE.to_owned())
    }

    fn animation_duration(&self) -> Duration {
        let millis = self.config.ui.animation_duration;
        // Un valor sin sentido (negativo, `nan`) equivale a no animar.
        Duration::from_millis(millis.clamp(0.0, 2000.0) as u64)
    }

    /// Cierra una pestaña y todos sus paneles.
    fn close_tab(&mut self, tab: TabId) -> Task<Message> {
        self.collapse_tab(tab);
        for id in self.remove_layout(tab) {
            self.forget_session(id);
        }
        self.cancel_drag(DragItem::Tab(tab));
        self.remove_tab(tab)
    }

    /// Cierra un panel; si es el último, también su pestaña.
    fn close_pane(&mut self, id: SessionId) -> Task<Message> {
        let Some(tab) = self.tab_of(id) else {
            return Task::none();
        };
        let removed = self
            .layouts
            .get_mut(&tab)
            .is_some_and(|layout| layout.remove(id));
        if !removed {
            return self.close_tab(tab);
        }
        self.forget_session(id);
        Task::none()
    }

    /// Al soltar la sesión se cierra el PTY y la shell recibe SIGHUP.
    fn forget_session(&mut self, id: SessionId) {
        self.sessions.remove(&id);
        self.cancel_drag(DragItem::Pane(id));
    }

    fn cancel_drag(&mut self, item: DragItem) {
        self.drag.take_if(|drag| drag.item == item);
        self.pending_drop.take_if(|drop| drop.item == item);
    }

    /// Quita una pestaña de su ventana y, si era la última, cierra la ventana.
    fn remove_tab(&mut self, tab: TabId) -> Task<Message> {
        let Some(Removed {
            window,
            window_closed: true,
        }) = self.workspace.remove_tab(tab)
        else {
            return Task::none();
        };
        self.windows.remove(&window);
        if self.workspace.is_empty() {
            iced::exit()
        } else {
            window::close(window)
        }
    }

    /// Saca una pestaña a una ventana nueva del mismo tamaño, sin reiniciarla.
    fn detach(&mut self, tab: TabId) -> Task<Message> {
        if !self.workspace.can_detach(tab) {
            return Task::none();
        }
        let size = self.window_size_of(tab);
        self.collapse_tab(tab);
        let removed = self.remove_tab(tab);
        Task::batch([removed, self.open_detached(tab, size)])
    }

    fn window_size_of(&self, tab: TabId) -> Size {
        self.workspace
            .window_of(tab)
            .and_then(|window| self.windows.get(&window))
            .map_or_else(|| self.default_window_size(), |state| state.size)
    }

    /// Ventana nueva para una pestaña que ya no está en ninguna.
    fn open_detached(&mut self, tab: TabId, size: Size) -> Task<Message> {
        let (window, open) = window::open(self.window_settings(size));
        self.workspace.open_window(window, tab);
        let duration = self.animation_duration();
        let mut state = WindowState::new(size, duration);
        // En su ventana se despliega cuando esta ya se ve (`WindowOpened`).
        state.tab_motion.add(tab, duration);
        self.windows.insert(window, state);
        open.map(Message::WindowOpened)
    }

    fn open_window(&mut self, tab: TabId, size: Size) -> Task<Message> {
        let (id, open) = window::open(self.window_settings(size));
        self.workspace.open_window(id, tab);
        self.windows
            .insert(id, WindowState::new(size, self.animation_duration()));
        open.map(Message::WindowOpened)
    }

    // --- Paneles ------------------------------------------------------------

    /// Registra los paneles de una pestaña nueva.
    fn add_layout(&mut self, layout: PaneLayout<SessionId>) -> TabId {
        let tab = TabId(self.next_tab);
        self.next_tab += 1;
        self.layouts.insert(tab, layout);
        tab
    }

    /// Olvida los paneles de una pestaña y los devuelve.
    fn remove_layout(&mut self, tab: TabId) -> Vec<SessionId> {
        self.layouts
            .remove(&tab)
            .map(|layout| layout.panes())
            .unwrap_or_default()
    }

    /// Pestaña en la que está un panel.
    fn tab_of(&self, pane: SessionId) -> Option<TabId> {
        self.layouts
            .iter()
            .find(|(_, layout)| layout.contains(pane))
            .map(|(tab, _)| *tab)
    }

    fn active_layout(&mut self, window: window::Id) -> Option<&mut PaneLayout<SessionId>> {
        let tab = self.workspace.active_tab(window)?;
        self.layouts.get_mut(&tab)
    }

    fn focus_toward(&mut self, window: window::Id, side: Side) {
        if let Some(layout) = self.active_layout(window) {
            layout.focus_toward(side);
        }
    }

    /// Margen del texto en los terminales de una pestaña.
    fn pane_padding(&self, layout: &PaneLayout<SessionId>) -> Padding {
        let padding = self.settings.value(Setting::Padding, &self.config);
        if layout.is_single() {
            Padding::new(padding)
        } else {
            // Arriba, la cabecera ya separa el texto del borde.
            let top = (padding / 2.0).max(MIN_PANE_PADDING);
            Padding::new(padding.max(MIN_PANE_PADDING)).top(top)
        }
    }

    /// Lo que se dibuja de un panel.
    fn pane(&self, layout: &PaneLayout<SessionId>, id: SessionId) -> Option<PaneContent<'_>> {
        let session = &self.sessions.get(&id)?.session;
        let focused = id == layout.focus();
        let padding = self.pane_padding(layout);
        let terminal = terminal_view::terminal(TerminalView {
            session,
            scheme: &self.colors,
            metrics: self.metrics,
            block_style: &self.block_style,
            bleed: padding.left.min(padding.top),
            focused,
            on_resize: Message::Resized,
            on_select: Message::Select,
            on_input: Message::Input,
            links: self.plugins.is_enabled(Plugin::Links),
            cursor_trail: (focused && self.plugins.is_enabled(Plugin::CursorTrail))
                .then(|| self.trail_options()),
            power_type: self
                .plugins
                .is_enabled(Plugin::PowerType)
                .then(|| self.power_options()),
            hovered_link: self
                .hovered_link
                .as_ref()
                .filter(|(link, _)| *link == id)
                .map(|(_, link)| link),
            on_link_hover: Message::LinkHover,
            on_open_link: Message::OpenLink,
        });
        Some(PaneContent {
            id,
            title: self.pane_title(id),
            terminal: container(terminal)
                .width(Fill)
                .height(Fill)
                .padding(padding)
                .into(),
        })
    }

    fn pane_action(&mut self, window: window::Id, action: PaneAction) -> Task<Message> {
        match action {
            PaneAction::Scrolled(id, delta) => self.scroll_session(id, delta),
            PaneAction::Pressed(id, position) => {
                self.start_drag(window, DragItem::Pane(id), None, position, 0.0);
            }
            PaneAction::Split(id, side) => self.split_pane(window, id, side),
            PaneAction::Close(id) => return self.close_pane(id),
            // La vista se vuelve a colocar tras cualquier mensaje.
            PaneAction::ResizeEnd => {}
            PaneAction::Focus(id) | PaneAction::Zoom(id) => {
                if let Some(layout) = self.active_layout(window) {
                    layout.set_focus(id);
                    if matches!(action, PaneAction::Zoom(_)) {
                        layout.toggle_zoom();
                    }
                }
            }
            PaneAction::Ratio(divider, ratio) => {
                if let Some(layout) = self.active_layout(window) {
                    layout.set_ratio(divider, ratio);
                }
            }
            PaneAction::Balance => {
                if let Some(layout) = self.active_layout(window) {
                    layout.balance();
                }
            }
        }
        Task::none()
    }

    fn scroll_session(&self, id: SessionId, delta: ScrollDelta) {
        let lines = match delta {
            ScrollDelta::Lines { y, .. } => y * 3.0,
            ScrollDelta::Pixels { y, .. } => y / self.metrics.height,
        };
        let lines = lines.round() as i32;
        if lines != 0
            && let Some(tab) = self.sessions.get(&id)
        {
            tab.session.scroll(lines);
        }
    }

    /// Abre una sesión nueva junto a un panel de la pestaña activa, en su mismo
    /// directorio.
    fn split_pane(&mut self, window: window::Id, target: SessionId, side: Side) {
        let Some(area) = self.pane_area_with(window, false) else {
            return;
        };
        let cwd = self
            .sessions
            .get(&target)
            .and_then(|tab| tab.session.working_directory());
        let Some(layout) = self.active_layout(window) else {
            return;
        };
        // Se prueba la división para abrir la shell ya con su tamaño.
        let mut trial = layout.clone();
        let probe = SessionId::next();
        if !trial.split(target, side, probe) {
            return;
        }
        let padding = self.pane_padding(&trial);
        let size = trial
            .rects(area.size())
            .into_iter()
            .find(|(id, _)| *id == probe)
            .map(|(_, card)| {
                let body = pane_view::body_size(card.size(), self.ui_text_size());
                TerminalSize::from_pixels(
                    body.width - padding.x(),
                    body.height - padding.y(),
                    self.metrics.width,
                    self.metrics.height,
                )
            });
        if let Some(session) = self.spawn_session(cwd, size, area.size())
            && let Some(layout) = self.active_layout(window)
        {
            layout.split(target, side, session);
        }
    }

    // --- Arrastrar pestañas y paneles ---------------------------------------

    fn start_drag(
        &mut self,
        window: window::Id,
        item: DragItem,
        host: Option<TabId>,
        origin: Point,
        grab: f32,
    ) {
        if let Some(state) = self.windows.get_mut(&window) {
            state.cursor = None;
            state.cursor_left = false;
        }
        self.pending_drop = None;
        self.drag = Some(Drag {
            window,
            item,
            host,
            origin,
            grab,
            moving: false,
            last_frame: None,
            landed: None,
        });
    }

    /// Hueco alrededor de los paneles cuando hay varios. El margen de la ventana, si
    /// lo hay, ya los separa de sus bordes.
    fn pane_inset(&self, single: bool) -> Padding {
        if single {
            Padding::ZERO
        } else if self.window_margin() > 0.0 {
            Padding::ZERO.top(GAP)
        } else {
            Padding::new(GAP)
        }
    }

    fn pane_area(&self, window: window::Id) -> Option<Rectangle> {
        let tab = self.workspace.active_tab(window)?;
        self.pane_area_with(window, self.layouts.get(&tab)?.is_single())
    }

    /// Sitio de los paneles en la ventana, bajo la barra y entre los laterales, si
    /// la pestaña tiene uno solo o varios.
    fn pane_area_with(&self, window: window::Id, single: bool) -> Option<Rectangle> {
        let state = self.windows.get(&window)?;
        let margin = self.window_margin();
        let left = if state.sidebar_open && !self.sidebar_tabs().is_empty() {
            self.panel_width(state, PanelSide::Left)
        } else {
            0.0
        };
        let right = if state.open_panel().is_some() {
            self.panel_width(state, PanelSide::Right)
        } else {
            0.0
        };
        let top = margin + self.tab_size().height;
        let inset = self.pane_inset(single);
        Some(Rectangle {
            x: margin + left + inset.left,
            y: top + inset.top,
            width: (state.size.width - 2.0 * margin - left - right - inset.x()).max(0.0),
            height: (state.size.height - top - margin - inset.y()).max(0.0),
        })
    }

    /// ¿Está una pestaña arrastrada sobre el terminal, con otra donde soltarla?
    fn over_host(&self, drag: &Drag) -> bool {
        let cursor = self
            .windows
            .get(&drag.window)
            .and_then(|state| state.cursor);
        drag.moving
            && drag.host.is_some()
            && cursor
                .zip(self.pane_area(drag.window))
                .is_some_and(|(cursor, area)| area.contains(cursor))
    }

    /// Mientras una pestaña se arrastra sobre el terminal se ve la otra, en la que
    /// se puede soltar; de vuelta en la barra, la arrastrada.
    fn show_drag_host(&mut self) {
        if let Some(drag) = self.drag.filter(|drag| drag.moving)
            && let DragItem::Tab(tab) = drag.item
        {
            let host = drag.host.filter(|_| self.over_host(&drag));
            self.workspace.select_tab(host.unwrap_or(tab));
        }
    }

    /// Dónde cae lo arrastrado si se suelta en un punto de una ventana.
    fn drop_target(&self, window: window::Id, point: Point, item: DragItem) -> Option<DropTarget> {
        let area = self.pane_area(window)?;
        if point.y < area.y {
            return Some(DropTarget::Bar);
        }
        let tab = self.workspace.active_tab(window)?;
        let point = point - Vector::new(area.x, area.y);
        let (pane, card) = self
            .layouts
            .get(&tab)?
            .rects(area.size())
            .into_iter()
            .find(|(_, card)| card.contains(point))?;
        // Sobre sí mismo no hay nada que mover.
        if item == DragItem::Tab(tab) || item == DragItem::Pane(pane) {
            return None;
        }
        Some(DropTarget::Pane(pane, Side::nearest(point, card)))
    }

    /// Suelta una pestaña o un panel en un punto de una ventana.
    fn drop_at(&mut self, window: window::Id, point: Point, item: DragItem) -> Task<Message> {
        match (self.drop_target(window, point, item), item) {
            (Some(DropTarget::Pane(target, side)), _) => self.dock(window, item, target, side),
            (Some(DropTarget::Bar), DragItem::Tab(tab))
                if self.workspace.window_of(tab) == Some(window) =>
            {
                Task::none()
            }
            (Some(DropTarget::Bar), _) => self.drop_on_bar(window, point, item),
            (None, DragItem::Tab(tab)) => {
                self.workspace.select_tab(tab);
                Task::none()
            }
            (None, DragItem::Pane(_)) => Task::none(),
        }
    }

    /// Añade lo arrastrado como panel de la pestaña activa, junto a `target`.
    fn dock(
        &mut self,
        window: window::Id,
        item: DragItem,
        target: SessionId,
        side: Side,
    ) -> Task<Message> {
        if let DragItem::Pane(pane) = item
            && let Some(layout) = self.active_layout(window)
            && layout.contains(pane)
        {
            layout.move_pane(pane, target, side);
            return Task::none();
        }
        let Some(host) = self.workspace.active_tab(window) else {
            return Task::none();
        };
        let (layout, task) = self.take(item);
        if let Some(moved) = layout
            && let Some(host) = self.layouts.get_mut(&host)
        {
            host.insert(target, side, moved);
        }
        // Al quitar una pestaña pudo cambiar la activa.
        self.workspace.select_tab(host);
        task
    }

    /// Añade lo arrastrado a la barra como pestaña.
    fn drop_on_bar(&mut self, window: window::Id, point: Point, item: DragItem) -> Task<Message> {
        let index = self
            .tab_strip(window)
            .zip(self.windows.get(&window))
            .zip(self.workspace.window(window))
            .map_or(usize::MAX, |((strip, state), tabs)| {
                let offset = strip.clamp(state.tab_scroll);
                let center = strip.to_strip(point.x - self.window_margin(), offset);
                strip.slot(center - self.tab_size().width / 2.0, tabs.tabs().len() + 1)
            });
        let (layout, task) = self.take(item);
        let Some(layout) = layout else {
            return task;
        };
        let tab = self.add_layout(layout);
        self.workspace.add_tab(window, tab);
        self.workspace.move_tab(tab, index);
        let duration = self.animation_duration();
        if let Some(state) = self.windows.get_mut(&window) {
            state.tab_motion.add(tab, duration);
            state.tab_motion.start(self.now);
        }
        task
    }

    /// Saca una pestaña o un panel de donde está, sin cerrar sus sesiones. Solo
    /// para ponerlo en otro sitio que ya existe o se abre a continuación.
    fn take(&mut self, item: DragItem) -> (Option<PaneLayout<SessionId>>, Task<Message>) {
        let tab = match item {
            DragItem::Tab(tab) => Some(tab),
            DragItem::Pane(pane) => match self.tab_of(pane) {
                Some(tab)
                    if self
                        .layouts
                        .get_mut(&tab)
                        .is_some_and(|layout| layout.remove(pane)) =>
                {
                    return (Some(PaneLayout::new(pane)), Task::none());
                }
                // Es el único de su pestaña: se va entera.
                tab => tab,
            },
        };
        let Some(tab) = tab else {
            return (None, Task::none());
        };
        self.collapse_tab(tab);
        (self.layouts.remove(&tab), self.remove_tab(tab))
    }

    /// Lo arrastrado se soltó fuera de las ventanas de Termita.
    fn move_to_new_window(&mut self, item: DragItem) -> Task<Message> {
        let tab = match item {
            DragItem::Tab(tab) => Some(tab),
            DragItem::Pane(pane) => self.tab_of(pane),
        };
        let Some(tab) = tab else {
            return Task::none();
        };
        match item {
            DragItem::Pane(pane) if self.layouts.get(&tab).is_some_and(|l| !l.is_single()) => {
                let size = self.window_size_of(tab);
                let (layout, task) = self.take(DragItem::Pane(pane));
                let Some(layout) = layout else {
                    return task;
                };
                let tab = self.add_layout(layout);
                self.open_detached(tab, size)
            }
            _ => self.detach(tab),
        }
    }

    /// Lanza una sesión nueva. Si no se conoce el tamaño en celdas, se estima
    /// a partir del tamaño de la ventana.
    fn spawn_session(
        &mut self,
        working_directory: Option<PathBuf>,
        terminal: Option<TerminalSize>,
        window_size: Size,
    ) -> Option<SessionId> {
        let size = terminal.unwrap_or_else(|| self.estimate_terminal_size(window_size));
        let options = SessionOptions {
            // Termita usa siempre fish, sea cual sea `$SHELL`.
            shell: Some((
                "fish".to_owned(),
                vec!["--init-command".to_owned(), FISH_INTEGRATION.to_owned()],
            )),
            scrollback: self.config.scrollback,
            working_directory,
        };
        match Session::spawn(options, size) {
            Ok(session) => {
                let id = session.id();
                self.sessions.insert(
                    id,
                    Terminal {
                        session,
                        title: None,
                    },
                );
                Some(id)
            }
            Err(err) => {
                tracing::error!("no se pudo abrir una sesión: {err:#}");
                None
            }
        }
    }

    // --- Utilidades ---------------------------------------------------------

    /// Sesión del panel con foco de la pestaña activa: la que recibe el teclado.
    fn focused(&self, window: window::Id) -> Option<SessionId> {
        let tab = self.workspace.active_tab(window)?;
        self.layouts.get(&tab).map(PaneLayout::focus)
    }

    fn focused_terminal(&mut self, window: window::Id) -> Option<&mut Terminal> {
        let id = self.focused(window)?;
        self.sessions.get_mut(&id)
    }

    fn active_working_directory(&self, window: window::Id) -> Option<PathBuf> {
        self.focused(window)
            .and_then(|id| self.sessions.get(&id))
            .and_then(|tab| tab.session.working_directory())
            .or_else(|| std::env::current_dir().ok())
    }

    fn default_window_size(&self) -> Size {
        Size::new(self.config.window.width, self.config.window.height)
    }

    fn estimate_terminal_size(&self, window_size: Size) -> TerminalSize {
        let padding = self.settings.value(Setting::Padding, &self.config) * 2.0;
        let around = padding + self.window_margin() * 2.0;
        TerminalSize::from_pixels(
            window_size.width - around,
            window_size.height - around - self.tab_size().height,
            self.metrics.width,
            self.metrics.height,
        )
    }

    /// Margen entre el borde de las ventanas y su contenido.
    fn window_margin(&self) -> f32 {
        window_frame::margin(self.config.window.margin)
    }

    /// Radio de las esquinas de una ventana. Maximizada llega a los bordes de la
    /// pantalla: esquinas rectas.
    fn window_radius(&self, maximized: bool) -> f32 {
        if maximized || !self.transparency {
            0.0
        } else {
            window_frame::corner_radius(self.config.window.corner_radius)
        }
    }

    /// Opacidad de la barra, los paneles y el margen.
    fn translucency(&self) -> Translucency {
        if self.transparency {
            Translucency::new(self.settings.value(Setting::Opacity, &self.config))
        } else {
            Translucency::OPAQUE
        }
    }

    /// Zona que hay que desenfocar detrás de una ventana.
    fn blur_shape(&self, state: &WindowState) -> Option<BlurShape> {
        if self.translucency().is_opaque() || !self.settings.blur(&self.config) {
            return None;
        }
        Some(BlurShape {
            size: state.size,
            radius: self.window_radius(state.maximized),
        })
    }

    /// Pide al compositor el desenfoque de las ventanas en las que cambió.
    fn sync_blur(&mut self) -> Task<Message> {
        let changed: Vec<_> = self
            .windows
            .iter()
            .filter(|(_, state)| state.opened)
            .map(|(id, state)| (*id, self.blur_shape(state)))
            .filter(|(id, shape)| self.windows[id].blur != *shape)
            .collect();
        if changed.is_empty() {
            return Task::none();
        }
        Task::batch(changed.into_iter().map(|(id, shape)| {
            if let Some(state) = self.windows.get_mut(&id) {
                state.blur = shape;
            }
            window::run(id, move |window| background_blur::apply(id, window, shape))
                .map(|()| Message::BlurUpdated)
        }))
    }

    fn window_settings(&self, size: Size) -> window::Settings {
        window::Settings {
            size,
            // Los botones y los bordes los pone Termita (`window_frame.rs`).
            decorations: false,
            transparent: self.transparency,
            exit_on_close_request: true,
            icon: window_icon(),
            platform_specific: window::settings::PlatformSpecific {
                application_id: "termita".to_owned(),
                ..window::settings::PlatformSpecific::default()
            },
            ..window::Settings::default()
        }
    }
}

/// Lado del icono incrustado en `assets/termita-64.rgba` (RGBA sin cabecera).
const ICON_SIZE: u32 = 64;

/// Icono de la ventana. En Wayland el compositor lo toma de la entrada
/// `termita.desktop` (por el `application_id`); este sirve para X11/XWayland.
fn window_icon() -> Option<window::Icon> {
    let rgba = include_bytes!("../assets/termita-64.rgba").to_vec();
    window::icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE)
        .inspect_err(|error| tracing::warn!("icono de la ventana no válido: {error}"))
        .ok()
}

/// Datos de la suscripción a los eventos de una sesión. Solo el `id` cuenta
/// para identificarla, así `iced` la mantiene viva mientras exista la sesión
/// (aunque la pestaña cambie de ventana).
struct SessionEvents {
    id: SessionId,
    receiver: Arc<Mutex<Option<UnboundedReceiver<SessionEvent>>>>,
}

impl Hash for SessionEvents {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

fn session_stream(data: &SessionEvents) -> impl futures::Stream<Item = Message> + use<> {
    let id = data.id;
    let receiver = data
        .receiver
        .lock()
        .ok()
        .and_then(|mut receiver| receiver.take());
    futures::stream::iter(receiver)
        .flatten()
        .map(move |event| Message::Session(id, event))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_icono_incrustado_tiene_el_tamano_esperado() {
        assert!(window_icon().is_some());
    }
}

/// Abre un enlace con `xdg-open`, sin esperar a que termine (un hilo recoge
/// el proceso para que no quede zombi).
fn open_link(uri: &str) {
    match std::process::Command::new("xdg-open")
        .arg(uri)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(err) => tracing::warn!("no se pudo abrir {uri}: {err}"),
    }
}
