mod about_view;
mod charts;
mod command_palette;
mod components_view;
mod connections_view;
mod dashboard_view;
mod desktop_hud;
mod file_locks_view;
mod history_view;
mod icon_cache;
mod palette;
mod performance_view;
mod processes_view;
mod services_view;
mod settings_view;
mod startup_view;
mod tray_popup;
mod treemap_view;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, Theme, ThemeMode, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_uptime, set_decimal_byte_units};
use monitor_core::{
    AppSettings, AppWindowInfo, CURRENT_VERSION, ConnectionEntry, FileLocker, McpServerHandle,
    NvmeSmartInfo,
    PawnIoState, PowerPlanPreset, ProcessDetails, ProcessEntry, ProcessKind, ProcessPriority,
    ProcessRule, ServiceEntry, ServiceStartMode, SignatureStatus, SortColumn, SortOrder,
    StartupEntry, SystemMonitor, SystemSnapshot, TrayController, TrayEvent, TrayWorkArea,
    UpdateCheckOutcome, UpdateReleaseInfo, check_for_updates, delete_service,
    download_and_prepare_update, download_pawnio_modules, export_diagnostics_report,
    export_settings_backup, filter_and_sort_processes, find_file_lockers, get_active_power_plan,
    hide_main_window, import_settings_json, inspect_process_details, is_autostart_enabled,
    is_process_elevated, is_taskmgr_replaced, launch_update_swapper, list_connections,
    list_services, list_startup_items, load_settings, matches_multi_query, open_url,
    open_windows_task_manager, pawnio_status, primary_work_area, read_nvme_smart,
    reconnect_pawnio, relaunch_as_admin, restart_service, reveal_in_explorer, save_settings,
    set_active_power_plan, set_autostart_enabled, set_efficiency_mode, set_pawnio_enabled,
    set_process_affinity, set_process_priority, set_process_suspended, set_service_start_mode,
    set_startup_enabled, set_taskmgr_replaced, set_window_topmost_by_title, show_main_window,
    signature_sort_rank, start_service, stop_service, sync_window_dwm_backdrop, terminate_pids,
    terminate_process, terminate_process_tree, toggle_main_window, toggle_maximize_main_window,
    trim_process_working_sets,
};
use desktop_hud::{DesktopHudView, TaskbarMiniBarView};
use tray_popup::{TrayHoverView, TrayQuickPanelView, TraySharedState, popup_bounds_above_taskbar};

use icon_cache::ProcessIconCache;
pub use palette::{BackdropMode, GlassTheme};
use palette::{AccentPreset, UiPalette, card_shadow, format_thousands, tabular_nums};

/// Applies `Theme::change` and clears the opaque `gpui_base::Root` background
/// token when a translucent backdrop mode is active so Windows 11 DWM backdrop
/// (Acrylic / Mica / Mica Alt / Glass) shows cleanly behind `MonitorView`.
pub fn apply_root_theme_transparency(
    is_dark: bool,
    backdrop: BackdropMode,
    window: Option<&mut Window>,
    cx: &mut App,
) {
    let mode = if is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);
    if backdrop != BackdropMode::Opaque {
        Theme::update(cx, |theme| {
            theme.colors.background = transparent_black();
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorTab {
    Overview,
    Processes,
    Performance,
    Services,
    Startup,
    Connections,
    FileLocks,
    History,
    Components,
    Settings,
    About,
}

impl MonitorTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Resumen",
            Self::Processes => "Procesos",
            Self::Performance => "Rendimiento",
            Self::Services => "Servicios",
            Self::Startup => "Inicio",
            Self::Connections => "Conexiones",
            Self::FileLocks => "Archivos en uso",
            Self::History => "Historial",
            Self::Components => "Componentes",
            Self::Settings => "Configuración",
            Self::About => "Acerca de",
        }
    }

    pub fn all() -> [Self; 11] {
        [
            Self::Overview,
            Self::Processes,
            Self::Performance,
            Self::History,
            Self::Services,
            Self::Startup,
            Self::Connections,
            Self::FileLocks,
            Self::Components,
            Self::Settings,
            Self::About,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProcessViewMode {
    Grouped,
    Tree,
    Distribution,
    Flat,
}

impl ProcessViewMode {
    pub(crate) fn from_key(key: &str) -> Self {
        match key {
            "tree" => Self::Tree,
            "distribution" => Self::Distribution,
            "flat" => Self::Flat,
            _ => Self::Grouped,
        }
    }

    pub(crate) fn as_key(self) -> &'static str {
        match self {
            Self::Grouped => "grouped",
            Self::Tree => "tree",
            Self::Distribution => "distribution",
            Self::Flat => "flat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerfSection {
    Cpu,
    Memory,
    Disks,
    Network,
    Gpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComponentsSection {
    SystemTray,
    DesktopMonitor,
    TaskbarMonitor,
    Thresholds,
    MoreComponents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSection {
    Appearance,
    StartupTray,
    Shortcuts,
    Permissions,
    Animations,
    DataHistory,
    AiAccess,
    Rules,
    Updates,
    ImportExport,
}

impl SettingsSection {
    pub(crate) fn all() -> [Self; 10] {
        [
            Self::Appearance,
            Self::StartupTray,
            Self::Shortcuts,
            Self::Permissions,
            Self::Animations,
            Self::DataHistory,
            Self::AiAccess,
            Self::Rules,
            Self::Updates,
            Self::ImportExport,
        ]
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Appearance => 0,
            Self::StartupTray => 1,
            Self::Shortcuts => 2,
            Self::Permissions => 3,
            Self::Animations => 4,
            Self::DataHistory => 5,
            Self::AiAccess => 6,
            Self::Rules => 7,
            Self::Updates => 8,
            Self::ImportExport => 9,
        }
    }

    pub(crate) fn from_index(ix: usize) -> Self {
        Self::all().get(ix).copied().unwrap_or(Self::Appearance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServiceSortColumn {
    DisplayName,
    Name,
    Pid,
    State,
    StartType,
    Description,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartupSortColumn {
    Name,
    Enabled,
    Trigger,
    Location,
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConnectionSortColumn {
    Protocol,
    LocalAddr,
    RemoteAddr,
    State,
    Pid,
    ProcessName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistorySortColumn {
    Name,
    Cpu,
    Memory,
    Disk,
    Status,
}

pub(crate) fn render_sortable_col_header(
    id: impl Into<ElementId>,
    label: &'static str,
    is_sorted: bool,
    sort_order: SortOrder,
    align_right: bool,
    p: UiPalette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h_full()
        .gap_1()
        .items_center()
        .cursor_pointer()
        .whitespace_nowrap()
        .overflow_hidden()
        .when(align_right, |r| r.justify_end())
        .hover(move |s| s.text_color(p.text_primary))
        .text_color(if is_sorted {
            p.text_primary
        } else {
            p.text_secondary
        })
        .child(div().truncate().child(label))
        .when(is_sorted, |r| {
            r.child(
                Icon::new(match sort_order {
                    SortOrder::Ascending => IconName::ChevronUp,
                    SortOrder::Descending => IconName::ChevronDown,
                })
                .size(px(11.))
                .text_color(p.accent),
            )
        })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TableColWidths {
    pub st_name: f32,
    pub st_state: f32,
    pub st_trigger: f32,
    pub st_loc: f32,
    pub svc_display: f32,
    pub svc_name: f32,
    pub svc_pid: f32,
    pub svc_state: f32,
    pub svc_start: f32,
    pub conn_proto: f32,
    pub conn_local: f32,
    pub conn_remote: f32,
    pub conn_state: f32,
    pub conn_pid: f32,
    pub proc_pid: f32,
    pub proc_cpu: f32,
    pub proc_mem: f32,
    pub proc_read: f32,
    pub proc_write: f32,
    pub proc_sig: f32,
    pub proc_status: f32,
}

impl Default for TableColWidths {
    fn default() -> Self {
        Self {
            st_name: 230.0,
            st_state: 146.0,
            st_trigger: 136.0,
            st_loc: 190.0,
            svc_display: 230.0,
            svc_name: 150.0,
            svc_pid: 68.0,
            svc_state: 124.0,
            svc_start: 178.0,
            conn_proto: 74.0,
            conn_local: 204.0,
            conn_remote: 204.0,
            conn_state: 136.0,
            conn_pid: 78.0,
            proc_pid: 66.0,
            proc_cpu: 78.0,
            proc_mem: 94.0,
            proc_read: 86.0,
            proc_write: 86.0,
            proc_sig: 102.0,
            proc_status: 108.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizableCol {
    StName,
    StState,
    StTrigger,
    StLoc,
    SvcDisplay,
    SvcName,
    SvcPid,
    SvcState,
    SvcStart,
    ConnProto,
    ConnLocal,
    ConnRemote,
    ConnState,
    ConnPid,
    ProcPid,
    ProcCpu,
    ProcMem,
    ProcRead,
    ProcWrite,
    ProcSig,
    ProcStatus,
}

impl ResizableCol {
    pub(crate) fn get(self, w: &TableColWidths) -> f32 {
        match self {
            Self::StName => w.st_name,
            Self::StState => w.st_state,
            Self::StTrigger => w.st_trigger,
            Self::StLoc => w.st_loc,
            Self::SvcDisplay => w.svc_display,
            Self::SvcName => w.svc_name,
            Self::SvcPid => w.svc_pid,
            Self::SvcState => w.svc_state,
            Self::SvcStart => w.svc_start,
            Self::ConnProto => w.conn_proto,
            Self::ConnLocal => w.conn_local,
            Self::ConnRemote => w.conn_remote,
            Self::ConnState => w.conn_state,
            Self::ConnPid => w.conn_pid,
            Self::ProcPid => w.proc_pid,
            Self::ProcCpu => w.proc_cpu,
            Self::ProcMem => w.proc_mem,
            Self::ProcRead => w.proc_read,
            Self::ProcWrite => w.proc_write,
            Self::ProcSig => w.proc_sig,
            Self::ProcStatus => w.proc_status,
        }
    }

    pub(crate) fn default_width(self) -> f32 {
        self.get(&TableColWidths::default())
    }

    pub(crate) fn set(self, w: &mut TableColWidths, val: f32) {
        let clamped = match self {
            Self::StName | Self::StLoc | Self::SvcDisplay | Self::SvcName => val.clamp(100.0, 560.0),
            Self::StState | Self::StTrigger | Self::SvcState | Self::SvcStart | Self::ConnState => {
                val.clamp(92.0, 340.0)
            }
            Self::ConnLocal | Self::ConnRemote => val.clamp(110.0, 480.0),
            Self::SvcPid | Self::ConnPid | Self::ConnProto | Self::ProcPid => val.clamp(52.0, 160.0),
            Self::ProcCpu | Self::ProcMem | Self::ProcRead | Self::ProcWrite => {
                val.clamp(60.0, 220.0)
            }
            Self::ProcSig | Self::ProcStatus => val.clamp(78.0, 260.0),
        };
        match self {
            Self::StName => w.st_name = clamped,
            Self::StState => w.st_state = clamped,
            Self::StTrigger => w.st_trigger = clamped,
            Self::StLoc => w.st_loc = clamped,
            Self::SvcDisplay => w.svc_display = clamped,
            Self::SvcName => w.svc_name = clamped,
            Self::SvcPid => w.svc_pid = clamped,
            Self::SvcState => w.svc_state = clamped,
            Self::SvcStart => w.svc_start = clamped,
            Self::ConnProto => w.conn_proto = clamped,
            Self::ConnLocal => w.conn_local = clamped,
            Self::ConnRemote => w.conn_remote = clamped,
            Self::ConnState => w.conn_state = clamped,
            Self::ConnPid => w.conn_pid = clamped,
            Self::ProcPid => w.proc_pid = clamped,
            Self::ProcCpu => w.proc_cpu = clamped,
            Self::ProcMem => w.proc_mem = clamped,
            Self::ProcRead => w.proc_read = clamped,
            Self::ProcWrite => w.proc_write = clamped,
            Self::ProcSig => w.proc_sig = clamped,
            Self::ProcStatus => w.proc_status = clamped,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ActiveColResize {
    col: ResizableCol,
    start_x: f32,
    start_width: f32,
    invert_delta: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryMetric {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
}

impl HistoryMetric {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memoria",
            Self::Disk => "Disco",
            Self::Network => "Red",
            Self::Gpu => "GPU",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Cpu => "Uso de CPU",
            Self::Memory => "Memoria en uso",
            Self::Disk => "Actividad de disco",
            Self::Network => "Tráfico de red",
            Self::Gpu => "Memoria GPU",
        }
    }

    pub(crate) fn all() -> [Self; 5] {
        [
            Self::Cpu,
            Self::Memory,
            Self::Disk,
            Self::Network,
            Self::Gpu,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryTableMode {
    Moment,
    Interval,
}

#[derive(Debug, Clone)]
pub(crate) struct ProcessContextMenu {
    pub position: Point<Pixels>,
    pub target_pid: u32,
    pub target_name: String,
    pub exe_path: Option<String>,
    pub group_key: Option<String>,
    pub group_pids: Vec<u32>,
    pub group_expanded: bool,
    pub show_priority_submenu: bool,
    pub show_copy_submenu: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ServiceContextMenu {
    pub position: Point<Pixels>,
    pub service_name: String,
    pub display_name: String,
    pub pid: Option<u32>,
    pub is_running: bool,
    pub start_type: String,
    pub binary_path: Option<String>,
    pub show_copy_submenu: bool,
    pub confirm_delete: bool,
}

#[derive(Clone)]
pub(crate) enum UpdateUiState {
    Idle,
    Checking,
    UpToDate { latest: String },
    Available(UpdateReleaseInfo),
    Downloading { version: String },
    Installing { version: String },
    Error(String),
}

#[derive(Clone)]
pub(crate) enum PendingKillAction {
    Single {
        pid: u32,
        name: String,
        rescan_locks: bool,
    },
    Tree {
        pid: u32,
        name: String,
    },
    Group {
        name: String,
        pids: Vec<u32>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct MonitorConfig {
    pub initial_file_lock_path: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) enum ProcessRow {
    GroupHeader {
        key: String,
        name: String,
        exe_path: Option<String>,
        pids: Vec<u32>,
        count: usize,
        total_cpu: f32,
        total_mem: u64,
        total_read: u64,
        total_write: u64,
        primary_pid: u32,
        status: String,
        expanded: bool,
        any_32bit: bool,
        any_hung: bool,
        any_elevated_user: bool,
        sig_status: SignatureStatus,
        kind: ProcessKind,
    },
    SingleProcess(ProcessEntry),
    GroupChild {
        proc_entry: ProcessEntry,
    },
    WindowRow {
        window: AppWindowInfo,
        parent_pid: u32,
    },
    TreeNode {
        proc_entry: ProcessEntry,
        depth: usize,
        has_children: bool,
        expanded: bool,
    },
}

pub struct MonitorView {
    focus_handle: FocusHandle,
    monitor: Arc<Mutex<SystemMonitor>>,
    snapshot: SystemSnapshot,
    active_tab: MonitorTab,
    perf_section: PerfSection,
    perf_detail_view: bool,
    paused: bool,
    settings: AppSettings,
    is_dark: bool,
    backdrop_mode: BackdropMode,
    accent: AccentPreset,
    glass_opacity: u8,
    glass_theme: GlassTheme,
    sidebar_collapsed: bool,
    dashboard_chart_metric: HistoryMetric,
    show_pc_panel: bool,
    active_power_plan: PowerPlanPreset,
    cmd_palette_open: bool,
    cmd_palette_input: Entity<InputState>,
    cmd_palette_query: String,
    threshold_streak_secs: u32,
    active_alert: Option<(bool, String)>,
    alert_dismissed_until: Option<Instant>,
    treemap_hover_summary: Option<String>,
    process_table_hovered: bool,
    show_badges_expanded: bool,
    pending_close_prompt: bool,
    close_prompt_dont_ask: bool,
    history_selected_idx: Option<usize>,
    last_proc_flags: HashMap<String, (bool, SignatureStatus)>,
    last_sample_at: Instant,
    sample_period_secs: f32,
    smooth_disk_io_peak: f64,
    smooth_disk_rw_peak: f64,
    smooth_net_peak: f64,
    smooth_net_dual_peak: f64,
    icon_cache: ProcessIconCache,
    app_center_avatar: Option<Arc<RenderImage>>,

    // Global top search box (routes to active tab)
    global_search_input: Entity<InputState>,
    global_query: String,

    // Processes state
    active_only: bool,
    grouped_view: bool,
    process_view_mode: ProcessViewMode,
    expanded_groups: HashSet<String>,
    collapsed_tree_pids: HashSet<u32>,
    sort_by: SortColumn,
    sort_order: SortOrder,
    filtered_processes: Vec<ProcessEntry>,
    display_rows: Vec<ProcessRow>,
    selected_pid: Option<u32>,
    selected_proc_cpu_history: VecDeque<f32>,
    selected_proc_details: Option<(u32, ProcessDetails)>,
    selected_proc_connections: Vec<ConnectionEntry>,
    show_inspector_modules: bool,
    context_menu: Option<ProcessContextMenu>,
    pending_kill: Option<PendingKillAction>,
    starred_processes: HashSet<String>,
    suspended_pids: HashSet<u32>,
    efficiency_pids: HashSet<u32>,
    process_cpu_trends: HashMap<String, VecDeque<f32>>,
    action_feedback: Option<(bool, String)>,
    process_list_scroll: UniformListScrollHandle,

    // Services state
    services: Vec<ServiceEntry>,
    filtered_services: Vec<ServiceEntry>,
    service_sort_by: ServiceSortColumn,
    service_sort_order: SortOrder,
    selected_service: Option<String>,
    service_feedback: Option<(bool, String)>,
    service_context_menu: Option<ServiceContextMenu>,
    editing_service_note: Option<String>,
    service_note_input: Entity<InputState>,
    service_list_scroll: UniformListScrollHandle,

    // Startup state
    startup_items: Vec<StartupEntry>,
    filtered_startup: Vec<StartupEntry>,
    startup_sort_by: StartupSortColumn,
    startup_sort_order: SortOrder,
    selected_startup_id: Option<String>,
    startup_feedback: Option<(bool, String)>,
    startup_list_scroll: UniformListScrollHandle,
    col_widths: TableColWidths,
    col_resize: Option<ActiveColResize>,

    // Connections state
    connections: Vec<ConnectionEntry>,
    filtered_connections: Vec<ConnectionEntry>,
    conn_sort_by: ConnectionSortColumn,
    conn_sort_order: SortOrder,
    connection_list_scroll: UniformListScrollHandle,

    // File locks state
    file_lock_input: Entity<InputState>,
    file_lockers: Vec<FileLocker>,
    file_lock_status: Option<(bool, String)>,

    // History, Components & Settings state
    history_window_secs: usize,
    history_metric: HistoryMetric,
    history_overlay: Option<HistoryMetric>,
    history_table_mode: HistoryTableMode,
    history_sort: Option<(HistorySortColumn, SortOrder)>,
    components_section: ComponentsSection,
    components_search_input: Entity<InputState>,
    components_query: String,
    settings_section: SettingsSection,
    settings_scroll_handle: ScrollHandle,
    settings_scroll_pinned: Option<SettingsSection>,
    settings_search_input: Entity<InputState>,
    settings_query: String,
    is_elevated: bool,
    taskmgr_replaced: bool,
    autostart_enabled: bool,
    settings_feedback: Option<(bool, String)>,
    rule_process_input: Entity<InputState>,
    rule_draft_mode: String,
    applied_rule_pids: HashSet<u32>,
    show_third_party_notices: bool,
    about_feedback: Option<(bool, String)>,
    disk_smart: Option<NvmeSmartInfo>,
    disk_smart_hex: bool,
    disk_show_serial: bool,

    tray_controller: Option<Arc<TrayController>>,
    tray_state: Arc<Mutex<TraySharedState>>,
    shared_snapshot: Arc<RwLock<Option<SystemSnapshot>>>,
    mcp_server: Option<McpServerHandle>,
    mcp_error: Option<String>,
    tray_hover_win: Option<(AnyWindowHandle, Entity<TrayHoverView>)>,
    tray_quick_win: Option<(AnyWindowHandle, Entity<TrayQuickPanelView>)>,
    desktop_hud_win: Option<(AnyWindowHandle, Entity<DesktopHudView>)>,
    taskbar_bar_win: Option<(AnyWindowHandle, Entity<TaskbarMiniBarView>)>,

    _subscriptions: Vec<Subscription>,
    _sampler_task: Task<()>,
    _tray_task: Task<()>,
    _anim_30fps_task: Task<()>,
    update_state: UpdateUiState,
    _pawnio_task: Option<Task<()>>,
    _update_task: Option<Task<()>>,
}

impl MonitorView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_config(MonitorConfig::default(), window, cx)
    }

    pub fn new_for_file_lock(
        path: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_config(
            MonitorConfig {
                initial_file_lock_path: Some(path.into()),
            },
            window,
            cx,
        )
    }

    pub fn with_config(
        config: MonitorConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = load_settings();
        set_pawnio_enabled(settings.kernel_sensors_enabled);
        set_decimal_byte_units(settings.byte_unit_mode == "decimal");
        let is_dark = settings.dark_mode;
        let backdrop_mode = BackdropMode::from_key(&settings.backdrop);
        let accent = AccentPreset::from_key(&settings.accent);
        let glass_opacity = settings.glass_opacity.clamp(15, 100);
        let glass_theme = GlassTheme::from_key(&settings.glass_theme);
        let sidebar_collapsed = settings.sidebar_collapsed;
        let process_view_mode = ProcessViewMode::from_key(&settings.process_view_mode);
        let active_power_plan = get_active_power_plan();
        let focus_handle = cx.focus_handle();

        let initial_hist_cap = ((settings.history_retention_mins as usize) * 60).clamp(60, 1800);
        let mut monitor = SystemMonitor::new(initial_hist_cap);
        monitor.set_record_history(settings.record_history_enabled);
        monitor.set_persist_history(settings.persist_history_to_disk);
        let initial_snapshot = monitor.sample();
        let monitor = Arc::new(Mutex::new(monitor));

        let services: Vec<ServiceEntry> = Vec::new();
        let startup_items: Vec<StartupEntry> = Vec::new();

        let mut icon_cache = ProcessIconCache::default();
        icon_cache.warm_paths(
            initial_snapshot
                .processes
                .iter()
                .filter_map(|p| p.exe_path.as_deref()),
            12,
        );

        let app_center_avatar = icon_cache::load_patoma89_avatar();

        let global_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Buscar nombre, PID, ruta o servicio...")
        });
        let file_lock_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(r"Ruta completa del archivo (ej. C:\ruta\archivo.docx)...")
        });
        let service_note_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Escribe una nota para este servicio..."));
        let components_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar componentes"));
        let settings_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Buscar configuración"));
        let rule_process_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Nombre del programa, p. ej., chrome.exe")
        });
        let cmd_palette_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Escribe un comando, pestaña o proceso (ej. chrome, ram, glass)...")
        });

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe(
            &global_search_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.global_query = input.read(cx).value().to_string();
                    this.rebuild_all_filters();
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &components_search_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.components_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &settings_search_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.settings_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));
        subscriptions.push(cx.subscribe(
            &cmd_palette_input,
            |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.cmd_palette_query = input.read(cx).value().to_string();
                    cx.notify();
                }
            },
        ));

        let mut active_tab = MonitorTab::Overview;
        let mut initial_lockers = Vec::new();
        let mut initial_lock_status = None;
        if let Some(ref initial_path) = config.initial_file_lock_path {
            active_tab = MonitorTab::FileLocks;
            file_lock_input.update(cx, |state, cx| {
                state.set_value(initial_path.clone(), window, cx);
            });
            match find_file_lockers(initial_path) {
                Ok(list) => {
                    let msg = if list.is_empty() {
                        "No se detectaron procesos bloqueando este archivo.".to_string()
                    } else {
                        format!("Se encontraron {} proceso(s) usando el archivo.", list.len())
                    };
                    initial_lock_status = Some((true, msg));
                    initial_lockers = list;
                }
                Err(err) => {
                    initial_lock_status = Some((false, err.to_string()));
                }
            }
        }

        let process_names = build_process_name_map(&initial_snapshot.processes);
        let connections: Vec<ConnectionEntry> = Vec::new();

        let sampler_monitor = Arc::clone(&monitor);
        let initial_sample_period_secs = (settings.sample_interval_ms as f32 / 1000.0).max(0.25);
        let mut next_sleep_ms = settings.sample_interval_ms.clamp(250, 10_000);
        let sampler_task = cx.spawn(async move |this, cx| {
            loop {
                let (paused, interval_ms, pause_display_off, selected_pid) = this
                    .read_with(cx, |view, _| {
                        (
                            view.paused,
                            view.settings.sample_interval_ms.clamp(250, 10_000),
                            view.settings.pause_on_display_off,
                            view.selected_pid,
                        )
                    })
                    .unwrap_or((true, 1000, true, None));

                cx.background_executor()
                    .timer(Duration::from_millis(next_sleep_ms.min(interval_ms)))
                    .await;

                if paused
                    || (pause_display_off && monitor_core::is_system_display_off_or_suspended())
                {
                    next_sleep_ms = interval_ms;
                    continue;
                }

                let sample_start = Instant::now();
                let monitor_bg = Arc::clone(&sampler_monitor);
                let (next_snapshot, next_details) = cx
                    .background_executor()
                    .spawn(async move {
                        let mut guard = monitor_bg.lock().unwrap_or_else(|e| e.into_inner());
                        let snap = guard.sample();
                        drop(guard);
                        let details = selected_pid.and_then(|pid| {
                            snap.processes.iter().find(|p| p.pid == pid).map(|pr| {
                                let exe = pr.exe_path.as_deref();
                                (pid, inspect_process_details(pid, exe, &snap.processes))
                            })
                        });
                        (snap, details)
                    })
                    .await;
                let sample_elapsed_ms = sample_start.elapsed().as_millis() as u64;
                next_sleep_ms = interval_ms.saturating_sub(sample_elapsed_ms).max(50);

                let update_res = this.update(cx, |view, cx| {
                    view.apply_snapshot_with_details(next_snapshot, next_details);
                    view.sync_tray_metrics(cx);
                    cx.notify();
                });
                if update_res.is_err() {
                    break;
                }
            }
        });

        let grouped_view = settings.grouped_processes;
        let show_pc_panel = settings.show_pc_panel;
        let initial_starred: HashSet<String> = settings
            .starred_processes
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        let is_elevated = is_process_elevated();
        let taskmgr_replaced = is_taskmgr_replaced();
        let autostart_enabled = is_autostart_enabled();
        let disk_smart: Option<NvmeSmartInfo> = None;

        cx.spawn(async move |this, cx| {
            let (bg_services, bg_startup, bg_conns, bg_smart) = cx
                .background_executor()
                .spawn(async move {
                    let svcs = list_services();
                    let startup = list_startup_items();
                    let conns = list_connections(&process_names);
                    let smart = read_nvme_smart();
                    (svcs, startup, conns, smart)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.icon_cache.warm_paths(
                    bg_startup.iter().filter_map(|s| s.exe_path.as_deref()),
                    12,
                );
                view.services = bg_services;
                view.startup_items = bg_startup;
                view.connections = bg_conns;
                view.disk_smart = bg_smart;
                view.rebuild_filtered_services();
                view.rebuild_filtered_startup();
                view.rebuild_filtered_connections();
                cx.notify();
            });
        })
        .detach();

        let initial_snapshot_for_mcp = initial_snapshot.clone();
        let tray_state = Arc::new(Mutex::new(TraySharedState::default()));
        let (tray_controller, tray_rx) =
            match TrayController::start(settings.tray_show_icon, settings.tray_hover_card) {
                Some((ctrl, rx)) => (Some(Arc::new(ctrl)), Some(rx)),
                None => (None, None),
            };
        let tray_task = cx.spawn(async move |this, cx| {
            let Some(rx) = tray_rx else {
                return;
            };
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let mut events = Vec::new();
                while let Ok(ev) = rx.try_recv() {
                    events.push(ev);
                }
                if events.is_empty() {
                    continue;
                }
                let res = this.update(cx, |view, cx| {
                    view.handle_tray_events(events, cx);
                });
                if res.is_err() {
                    break;
                }
            }
        });

        let anim_30fps_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                let res = this.update(cx, |view, cx| {
                    if view.paused
                        || !view.settings.smooth_60fps
                        || view.settings.chart_fps_mode != "30"
                    {
                        return;
                    }
                    let chart_visible = match view.active_tab {
                        MonitorTab::Overview | MonitorTab::Performance | MonitorTab::History => true,
                        MonitorTab::Processes => {
                            view.settings.show_process_strip || view.selected_pid.is_some()
                        }
                        _ => false,
                    };
                    if chart_visible {
                        cx.notify();
                    }
                });
                if res.is_err() {
                    break;
                }
            }
        });

        let mut view = Self {
            focus_handle,
            monitor,
            snapshot: initial_snapshot,
            active_tab,
            perf_section: PerfSection::Cpu,
            perf_detail_view: false,
            paused: false,
            settings,
            is_dark,
            backdrop_mode,
            accent,
            glass_opacity,
            glass_theme,
            sidebar_collapsed,
            dashboard_chart_metric: HistoryMetric::Cpu,
            show_pc_panel,
            active_power_plan,
            cmd_palette_open: false,
            cmd_palette_input,
            cmd_palette_query: String::new(),
            threshold_streak_secs: 0,
            active_alert: None,
            alert_dismissed_until: None,
            treemap_hover_summary: None,
            process_table_hovered: false,
            show_badges_expanded: false,
            pending_close_prompt: false,
            close_prompt_dont_ask: false,
            history_selected_idx: None,
            last_proc_flags: HashMap::new(),
            last_sample_at: Instant::now(),
            sample_period_secs: initial_sample_period_secs,
            smooth_disk_io_peak: 64.0 * 1024.0,
            smooth_disk_rw_peak: 64.0 * 1024.0,
            smooth_net_peak: 32.0 * 1024.0,
            smooth_net_dual_peak: 100.0 * 1024.0 / 8.0,
            icon_cache,
            app_center_avatar,
            global_search_input,
            global_query: String::new(),
            active_only: false,
            grouped_view,
            process_view_mode,
            expanded_groups: HashSet::new(),
            collapsed_tree_pids: HashSet::new(),
            sort_by: SortColumn::Cpu,
            sort_order: SortOrder::Descending,
            filtered_processes: Vec::new(),
            display_rows: Vec::new(),
            selected_pid: None,
            selected_proc_cpu_history: VecDeque::with_capacity(30),
            selected_proc_details: None,
            selected_proc_connections: Vec::new(),
            show_inspector_modules: false,
            context_menu: None,
            pending_kill: None,
            starred_processes: initial_starred,
            suspended_pids: HashSet::new(),
            efficiency_pids: HashSet::new(),
            process_cpu_trends: HashMap::new(),
            action_feedback: None,
            process_list_scroll: UniformListScrollHandle::new(),
            services,
            filtered_services: Vec::new(),
            service_sort_by: ServiceSortColumn::DisplayName,
            service_sort_order: SortOrder::Ascending,
            selected_service: None,
            service_feedback: None,
            service_context_menu: None,
            editing_service_note: None,
            service_note_input,
            service_list_scroll: UniformListScrollHandle::new(),
            startup_items,
            filtered_startup: Vec::new(),
            startup_sort_by: StartupSortColumn::Name,
            startup_sort_order: SortOrder::Ascending,
            selected_startup_id: None,
            startup_feedback: None,
            startup_list_scroll: UniformListScrollHandle::new(),
            col_widths: TableColWidths::default(),
            col_resize: None,
            connections,
            filtered_connections: Vec::new(),
            conn_sort_by: ConnectionSortColumn::ProcessName,
            conn_sort_order: SortOrder::Ascending,
            connection_list_scroll: UniformListScrollHandle::new(),
            file_lock_input,
            file_lockers: initial_lockers,
            file_lock_status: initial_lock_status,
            history_window_secs: 300,
            history_metric: HistoryMetric::Cpu,
            history_overlay: Some(HistoryMetric::Memory),
            history_table_mode: HistoryTableMode::Moment,
            history_sort: None,
            components_section: ComponentsSection::SystemTray,
            components_search_input,
            components_query: String::new(),
            settings_section: SettingsSection::Appearance,
            settings_scroll_handle: ScrollHandle::new(),
            settings_scroll_pinned: None,
            settings_search_input,
            settings_query: String::new(),
            is_elevated,
            taskmgr_replaced,
            autostart_enabled,
            settings_feedback: None,
            rule_process_input,
            rule_draft_mode: "efficiency".to_string(),
            applied_rule_pids: HashSet::new(),
            show_third_party_notices: false,
            about_feedback: None,
            disk_smart,
            disk_smart_hex: false,
            disk_show_serial: false,
            tray_controller,
            tray_state,
            shared_snapshot: Arc::new(RwLock::new(Some(initial_snapshot_for_mcp))),
            mcp_server: None,
            mcp_error: None,
            tray_hover_win: None,
            tray_quick_win: None,
            desktop_hud_win: None,
            taskbar_bar_win: None,
            _subscriptions: subscriptions,
            _sampler_task: sampler_task,
            _tray_task: tray_task,
            _anim_30fps_task: anim_30fps_task,
            update_state: UpdateUiState::Idle,
            _pawnio_task: None,
            _update_task: None,
        };
        view.update_rate_ceilings();
        view.update_process_trends();
        view.rebuild_all_filters();
        view.sync_mcp_server();
        view.sync_tray_metrics(cx);
        let init_dark = view.is_dark;
        let init_dwm = view.backdrop_mode.to_dwm_kind();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            sync_window_dwm_backdrop("TaskPulse", init_dark, init_dwm);
            let _ = cx;
        })
        .detach();
        if view.settings.desktop_widget_enabled || view.settings.taskbar_monitor_enabled {
            view.schedule_secondary_windows_sync(cx);
        }
        if view.settings.kernel_sensors_enabled
            && view.snapshot.sensors.pawnio_status.state == PawnIoState::ModulesMissing
        {
            view.trigger_download_pawnio_modules(cx);
        }
        if view.settings.auto_check_updates {
            let source = view.settings.download_source.clone();
            let auto_upd = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(2500))
                    .await;
                let res = cx
                    .background_executor()
                    .spawn(async move { check_for_updates(&source) })
                    .await;
                let _ = this.update(cx, |view, cx| {
                    match res {
                        Ok(UpdateCheckOutcome::Available(info)) => {
                            view.update_state = UpdateUiState::Available(info);
                        }
                        Ok(UpdateCheckOutcome::UpToDate { latest, .. }) => {
                            view.update_state = UpdateUiState::UpToDate { latest };
                        }
                        Err(_) => {
                            view.update_state = UpdateUiState::Idle;
                        }
                    }
                    cx.notify();
                });
            });
            view._update_task = Some(auto_upd);
        }
        view
    }

    pub(crate) fn palette(&self) -> UiPalette {
        UiPalette::for_config(
            self.is_dark,
            self.backdrop_mode,
            self.accent,
            self.glass_opacity,
            self.glass_theme,
        )
    }

    pub(crate) fn scroll_phase(&self) -> f32 {
        if self.paused || !self.settings.smooth_60fps || self.settings.chart_fps_mode == "off" {
            -1.0
        } else {
            let period = self.sample_period_secs.max(0.25);
            let raw = (self.last_sample_at.elapsed().as_secs_f32() / period).clamp(0.0, 1.0);
            if self.settings.chart_fps_mode == "30" {
                (raw * 30.0).floor() / 30.0
            } else {
                raw
            }
        }
    }

    fn persist_settings(&mut self) {
        self.settings.dark_mode = self.is_dark;
        self.settings.theme_mode = if self.is_dark {
            "dark".to_string()
        } else {
            "light".to_string()
        };
        self.settings.backdrop = self.backdrop_mode.as_key().to_string();
        self.settings.accent = self.accent.as_key().to_string();
        self.settings.glass_opacity = self.glass_opacity;
        self.settings.glass_theme = self.glass_theme.as_key().to_string();
        self.settings.sidebar_collapsed = self.sidebar_collapsed;
        self.settings.process_view_mode = self.process_view_mode.as_key().to_string();
        self.settings.grouped_processes = self.grouped_view;
        self.settings.show_pc_panel = self.show_pc_panel;
        let mut starred: Vec<String> = self.starred_processes.iter().cloned().collect();
        starred.sort();
        self.settings.starred_processes = starred;
        let _ = save_settings(&self.settings);
    }

    fn apply_runtime_settings(&mut self) {
        set_decimal_byte_units(self.settings.byte_unit_mode == "decimal");
        let cap = ((self.settings.history_retention_mins as usize) * 60).clamp(60, 1800);
        let rec = self.settings.record_history_enabled;
        let persist = self.settings.persist_history_to_disk;
        let mut guard = self.monitor.lock().unwrap_or_else(|e| e.into_inner());
        guard.set_record_history(rec);
        guard.set_persist_history(persist);
        guard.set_history_capacity(cap);
        drop(guard);
        self.sync_mcp_server();
    }

    fn sync_mcp_server(&mut self) {
        if self.settings.ai_mcp_enabled {
            if self.mcp_server.is_none() {
                if let Ok(mut shared) = self.shared_snapshot.write() {
                    *shared = Some(self.snapshot.clone());
                }
                match McpServerHandle::start(Arc::clone(&self.shared_snapshot)) {
                    Ok(handle) => {
                        self.mcp_server = Some(handle);
                        self.mcp_error = None;
                    }
                    Err(err) => {
                        self.mcp_error = Some(err.to_string());
                    }
                }
            }
        } else {
            if let Some(mut handle) = self.mcp_server.take() {
                handle.stop();
            }
            self.mcp_error = None;
        }
    }

    pub(crate) fn update_setting(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut AppSettings),
    ) {
        f(&mut self.settings);
        self.apply_runtime_settings();
        self.persist_settings();
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    fn update_process_trends(&mut self) {
        let mut cpu_by_name: HashMap<String, f32> = HashMap::new();
        let mut live_pids: HashSet<u32> = HashSet::with_capacity(self.snapshot.processes.len());
        for proc_entry in &self.snapshot.processes {
            live_pids.insert(proc_entry.pid);
            let key = proc_entry.name.to_ascii_lowercase();
            *cpu_by_name.entry(key).or_insert(0.0) += proc_entry.cpu_percent;
        }
        for (key, cpu) in &cpu_by_name {
            let queue = self
                .process_cpu_trends
                .entry(key.clone())
                .or_insert_with(|| VecDeque::with_capacity(24));
            if queue.len() >= 24 {
                queue.pop_front();
            }
            queue.push_back(cpu.clamp(0.0, 100.0));
        }
        self.process_cpu_trends.retain(|k, _| cpu_by_name.contains_key(k));
        self.suspended_pids.retain(|pid| live_pids.contains(pid));
        self.efficiency_pids.retain(|pid| live_pids.contains(pid));
        self.applied_rule_pids.retain(|pid| live_pids.contains(pid));
        self.enforce_process_rules();
    }

    fn enforce_process_rules(&mut self) {
        if self.settings.process_rules.is_empty() {
            return;
        }
        for proc_entry in &self.snapshot.processes {
            if self.applied_rule_pids.contains(&proc_entry.pid) {
                continue;
            }
            let pname = proc_entry.name.to_ascii_lowercase();
            if let Some(rule) = self
                .settings
                .process_rules
                .iter()
                .find(|r| r.process_name.eq_ignore_ascii_case(&pname))
            {
                if rule.efficiency_mode {
                    let _ = set_efficiency_mode(proc_entry.pid, true);
                    self.efficiency_pids.insert(proc_entry.pid);
                } else {
                    let prio = match rule.priority.as_str() {
                        "low" => ProcessPriority::BelowNormal,
                        "high" => ProcessPriority::High,
                        _ => ProcessPriority::Normal,
                    };
                    let _ = set_process_priority(proc_entry.pid, prio);
                }
                self.applied_rule_pids.insert(proc_entry.pid);
            }
        }
    }

    fn update_rate_ceilings(&mut self) {
        let hist = &self.snapshot.history;
        let disk_io_raw = hist
            .disk_io_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .copied()
            .fold(0.0_f64, f64::max);
        let disk_rw_raw = hist
            .disk_read_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .chain(hist.disk_write_bytes_per_sec.iter().rev().take(60))
            .copied()
            .fold(0.0_f64, f64::max);
        let net_io_raw = hist
            .net_rx_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .zip(hist.net_tx_bytes_per_sec.iter().rev().take(60))
            .map(|(r, t)| r + t)
            .fold(0.0_f64, f64::max);
        let net_dual_raw = hist
            .net_rx_bytes_per_sec
            .iter()
            .rev()
            .take(60)
            .chain(hist.net_tx_bytes_per_sec.iter().rev().take(60))
            .copied()
            .fold(0.0_f64, f64::max);

        self.smooth_disk_io_peak = crate::charts::smooth_peak_ceiling(
            self.smooth_disk_io_peak,
            disk_io_raw,
            64.0 * 1024.0,
        );
        self.smooth_disk_rw_peak = crate::charts::smooth_peak_ceiling(
            self.smooth_disk_rw_peak,
            disk_rw_raw,
            64.0 * 1024.0,
        );
        self.smooth_net_peak = crate::charts::smooth_peak_ceiling(
            self.smooth_net_peak,
            net_io_raw,
            32.0 * 1024.0,
        );
        self.smooth_net_dual_peak = crate::charts::smooth_peak_ceiling(
            self.smooth_net_dual_peak,
            net_dual_raw,
            100.0 * 1024.0 / 8.0,
        );
    }

    fn apply_snapshot(&mut self, snapshot: SystemSnapshot) {
        self.apply_snapshot_with_details(snapshot, None);
    }

    fn apply_snapshot_with_details(
        &mut self,
        snapshot: SystemSnapshot,
        precomputed_details: Option<(u32, ProcessDetails)>,
    ) {
        if self.mcp_server.is_some()
            && let Ok(mut shared) = self.shared_snapshot.write()
        {
            *shared = Some(snapshot.clone());
        }
        self.snapshot = snapshot;
        let now = Instant::now();
        let measured = now.duration_since(self.last_sample_at).as_secs_f32().clamp(0.25, 10.0);
        self.sample_period_secs = (self.sample_period_secs * 0.7 + measured * 0.3).clamp(0.25, 10.0);
        self.last_sample_at = now;
        self.update_rate_ceilings();
        self.icon_cache.warm_paths(
            self.snapshot
                .processes
                .iter()
                .filter_map(|p| p.exe_path.as_deref()),
            6,
        );
        self.update_process_trends();

        if let Some(pid) = self.selected_pid
            && let Some(proc_entry) = self.snapshot.processes.iter().find(|p| p.pid == pid)
        {
            if self.selected_proc_cpu_history.len() >= 30 {
                self.selected_proc_cpu_history.pop_front();
            }
            self.selected_proc_cpu_history
                .push_back(proc_entry.cpu_percent);
            if let Some((det_pid, details)) = precomputed_details
                && det_pid == pid
            {
                self.selected_proc_details = Some((det_pid, details));
            }
        }

        self.rebuild_filtered_processes();
        self.evaluate_thresholds();
        if self.active_tab == MonitorTab::Connections {
            let names = build_process_name_map(&self.snapshot.processes);
            self.connections = list_connections(&names);
            self.rebuild_filtered_connections();
        }
    }

    pub(crate) fn refresh_disk_smart(&mut self, cx: &mut Context<Self>) {
        self.disk_smart = read_nvme_smart();
        cx.notify();
    }

    pub(crate) fn quit_app(&mut self, cx: &mut Context<Self>) {
        if let Some(mut handle) = self.mcp_server.take() {
            handle.stop();
        }
        self.close_tray_hover(cx);
        self.close_tray_quick(cx);
        self.close_desktop_hud(cx);
        self.close_taskbar_bar(cx);
        if let Some(ref ctrl) = self.tray_controller {
            ctrl.shutdown();
        }
        cx.quit();
    }

    fn sync_tray_metrics(&mut self, cx: &mut App) {
        let snap = &self.snapshot;
        let p = self.palette();
        let cpu_pct = snap.cpu_total_percent;
        let mem_pct = snap.memory.usage_percent();
        let gpu_pct = snap
            .sensors
            .gpu_util_percent
            .map(|v| v as f32)
            .or_else(|| snap.gpus.first().map(|g| g.vram_usage_percent()));

        let cpu_series: Vec<f32> = snap
            .history
            .cpu_percent
            .iter()
            .rev()
            .take(40)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let mem_series: Vec<f32> = snap
            .history
            .memory_percent
            .iter()
            .rev()
            .take(40)
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let gpu_series: Vec<f32> = if snap.history.gpu_util_percent.is_empty() {
            snap.history
                .gpu_vram_percent
                .iter()
                .rev()
                .take(40)
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        } else {
            snap.history
                .gpu_util_percent
                .iter()
                .rev()
                .take(40)
                .copied()
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect()
        };
        let net_rates: Vec<f64> = snap
            .history
            .net_rx_bytes_per_sec
            .iter()
            .zip(snap.history.net_tx_bytes_per_sec.iter())
            .rev()
            .take(40)
            .map(|(r, t)| r + t)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let (net_series, _) = crate::charts::normalize_rates(&net_rates, 32.0 * 1024.0);

        let mut procs: Vec<&monitor_core::ProcessEntry> = snap
            .processes
            .iter()
            .filter(|pr| !pr.name.eq_ignore_ascii_case("System Idle Process"))
            .collect();
        procs.sort_by(|a, b| b.cpu_percent.total_cmp(&a.cpu_percent));
        let top_processes: Vec<(String, f32)> = procs
            .into_iter()
            .take(3)
            .map(|pr| (pr.label().to_string(), pr.cpu_percent))
            .collect();

        if let Ok(mut guard) = self.tray_state.lock() {
            *guard = TraySharedState {
                cpu_pct,
                cpu_temp_c: snap.sensors.cpu_temp_c,
                mem_pct,
                mem_used_bytes: snap.memory.used_bytes,
                mem_total_bytes: snap.memory.total_bytes,
                gpu_pct,
                gpu_temp_c: snap.sensors.gpu_temp_c,
                net_rx_bps: snap.total_rx_bytes_per_sec,
                net_tx_bps: snap.total_tx_bytes_per_sec,
                disk_io_bps: snap.total_disk_io_bytes_per_sec,
                taskbar_style: self.settings.taskbar_monitor_style.clone(),
                warn_cpu: self.settings.threshold_cpu_warn as f32,
                crit_cpu: self.settings.threshold_cpu_crit as f32,
                warn_mem: self.settings.threshold_mem_warn as f32,
                crit_mem: self.settings.threshold_mem_crit as f32,
                warn_gpu: self.settings.threshold_gpu_warn as f32,
                crit_gpu: self.settings.threshold_gpu_crit as f32,
                cpu_series,
                mem_series,
                gpu_series,
                net_series,
                top_processes,
                paused: self.paused,
                palette: p,
            };
        }

        if let Some(ref ctrl) = self.tray_controller {
            ctrl.update_metrics(
                cpu_pct,
                mem_pct,
                gpu_pct,
                self.settings.tray_show_icon,
                self.settings.tray_hover_card,
            );
        }

        if let Some((handle, ref entity)) = self.tray_hover_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                entity.update(cx, |_, cx| cx.notify());
            } else {
                self.tray_hover_win = None;
            }
        }
        if let Some((handle, ref entity)) = self.tray_quick_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                entity.update(cx, |_, cx| cx.notify());
            } else {
                self.tray_quick_win = None;
            }
        }
        if let Some((handle, ref entity)) = self.desktop_hud_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                entity.update(cx, |_, cx| cx.notify());
            } else {
                self.desktop_hud_win = None;
            }
        }
        if let Some((handle, ref entity)) = self.taskbar_bar_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                entity.update(cx, |_, cx| cx.notify());
            } else {
                self.taskbar_bar_win = None;
            }
        }
    }

    fn close_desktop_hud(&mut self, cx: &mut App) {
        if let Some((handle, _)) = self.desktop_hud_win.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    fn close_taskbar_bar(&mut self, cx: &mut App) {
        if let Some((handle, _)) = self.taskbar_bar_win.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    fn schedule_secondary_windows_sync(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(20))
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_desktop_hud_window_now(cx);
                view.apply_taskbar_bar_window_now(cx);
            });
        })
        .detach();
    }

    pub(crate) fn sync_desktop_hud_window(&mut self, cx: &mut Context<Self>) {
        self.schedule_secondary_windows_sync(cx);
    }

    pub(crate) fn sync_taskbar_bar_window(&mut self, cx: &mut Context<Self>) {
        self.schedule_secondary_windows_sync(cx);
    }

    fn apply_desktop_hud_window_now(&mut self, cx: &mut Context<Self>) {
        if !self.settings.desktop_widget_enabled {
            self.close_desktop_hud(cx);
            cx.notify();
            return;
        }
        if let Some((handle, ref entity)) = self.desktop_hud_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                set_window_topmost_by_title(
                    "TaskPulse HUD",
                    self.settings.desktop_widget_always_on_top,
                );
                entity.update(cx, |_, cx| cx.notify());
                return;
            } else {
                self.desktop_hud_win = None;
            }
        }

        let work = primary_work_area();
        let w = 286.0;
        let h = 176.0;
        let x = (work.right - w - 18.0).max(work.left + 12.0);
        let y = (work.top + 18.0).max(work.top + 12.0);
        let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let shared = Arc::clone(&self.tray_state);
        let main_weak = cx.entity().downgrade();
        let topmost = self.settings.desktop_widget_always_on_top;
        let is_dark = self.is_dark;
        let backdrop_appearance = self.backdrop_mode.to_window_appearance();
        let dwm_kind = self.backdrop_mode.to_dwm_kind();

        if let Ok(win_handle) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(w), px(h))),
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                titlebar: Some(TitlebarOptions {
                    title: Some("TaskPulse HUD".into()),
                    appears_transparent: true,
                    ..TitlebarOptions::default()
                }),
                is_movable: true,
                is_resizable: false,
                is_minimizable: false,
                window_background: backdrop_appearance,
                ..WindowOptions::default()
            },
            |_, cx| {
                cx.new(|_| DesktopHudView {
                    shared,
                    main_weak,
                })
            },
        )
            && let Ok(entity) = win_handle.entity(cx)
        {
            self.desktop_hud_win = Some((win_handle.into(), entity));
            sync_window_dwm_backdrop("TaskPulse HUD", is_dark, dwm_kind);
            set_window_topmost_by_title("TaskPulse HUD", topmost);
        }
    }

    fn apply_taskbar_bar_window_now(&mut self, cx: &mut Context<Self>) {
        if !self.settings.taskbar_monitor_enabled {
            self.close_taskbar_bar(cx);
            cx.notify();
            return;
        }
        if let Some((handle, ref entity)) = self.taskbar_bar_win {
            if handle.update(cx, |_, _, _| {}).is_ok() {
                set_window_topmost_by_title("TaskPulse Bar", true);
                entity.update(cx, |_, cx| cx.notify());
                return;
            } else {
                self.taskbar_bar_win = None;
            }
        }

        let work = primary_work_area();
        let (w, h) = if self.settings.taskbar_monitor_style == "curves_2row" {
            (368.0, 44.0)
        } else {
            (344.0, 36.0)
        };
        let x = (work.right - w - 22.0).max(work.left + 12.0);
        let y = (work.bottom - h - 10.0).max(work.top + 12.0);
        let bounds = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let shared = Arc::clone(&self.tray_state);
        let main_weak = cx.entity().downgrade();
        let is_dark = self.is_dark;
        let backdrop_appearance = self.backdrop_mode.to_window_appearance();
        let dwm_kind = self.backdrop_mode.to_dwm_kind();

        if let Ok(win_handle) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(w), px(h))),
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                titlebar: Some(TitlebarOptions {
                    title: Some("TaskPulse Bar".into()),
                    appears_transparent: true,
                    ..TitlebarOptions::default()
                }),
                is_movable: true,
                is_resizable: false,
                is_minimizable: false,
                window_background: backdrop_appearance,
                ..WindowOptions::default()
            },
            |_, cx| {
                cx.new(|_| TaskbarMiniBarView {
                    shared,
                    main_weak,
                })
            },
        )
            && let Ok(entity) = win_handle.entity(cx)
        {
            self.taskbar_bar_win = Some((win_handle.into(), entity));
            sync_window_dwm_backdrop("TaskPulse Bar", is_dark, dwm_kind);
            set_window_topmost_by_title("TaskPulse Bar", true);
        }
    }

    pub(crate) fn toggle_desktop_hud(&mut self, cx: &mut Context<Self>) {
        self.settings.desktop_widget_enabled = !self.settings.desktop_widget_enabled;
        self.persist_settings();
        self.sync_tray_metrics(cx);
        self.sync_desktop_hud_window(cx);
        cx.notify();
    }

    pub(crate) fn disable_desktop_hud(&mut self, cx: &mut Context<Self>) {
        self.settings.desktop_widget_enabled = false;
        self.persist_settings();
        self.schedule_secondary_windows_sync(cx);
        cx.notify();
    }

    pub(crate) fn toggle_taskbar_bar(&mut self, cx: &mut Context<Self>) {
        self.settings.taskbar_monitor_enabled = !self.settings.taskbar_monitor_enabled;
        self.persist_settings();
        self.sync_tray_metrics(cx);
        self.schedule_secondary_windows_sync(cx);
        cx.notify();
    }

    pub(crate) fn disable_taskbar_bar(&mut self, cx: &mut Context<Self>) {
        self.settings.taskbar_monitor_enabled = false;
        self.persist_settings();
        self.schedule_secondary_windows_sync(cx);
        cx.notify();
    }

    pub(crate) fn set_glass_opacity(&mut self, opacity: u8, cx: &mut Context<Self>) {
        self.glass_opacity = opacity.clamp(15, 100);
        self.persist_settings();
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    pub(crate) fn cycle_glass_opacity(&mut self, cx: &mut Context<Self>) {
        let next = match self.glass_opacity {
            0..=30 => 45,
            31..=55 => 65,
            56..=75 => 85,
            76..=92 => 100,
            _ => 25,
        };
        self.set_glass_opacity(next, cx);
    }

    pub(crate) fn set_glass_theme(&mut self, theme: GlassTheme, cx: &mut Context<Self>) {
        self.glass_theme = theme;
        self.persist_settings();
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn set_process_view_mode(&mut self, mode: ProcessViewMode, cx: &mut Context<Self>) {
        self.process_view_mode = mode;
        self.grouped_view = mode == ProcessViewMode::Grouped;
        self.persist_settings();
        self.rebuild_display_rows();
        cx.notify();
    }

    pub(crate) fn toggle_tree_node(&mut self, pid: u32, cx: &mut Context<Self>) {
        if !self.collapsed_tree_pids.remove(&pid) {
            self.collapsed_tree_pids.insert(pid);
        }
        self.rebuild_display_rows();
        cx.notify();
    }

    pub(crate) fn apply_power_plan(&mut self, plan: PowerPlanPreset, cx: &mut Context<Self>) {
        match set_active_power_plan(plan) {
            Ok(()) => {
                self.active_power_plan = plan;
                self.action_feedback = Some((true, format!("Plan de energía cambiado a {}.", plan.label())));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn run_ram_trim(&mut self, cx: &mut Context<Self>) {
        match trim_process_working_sets() {
            Ok((count, reclaimed)) => {
                self.action_feedback = Some((
                    true,
                    format!(
                        "RAM optimizada: {count} procesos ajustados (≈ {} recuperados).",
                        format_bytes(reclaimed)
                    ),
                ));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn export_diagnostics(&mut self, as_csv: bool, cx: &mut Context<Self>) {
        match export_diagnostics_report(&self.snapshot, as_csv) {
            Ok(path) => {
                let _ = reveal_in_explorer(&path.to_string_lossy());
                self.action_feedback = Some((
                    true,
                    format!("Reporte guardado en {}", path.display()),
                ));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn set_pid_affinity(&mut self, pid: u32, mask: usize, cx: &mut Context<Self>) {
        match set_process_affinity(pid, mask) {
            Ok(()) => {
                if let Some(exe) = self
                    .snapshot
                    .processes
                    .iter()
                    .find(|p| p.pid == pid)
                    .and_then(|p| p.exe_path.clone())
                    .or(None)
                {
                    self.selected_proc_details = Some((
                        pid,
                        inspect_process_details(pid, Some(exe.as_str()), &self.snapshot.processes),
                    ));
                } else {
                    self.selected_proc_details = Some((
                        pid,
                        inspect_process_details(pid, None, &self.snapshot.processes),
                    ));
                }
                self.action_feedback = Some((true, format!("Afinidad de CPU actualizada (PID {pid}).")));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    fn evaluate_thresholds(&mut self) {
        if !self.settings.heat_highlighting_enabled {
            self.active_alert = None;
            self.threshold_streak_secs = 0;
            return;
        }
        if let Some(until) = self.alert_dismissed_until
            && Instant::now() < until
        {
            return;
        }

        let snap = &self.snapshot;
        let cpu = snap.cpu_total_percent;
        let mem = snap.memory.usage_percent();
        let cpu_temp = snap.sensors.cpu_temp_c;
        let gpu_temp = snap.sensors.gpu_temp_c;

        let mut breach: Option<(bool, String)> = None;
        if cpu >= self.settings.threshold_cpu_crit as f32 {
            breach = Some((true, format!("CPU crítica: {cpu:.0}% (umbral {}%)", self.settings.threshold_cpu_crit)));
        } else if mem >= self.settings.threshold_mem_crit as f32 {
            breach = Some((true, format!("Memoria crítica: {mem:.0}% (umbral {}%)", self.settings.threshold_mem_crit)));
        } else if let Some(t) = cpu_temp
            && t >= self.settings.threshold_cpu_temp_crit as f32
        {
            breach = Some((true, format!("Temperatura CPU crítica: {t:.0}°C")));
        } else if let Some(t) = gpu_temp
            && t >= self.settings.threshold_gpu_temp_crit as f32
        {
            breach = Some((true, format!("Temperatura GPU crítica: {t:.0}°C")));
        } else if cpu >= self.settings.threshold_cpu_warn as f32 {
            breach = Some((false, format!("Uso alto de CPU: {cpu:.0}%")));
        } else if mem >= self.settings.threshold_mem_warn as f32 {
            breach = Some((false, format!("Uso alto de memoria: {mem:.0}%")));
        } else if let Some(t) = cpu_temp
            && t >= self.settings.threshold_cpu_temp_warn as f32
        {
            breach = Some((false, format!("Temperatura CPU elevada: {t:.0}°C")));
        } else if let Some(t) = gpu_temp
            && t >= self.settings.threshold_gpu_temp_warn as f32
        {
            breach = Some((false, format!("Temperatura GPU elevada: {t:.0}°C")));
        }

        if let Some((is_crit, msg)) = breach {
            self.threshold_streak_secs = self.threshold_streak_secs.saturating_add(1);
            if self.threshold_streak_secs >= self.settings.threshold_duration_secs {
                self.active_alert = Some((is_crit, msg));
            }
        } else {
            self.threshold_streak_secs = 0;
            self.active_alert = None;
        }
    }

    pub(crate) fn dismiss_alert(&mut self, cx: &mut Context<Self>) {
        self.active_alert = None;
        self.alert_dismissed_until = Some(Instant::now() + Duration::from_secs(60));
        cx.notify();
    }

    fn close_tray_hover(&mut self, cx: &mut App) {
        if let Some((handle, _)) = self.tray_hover_win.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    fn close_tray_quick(&mut self, cx: &mut App) {
        if let Some((handle, _)) = self.tray_quick_win.take() {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }

    fn open_tray_hover(&mut self, x: f32, work: TrayWorkArea, cx: &mut App) {
        if !self.settings.tray_show_icon
            || !self.settings.tray_hover_card
            || self.tray_quick_win.is_some()
        {
            return;
        }
        self.close_tray_hover(cx);
        let shared = Arc::clone(&self.tray_state);
        let bounds = popup_bounds_above_taskbar(x, work, 264.0, 198.0);
        if let Ok((handle, entity)) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(264.), px(198.))),
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                window_background: WindowBackgroundAppearance::Opaque,
                ..WindowOptions::default()
            },
            cx,
            |_, cx| cx.new(|_| TrayHoverView { shared }),
        ) {
            self.tray_hover_win = Some((handle, entity));
        }
    }

    fn open_tray_quick(&mut self, x: f32, work: TrayWorkArea, cx: &mut Context<Self>) {
        self.close_tray_hover(cx);
        if self.tray_quick_win.is_some() {
            self.close_tray_quick(cx);
            return;
        }
        let shared = Arc::clone(&self.tray_state);
        let main_weak = cx.entity().downgrade();
        let bounds = popup_bounds_above_taskbar(x, work, 356.0, 468.0);
        if let Ok((handle, entity)) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(356.), px(468.))),
                focus: true,
                show: true,
                kind: WindowKind::PopUp,
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                window_background: WindowBackgroundAppearance::Opaque,
                ..WindowOptions::default()
            },
            cx,
            |window, cx| cx.new(|cx| TrayQuickPanelView::new(shared, main_weak, window, cx)),
        ) {
            self.tray_quick_win = Some((handle, entity));
        }
    }

    fn handle_tray_events(&mut self, events: Vec<TrayEvent>, cx: &mut Context<Self>) {
        for ev in events {
            match ev {
                TrayEvent::LeftClick => {
                    self.close_tray_hover(cx);
                    self.close_tray_quick(cx);
                    self.apply_tray_reopen_tab(cx);
                    toggle_main_window(self.settings.tray_keep_on_close);
                }
                TrayEvent::HoverEnter { x, y: _, work } => {
                    self.open_tray_hover(x, work, cx);
                }
                TrayEvent::HoverLeave => {
                    self.close_tray_hover(cx);
                }
                TrayEvent::RightClick { x, y: _, work } => {
                    self.close_tray_hover(cx);
                    match self.settings.tray_right_click_mode.as_str() {
                        "open" => {
                            show_main_window();
                            self.apply_tray_reopen_tab(cx);
                        }
                        "pause" => self.toggle_pause(cx),
                        "settings" => {
                            show_main_window();
                            self.set_tab(MonitorTab::Settings, cx);
                        }
                        "exit" => self.quit_app(cx),
                        _ => self.open_tray_quick(x, work, cx),
                    }
                }
            }
        }
    }

    pub(crate) fn apply_tray_reopen_tab(&mut self, cx: &mut Context<Self>) {
        match self.settings.tray_reopen_mode.as_str() {
            "processes" => self.set_tab(MonitorTab::Processes, cx),
            "performance" => self.set_tab(MonitorTab::Performance, cx),
            _ => {}
        }
    }

    pub(crate) fn set_tab(&mut self, tab: MonitorTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        self.context_menu = None;
        self.service_context_menu = None;
        match tab {
            MonitorTab::Connections => self.refresh_connections(cx),
            MonitorTab::Services => self.refresh_services(cx),
            MonitorTab::Startup => self.refresh_startup(cx),
            _ => cx.notify(),
        }
    }

    pub(crate) fn open_perf_section(&mut self, section: PerfSection, cx: &mut Context<Self>) {
        self.perf_section = section;
        self.active_tab = MonitorTab::Performance;
        cx.notify();
    }

    pub(crate) fn set_perf_section(&mut self, section: PerfSection, cx: &mut Context<Self>) {
        self.perf_section = section;
        if section == PerfSection::Network {
            self.perf_detail_view = false;
        }
        cx.notify();
    }

    pub(crate) fn set_active_only(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.active_only = enabled;
        self.rebuild_filtered_processes();
        cx.notify();
    }

    pub(crate) fn toggle_active_only(&mut self, cx: &mut Context<Self>) {
        self.set_active_only(!self.active_only, cx);
    }

    pub(crate) fn toggle_grouped_view(&mut self, cx: &mut Context<Self>) {
        self.grouped_view = !self.grouped_view;
        self.rebuild_display_rows();
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn toggle_pc_panel(&mut self, cx: &mut Context<Self>) {
        self.show_pc_panel = !self.show_pc_panel;
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn toggle_group_expanded(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.expanded_groups.remove(&key) {
            self.expanded_groups.insert(key);
        }
        self.rebuild_display_rows();
        cx.notify();
    }

    pub(crate) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selected_pid = None;
        self.selected_proc_cpu_history.clear();
        self.selected_proc_details = None;
        self.action_feedback = None;
        cx.notify();
    }

    pub(crate) fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        self.paused = !self.paused;
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    fn schedule_dwm_sync(&self, cx: &mut Context<Self>) {
        let dark = self.is_dark;
        let appearance = self.backdrop_mode.to_window_appearance();
        let kind = self.backdrop_mode.to_dwm_kind();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let _ = this.update(cx, |view, cx| {
                if let Some((handle, ref entity)) = view.desktop_hud_win
                    && handle
                        .update(cx, |_, w, _| {
                            w.set_background_appearance(appearance);
                        })
                        .is_ok()
                {
                    entity.update(cx, |_, cx| cx.notify());
                }
                if let Some((handle, ref entity)) = view.taskbar_bar_win
                    && handle
                        .update(cx, |_, w, _| {
                            w.set_background_appearance(appearance);
                        })
                        .is_ok()
                {
                    entity.update(cx, |_, cx| cx.notify());
                }
            });
            sync_window_dwm_backdrop("TaskPulse", dark, kind);
            sync_window_dwm_backdrop("TaskPulse HUD", dark, kind);
            sync_window_dwm_backdrop("TaskPulse Bar", dark, kind);
        })
        .detach();
    }

    pub(crate) fn set_dark_mode(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_dark = dark;
        apply_root_theme_transparency(dark, self.backdrop_mode, Some(window), cx);
        window.set_background_appearance(self.backdrop_mode.to_window_appearance());
        sync_window_dwm_backdrop("TaskPulse", dark, self.backdrop_mode.to_dwm_kind());
        self.schedule_dwm_sync(cx);
        self.persist_settings();
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    pub(crate) fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_dark_mode(!self.is_dark, window, cx);
    }

    pub(crate) fn set_backdrop(
        &mut self,
        backdrop: BackdropMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.backdrop_mode = backdrop;
        apply_root_theme_transparency(self.is_dark, backdrop, Some(window), cx);
        window.set_background_appearance(backdrop.to_window_appearance());
        sync_window_dwm_backdrop("TaskPulse", self.is_dark, backdrop.to_dwm_kind());
        self.schedule_dwm_sync(cx);
        self.persist_settings();
        self.sync_tray_metrics(cx);
        cx.notify();
    }

    pub(crate) fn cycle_backdrop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_backdrop(self.backdrop_mode.next(), window, cx);
    }

    pub(crate) fn set_accent(&mut self, accent: AccentPreset, cx: &mut Context<Self>) {
        self.accent = accent;
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn set_sample_interval(&mut self, ms: u64, cx: &mut Context<Self>) {
        self.settings.sample_interval_ms = ms;
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn toggle_sort(&mut self, col: SortColumn, cx: &mut Context<Self>) {
        if self.sort_by == col {
            self.sort_order = self.sort_order.toggle();
        } else {
            self.sort_by = col;
            self.sort_order = match col {
                SortColumn::Name | SortColumn::Pid | SortColumn::Status | SortColumn::Signature => {
                    SortOrder::Ascending
                }
                SortColumn::Cpu | SortColumn::Memory | SortColumn::Disk | SortColumn::DiskRead | SortColumn::DiskWrite => {
                    SortOrder::Descending
                }
            };
        }
        self.rebuild_filtered_processes_inner(true);
        cx.notify();
    }

    pub(crate) fn toggle_service_sort(&mut self, col: ServiceSortColumn, cx: &mut Context<Self>) {
        if self.service_sort_by == col {
            self.service_sort_order = self.service_sort_order.toggle();
        } else {
            self.service_sort_by = col;
            self.service_sort_order = SortOrder::Ascending;
        }
        self.rebuild_filtered_services();
        cx.notify();
    }

    pub(crate) fn toggle_startup_sort(&mut self, col: StartupSortColumn, cx: &mut Context<Self>) {
        if self.startup_sort_by == col {
            self.startup_sort_order = self.startup_sort_order.toggle();
        } else {
            self.startup_sort_by = col;
            self.startup_sort_order = match col {
                StartupSortColumn::Enabled => SortOrder::Descending,
                _ => SortOrder::Ascending,
            };
        }
        self.rebuild_filtered_startup();
        cx.notify();
    }

    pub(crate) fn toggle_connection_sort(
        &mut self,
        col: ConnectionSortColumn,
        cx: &mut Context<Self>,
    ) {
        if self.conn_sort_by == col {
            self.conn_sort_order = self.conn_sort_order.toggle();
        } else {
            self.conn_sort_by = col;
            self.conn_sort_order = SortOrder::Ascending;
        }
        self.rebuild_filtered_connections();
        cx.notify();
    }

    pub(crate) fn toggle_history_sort(&mut self, col: HistorySortColumn, cx: &mut Context<Self>) {
        let default_col = match self.history_metric {
            HistoryMetric::Memory => HistorySortColumn::Memory,
            HistoryMetric::Disk => HistorySortColumn::Disk,
            _ => HistorySortColumn::Cpu,
        };
        let (cur_col, cur_order) = self.history_sort.unwrap_or((default_col, SortOrder::Descending));
        if cur_col == col {
            self.history_sort = Some((col, cur_order.toggle()));
        } else {
            let next_order = match col {
                HistorySortColumn::Name | HistorySortColumn::Status => SortOrder::Ascending,
                HistorySortColumn::Cpu | HistorySortColumn::Memory | HistorySortColumn::Disk => {
                    SortOrder::Descending
                }
            };
            self.history_sort = Some((col, next_order));
        }
        cx.notify();
    }

    pub(crate) fn select_process(&mut self, pid: u32, cx: &mut Context<Self>) {
        if self.selected_pid != Some(pid) {
            self.selected_pid = Some(pid);
            self.selected_proc_cpu_history.clear();
            if let Some(proc_entry) = self.snapshot.processes.iter().find(|p| p.pid == pid) {
                self.selected_proc_cpu_history
                    .push_back(proc_entry.cpu_percent);
                let exe = proc_entry.exe_path.clone();
                self.selected_proc_details = Some((
                    pid,
                    inspect_process_details(pid, exe.as_deref(), &self.snapshot.processes),
                ));
            } else {
                self.selected_proc_details = None;
            }
        } else if self.selected_proc_details.as_ref().is_none_or(|(p, _)| *p != pid) {
            let exe = self
                .snapshot
                .processes
                .iter()
                .find(|p| p.pid == pid)
                .and_then(|p| p.exe_path.as_deref());
            self.selected_proc_details = Some((
                pid,
                inspect_process_details(pid, exe, &self.snapshot.processes),
            ));
        }
        let names = build_process_name_map(&self.snapshot.processes);
        self.selected_proc_connections = list_connections(&names)
            .into_iter()
            .filter(|c| c.pid == pid)
            .collect();
        self.show_pc_panel = true;
        cx.notify();
    }

    pub(crate) fn jump_to_process_details(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.active_tab = MonitorTab::Processes;
        self.show_pc_panel = true;
        self.context_menu = None;
        self.select_process(pid, cx);
    }

    pub(crate) fn open_context_menu(&mut self, menu: ProcessContextMenu, cx: &mut Context<Self>) {
        self.service_context_menu = None;
        self.context_menu = Some(menu);
        cx.notify();
    }

    pub(crate) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    pub(crate) fn open_service_context_menu(
        &mut self,
        menu: ServiceContextMenu,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.service_context_menu = Some(menu);
        cx.notify();
    }

    pub(crate) fn close_service_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.service_context_menu.is_some() {
            self.service_context_menu = None;
            cx.notify();
        }
    }

    fn process_name_for_pid(&self, pid: u32) -> String {
        self.snapshot
            .processes
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| p.name.clone())
            .or_else(|| {
                self.file_lockers
                    .iter()
                    .find(|l| l.pid == pid)
                    .map(|l| l.app_name.clone())
            })
            .unwrap_or_else(|| format!("PID {pid}"))
    }

    pub(crate) fn request_terminate_pid(
        &mut self,
        pid: u32,
        rescan_locks: bool,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        if self.settings.confirm_end_task {
            let name = self.process_name_for_pid(pid);
            self.pending_kill = Some(PendingKillAction::Single {
                pid,
                name,
                rescan_locks,
            });
            cx.notify();
        } else {
            self.terminate_pid(pid, cx);
            if rescan_locks {
                self.scan_file_locks(cx);
            }
        }
    }

    pub(crate) fn request_terminate_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(pid) = self.selected_pid {
            self.request_terminate_pid(pid, false, cx);
        }
    }

    pub(crate) fn request_kill_process_tree(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.context_menu = None;
        if self.settings.confirm_end_task {
            let name = self.process_name_for_pid(pid);
            self.pending_kill = Some(PendingKillAction::Tree { pid, name });
            cx.notify();
        } else {
            self.kill_process_tree(pid, cx);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn request_kill_group_processes(
        &mut self,
        pids: Vec<u32>,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        if self.settings.confirm_end_task {
            self.pending_kill = Some(PendingKillAction::Group { name, pids });
            cx.notify();
        } else {
            self.kill_group_processes(pids, name, cx);
        }
    }

    pub(crate) fn cancel_pending_kill(&mut self, cx: &mut Context<Self>) {
        self.pending_kill = None;
        cx.notify();
    }

    pub(crate) fn confirm_pending_kill(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.pending_kill.take() else {
            return;
        };
        match action {
            PendingKillAction::Single {
                pid, rescan_locks, ..
            } => {
                self.terminate_pid(pid, cx);
                if rescan_locks {
                    self.scan_file_locks(cx);
                }
            }
            PendingKillAction::Tree { pid, .. } => {
                self.kill_process_tree(pid, cx);
            }
            PendingKillAction::Group { name, pids } => {
                self.kill_group_processes(pids, name, cx);
            }
        }
    }

    pub(crate) fn kill_process_tree(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.context_menu = None;
        match terminate_process_tree(pid, &self.snapshot.processes) {
            Ok(count) => {
                self.action_feedback = Some((
                    true,
                    format!("Árbol del PID {pid} finalizado ({count} proceso(s))."),
                ));
                if self.selected_pid == Some(pid) {
                    self.selected_pid = None;
                    self.selected_proc_cpu_history.clear();
                    self.selected_proc_details = None;
                }
                self.sample_now(cx);
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn kill_group_processes(
        &mut self,
        pids: Vec<u32>,
        name: String,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        match terminate_pids(&pids) {
            Ok(count) => {
                self.action_feedback = Some((
                    true,
                    format!("Se finalizaron {count} proceso(s) de '{name}'."),
                ));
                if let Some(sel) = self.selected_pid
                    && pids.contains(&sel)
                {
                    self.selected_pid = None;
                    self.selected_proc_cpu_history.clear();
                    self.selected_proc_details = None;
                }
                self.sample_now(cx);
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn toggle_suspend_process(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.context_menu = None;
        let next_suspend = !self.suspended_pids.contains(&pid);
        match set_process_suspended(pid, next_suspend) {
            Ok(()) => {
                if next_suspend {
                    self.suspended_pids.insert(pid);
                } else {
                    self.suspended_pids.remove(&pid);
                }
                self.action_feedback = Some((
                    true,
                    format!(
                        "PID {pid} {} correctamente.",
                        if next_suspend { "suspendido" } else { "reanudado" }
                    ),
                ));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_efficiency_mode(&mut self, pid: u32, cx: &mut Context<Self>) {
        self.context_menu = None;
        let next_eff = !self.efficiency_pids.contains(&pid);
        match set_efficiency_mode(pid, next_eff) {
            Ok(()) => {
                if next_eff {
                    self.efficiency_pids.insert(pid);
                } else {
                    self.efficiency_pids.remove(&pid);
                }
                if self.selected_pid == Some(pid) {
                    let exe = self
                        .snapshot
                        .processes
                        .iter()
                        .find(|p| p.pid == pid)
                        .and_then(|p| p.exe_path.as_deref());
                    self.selected_proc_details = Some((
                        pid,
                        inspect_process_details(pid, exe, &self.snapshot.processes),
                    ));
                }
                self.action_feedback = Some((
                    true,
                    format!(
                        "Modo de eficiencia {} para PID {pid}.",
                        if next_eff { "activado" } else { "desactivado" }
                    ),
                ));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn set_pid_priority(
        &mut self,
        pid: u32,
        priority: ProcessPriority,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        match set_process_priority(pid, priority) {
            Ok(()) => {
                if self.selected_pid == Some(pid) {
                    let exe = self
                        .snapshot
                        .processes
                        .iter()
                        .find(|p| p.pid == pid)
                        .and_then(|p| p.exe_path.as_deref());
                    self.selected_proc_details = Some((
                        pid,
                        inspect_process_details(pid, exe, &self.snapshot.processes),
                    ));
                }
                self.action_feedback = Some((
                    true,
                    format!("Prioridad del PID {pid} cambiada a '{}'.", priority.label()),
                ));
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn toggle_starred_process(&mut self, name: String, cx: &mut Context<Self>) {
        self.context_menu = None;
        let key = name.to_ascii_lowercase();
        let added = if self.starred_processes.remove(&key) {
            false
        } else {
            self.starred_processes.insert(key);
            true
        };
        self.persist_settings();
        self.action_feedback = Some((
            true,
            if added {
                format!("'{name}' añadido a destacados.")
            } else {
                format!("'{name}' quitado de destacados.")
            },
        ));
        cx.notify();
    }

    pub(crate) fn copy_to_clipboard(
        &mut self,
        text: String,
        feedback: String,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.action_feedback = Some((true, feedback));
        cx.notify();
    }

    pub(crate) fn toggle_history_overlay(&mut self, metric: HistoryMetric, cx: &mut Context<Self>) {
        if self.history_metric == metric {
            return;
        }
        if self.history_overlay == Some(metric) {
            self.history_overlay = None;
        } else {
            self.history_overlay = Some(metric);
        }
        cx.notify();
    }

    pub(crate) fn selected_process(&self) -> Option<&ProcessEntry> {
        let pid = self.selected_pid?;
        self.filtered_processes
            .iter()
            .find(|p| p.pid == pid)
            .or_else(|| self.snapshot.processes.iter().find(|p| p.pid == pid))
    }

    pub(crate) fn reveal_selected_in_explorer(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected_process().and_then(|p| p.exe_path.clone()) else {
            self.action_feedback = Some((
                false,
                "Este proceso no expone una ruta de ejecutable accesible.".to_string(),
            ));
            cx.notify();
            return;
        };

        if let Err(err) = reveal_in_explorer(&path) {
            self.action_feedback = Some((false, err.to_string()));
            cx.notify();
        }
    }

    pub(crate) fn terminate_pid(&mut self, pid: u32, cx: &mut Context<Self>) {
        match terminate_process(pid) {
            Ok(()) => {
                self.action_feedback =
                    Some((true, format!("Proceso {pid} finalizado correctamente.")));
                if self.selected_pid == Some(pid) {
                    self.selected_pid = None;
                    self.selected_proc_cpu_history.clear();
                }
                self.sample_now(cx);
            }
            Err(err) => {
                self.action_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn refresh_connections(&mut self, cx: &mut Context<Self>) {
        let names = build_process_name_map(&self.snapshot.processes);
        self.connections = list_connections(&names);
        self.rebuild_filtered_connections();
        cx.notify();
    }

    pub(crate) fn refresh_services(&mut self, cx: &mut Context<Self>) {
        self.services = list_services();
        self.rebuild_filtered_services();
        cx.notify();
    }

    pub(crate) fn select_service(&mut self, name: String, cx: &mut Context<Self>) {
        self.selected_service = Some(name);
        self.service_feedback = None;
        cx.notify();
    }

    pub(crate) fn control_selected_service(&mut self, op: &str, cx: &mut Context<Self>) {
        let Some(name) = self.selected_service.clone() else {
            return;
        };
        self.control_named_service(name, op, cx);
    }

    pub(crate) fn control_named_service(
        &mut self,
        name: String,
        op: &str,
        cx: &mut Context<Self>,
    ) {
        self.service_context_menu = None;
        let res = match op {
            "start" => start_service(&name),
            "stop" => stop_service(&name),
            _ => restart_service(&name),
        };
        match res {
            Ok(()) => {
                self.service_feedback = Some((true, format!("Servicio '{name}' actualizado.")));
                self.refresh_services(cx);
            }
            Err(err) => {
                self.service_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn change_service_start_mode(
        &mut self,
        name: String,
        mode: ServiceStartMode,
        cx: &mut Context<Self>,
    ) {
        self.service_context_menu = None;
        match set_service_start_mode(&name, mode) {
            Ok(()) => {
                self.service_feedback = Some((
                    true,
                    format!("Tipo de inicio de '{name}' cambiado a '{}'.", mode.label()),
                ));
                self.refresh_services(cx);
            }
            Err(err) => {
                self.service_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn remove_service(&mut self, name: String, cx: &mut Context<Self>) {
        self.service_context_menu = None;
        match delete_service(&name) {
            Ok(()) => {
                if self.selected_service.as_deref() == Some(name.as_str()) {
                    self.selected_service = None;
                }
                self.service_feedback =
                    Some((true, format!("Servicio '{name}' marcado para eliminación.")));
                self.refresh_services(cx);
            }
            Err(err) => {
                self.service_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
    }

    pub(crate) fn toggle_pin_service(&mut self, name: String, cx: &mut Context<Self>) {
        self.service_context_menu = None;
        let key = name.to_ascii_lowercase();
        if let Some(pos) = self.settings.pinned_services.iter().position(|s| s == &key) {
            self.settings.pinned_services.remove(pos);
            self.service_feedback = Some((true, format!("'{name}' desanclado.")));
        } else {
            self.settings.pinned_services.push(key);
            self.service_feedback = Some((true, format!("'{name}' anclado arriba.")));
        }
        self.persist_settings();
        self.rebuild_filtered_services();
        cx.notify();
    }

    pub(crate) fn begin_edit_service_note(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.service_context_menu = None;
        let existing = self
            .settings
            .service_notes
            .get(&name.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default();
        self.service_note_input.update(cx, |state, cx| {
            state.set_value(existing, window, cx);
        });
        self.editing_service_note = Some(name);
        cx.notify();
    }

    pub(crate) fn save_service_note(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.editing_service_note.take() else {
            return;
        };
        let note = self.service_note_input.read(cx).value().trim().to_string();
        let key = name.to_ascii_lowercase();
        if note.is_empty() {
            self.settings.service_notes.remove(&key);
            self.service_feedback = Some((true, format!("Nota quitada de '{name}'.")));
        } else {
            self.settings.service_notes.insert(key, note);
            self.service_feedback = Some((true, format!("Nota guardada para '{name}'.")));
        }
        self.persist_settings();
        cx.notify();
    }

    pub(crate) fn clear_service_note(&mut self, cx: &mut Context<Self>) {
        if let Some(name) = self.editing_service_note.take() {
            self.settings
                .service_notes
                .remove(&name.to_ascii_lowercase());
            self.persist_settings();
            self.service_feedback = Some((true, format!("Nota eliminada de '{name}'.")));
            cx.notify();
        }
    }

    pub(crate) fn cancel_service_note(&mut self, cx: &mut Context<Self>) {
        self.editing_service_note = None;
        cx.notify();
    }

    pub(crate) fn clear_history_data(&mut self, cx: &mut Context<Self>) {
        if let Ok(mut guard) = self.monitor.lock() {
            guard.clear_history();
        }
        self.snapshot.history.clear();
        self.process_cpu_trends.clear();
        self.selected_proc_cpu_history.clear();
        self.settings_feedback = Some((true, "Historial de sesión reiniciado.".to_string()));
        cx.notify();
    }

    pub(crate) fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        let next = !self.autostart_enabled;
        match set_autostart_enabled(next) {
            Ok(()) => {
                self.autostart_enabled = next;
                self.settings_feedback = Some((
                    true,
                    if next {
                        "TaskPulse agregado al inicio de Windows.".to_string()
                    } else {
                        "TaskPulse quitado del inicio de Windows.".to_string()
                    },
                ));
            }
            Err(err) => {
                self.settings_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn trigger_relaunch_admin(&mut self, cx: &mut Context<Self>) {
        match relaunch_as_admin() {
            Ok(()) => {
                self.settings_feedback = Some((
                    true,
                    "Se abrió una nueva ventana elevada como Administrador.".to_string(),
                ));
            }
            Err(err) => {
                self.settings_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn refresh_permissions_status(&mut self, cx: &mut Context<Self>) {
        self.is_elevated = is_process_elevated();
        self.taskmgr_replaced = is_taskmgr_replaced();
        self.settings_feedback = Some((
            true,
            format!(
                "Estado actualizado: {} · TaskMgr {}.",
                if self.is_elevated {
                    "Administrador"
                } else {
                    "Estándar"
                },
                if self.taskmgr_replaced {
                    "sustituido por TaskPulse"
                } else {
                    "predeterminado de Windows"
                }
            ),
        ));
        cx.notify();
    }

    pub(crate) fn toggle_taskmgr_replacement(&mut self, cx: &mut Context<Self>) {
        let next = !self.taskmgr_replaced;
        match set_taskmgr_replaced(next) {
            Ok(()) => {
                self.taskmgr_replaced = is_taskmgr_replaced();
                self.settings_feedback = Some((
                    true,
                    if self.taskmgr_replaced {
                        "Ctrl+Shift+Esc ahora abrirá TaskPulse.".to_string()
                    } else {
                        "Se restauró el Administrador de tareas de Windows.".to_string()
                    },
                ));
            }
            Err(err) => {
                self.settings_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn set_kernel_sensors_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.kernel_sensors_enabled = enabled;
        self.persist_settings();
        set_pawnio_enabled(enabled);
        if enabled {
            reconnect_pawnio();
            let st = pawnio_status();
            self.snapshot.sensors.pawnio_status = st.clone();
            if st.state == PawnIoState::ModulesMissing {
                self.trigger_download_pawnio_modules(cx);
                return;
            }
            self.settings_feedback = Some((true, "Sensores del kernel (PawnIO) activados.".to_string()));
        } else {
            self.snapshot.sensors.pawnio_status = pawnio_status();
            self.snapshot.sensors.cpu_core_temps_c.clear();
            self.snapshot.sensors.cpu_package_power_watts = None;
            self.snapshot.sensors.cpu_cores_power_watts = None;
            self.snapshot.sensors.cpu_core_voltage_v = None;
            self.snapshot.sensors.pch_temp_c = None;
            self.snapshot.sensors.dram_timings = None;
            self.settings_feedback = Some((true, "Sensores del kernel (PawnIO) desactivados.".to_string()));
        }
        cx.notify();
    }

    pub(crate) fn trigger_reconnect_pawnio(&mut self, cx: &mut Context<Self>) {
        set_pawnio_enabled(self.settings.kernel_sensors_enabled);
        reconnect_pawnio();
        let monitor = Arc::clone(&self.monitor);
        let task = cx.spawn(async move |this, cx| {
            let next_snapshot = cx
                .background_executor()
                .spawn(async move {
                    let mut guard = monitor.lock().unwrap_or_else(|e| e.into_inner());
                    guard.sample()
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                let st = next_snapshot.sensors.pawnio_status.clone();
                view.apply_snapshot(next_snapshot);
                view.settings_feedback = Some(match st.state {
                    PawnIoState::Connected => (
                        true,
                        format!(
                            "PawnIO conectado ({}).",
                            st.active_modules.join(", ")
                        ),
                    ),
                    PawnIoState::ModulesMissing => (
                        false,
                        "Faltan los módulos .bin de PawnIO. Usa «Descargar módulos».".to_string(),
                    ),
                    PawnIoState::AccessDenied => (
                        false,
                        "PawnIO requiere permisos de administrador.".to_string(),
                    ),
                    PawnIoState::DriverNotInstalled => (
                        false,
                        "No se encontró el controlador PawnIO instalado en Windows.".to_string(),
                    ),
                    _ => (true, "Estado de PawnIO actualizado.".to_string()),
                });
                cx.notify();
            });
        });
        self._pawnio_task = Some(task);
        cx.notify();
    }

    pub(crate) fn trigger_download_pawnio_modules(&mut self, cx: &mut Context<Self>) {
        self.snapshot.sensors.pawnio_status.state = PawnIoState::Downloading;
        self.settings_feedback = Some((
            true,
            "Descargando módulos oficiales firmados de PawnIO...".to_string(),
        ));
        let monitor = Arc::clone(&self.monitor);
        let task = cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let dl = download_pawnio_modules();
                    let snap = if dl.is_ok() {
                        let mut guard = monitor.lock().unwrap_or_else(|e| e.into_inner());
                        Some(guard.sample())
                    } else {
                        None
                    };
                    (dl, snap)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res.0 {
                    Ok(count) => {
                        if let Some(snap) = res.1 {
                            view.apply_snapshot(snap);
                        } else {
                            view.snapshot.sensors.pawnio_status = pawnio_status();
                        }
                        view.settings_feedback = Some((
                            true,
                            format!("Se instalaron {count} módulos oficiales de PawnIO correctamente."),
                        ));
                    }
                    Err(err) => {
                        view.snapshot.sensors.pawnio_status = pawnio_status();
                        view.settings_feedback = Some((false, err));
                    }
                }
                cx.notify();
            });
        });
        self._pawnio_task = Some(task);
        cx.notify();
    }

    pub(crate) fn launch_windows_taskmgr(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = open_windows_task_manager() {
            self.settings_feedback = Some((false, err.to_string()));
            cx.notify();
        }
    }

    pub(crate) fn add_process_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.rule_process_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.settings_feedback = Some((
                false,
                "Escribí el nombre del ejecutable (por ej. chrome.exe).".to_string(),
            ));
            cx.notify();
            return;
        }
        let efficiency_mode = self.rule_draft_mode == "efficiency";
        let priority = if efficiency_mode {
            "low".to_string()
        } else {
            self.rule_draft_mode.clone()
        };
        self.settings
            .process_rules
            .retain(|r| !r.process_name.eq_ignore_ascii_case(&raw));
        self.settings.process_rules.push(ProcessRule {
            process_name: raw.clone(),
            priority,
            efficiency_mode,
        });
        self.rule_process_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
        });
        self.applied_rule_pids.clear();
        self.enforce_process_rules();
        self.persist_settings();
        self.settings_feedback = Some((true, format!("Regla automática guardada para '{raw}'.")));
        cx.notify();
    }

    pub(crate) fn remove_process_rule(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.settings.process_rules.len() {
            let removed = self.settings.process_rules.remove(idx);
            self.persist_settings();
            self.settings_feedback = Some((
                true,
                format!("Regla eliminada para '{}'.", removed.process_name),
            ));
            cx.notify();
        }
    }

    pub(crate) fn export_settings_to_file(&mut self, cx: &mut Context<Self>) {
        match export_settings_backup(&self.settings) {
            Ok(path) => {
                let json = monitor_core::serialize_settings_json(&self.settings);
                cx.write_to_clipboard(ClipboardItem::new_string(json));
                let _ = reveal_in_explorer(&path.to_string_lossy());
                self.settings_feedback = Some((
                    true,
                    format!(
                        "Configuración exportada a '{}' y copiada al portapapeles.",
                        path.display()
                    ),
                ));
            }
            Err(err) => {
                self.settings_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn import_settings_from_clipboard(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        match import_settings_json(&raw) {
            Ok(imported) => {
                self.settings = imported;
                self.is_dark = self.settings.dark_mode;
                self.backdrop_mode = BackdropMode::from_key(&self.settings.backdrop);
                self.accent = AccentPreset::from_key(&self.settings.accent);
                self.glass_opacity = self.settings.glass_opacity.clamp(15, 100);
                self.glass_theme = GlassTheme::from_key(&self.settings.glass_theme);
                self.sidebar_collapsed = self.settings.sidebar_collapsed;
                self.process_view_mode = ProcessViewMode::from_key(&self.settings.process_view_mode);
                self.grouped_view = self.process_view_mode == ProcessViewMode::Grouped;
                self.show_pc_panel = self.settings.show_pc_panel;
                self.starred_processes = self
                    .settings
                    .starred_processes
                    .iter()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                apply_root_theme_transparency(self.is_dark, self.backdrop_mode, Some(window), cx);
                window.set_background_appearance(self.backdrop_mode.to_window_appearance());
                sync_window_dwm_backdrop(
                    "TaskPulse",
                    self.is_dark,
                    self.backdrop_mode.to_dwm_kind(),
                );
                self.schedule_dwm_sync(cx);
                self.applied_rule_pids.clear();
                self.enforce_process_rules();
                self.apply_runtime_settings();
                self.persist_settings();
                self.rebuild_filtered_services();
                self.rebuild_display_rows();
                self.settings_feedback = Some((
                    true,
                    "Configuración importada correctamente desde el portapapeles.".to_string(),
                ));
            }
            Err(err) => {
                self.settings_feedback = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    pub(crate) fn trigger_check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking
                | UpdateUiState::Downloading { .. }
                | UpdateUiState::Installing { .. }
        ) {
            return;
        }
        if manual {
            self.update_state = UpdateUiState::Checking;
            self.settings_feedback = None;
            self.about_feedback = None;
            cx.notify();
        }
        let source = self.settings.download_source.clone();
        let task = cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { check_for_updates(&source) })
                .await;
            let _ = this.update(cx, |view, cx| {
                match res {
                    Ok(UpdateCheckOutcome::Available(info)) => {
                        let ver = info.version.clone();
                        view.update_state = UpdateUiState::Available(info);
                        if manual {
                            let msg = format!("Nueva versión v{ver} disponible para instalar.");
                            view.settings_feedback = Some((true, msg.clone()));
                            view.about_feedback = Some((true, msg));
                        }
                    }
                    Ok(UpdateCheckOutcome::UpToDate { latest, .. }) => {
                        view.update_state = UpdateUiState::UpToDate {
                            latest: latest.clone(),
                        };
                        if manual {
                            let msg = format!("Ya estás usando la última versión (v{latest}).");
                            view.settings_feedback = Some((true, msg.clone()));
                            view.about_feedback = Some((true, msg));
                        }
                    }
                    Err(err) => {
                        if manual {
                            view.update_state = UpdateUiState::Error(err.clone());
                            view.settings_feedback = Some((false, err.clone()));
                            view.about_feedback = Some((false, err));
                        } else {
                            view.update_state = UpdateUiState::Idle;
                        }
                    }
                }
                cx.notify();
            });
        });
        self._update_task = Some(task);
    }

    pub(crate) fn trigger_install_update(
        &mut self,
        info: UpdateReleaseInfo,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.update_state,
            UpdateUiState::Downloading { .. } | UpdateUiState::Installing { .. }
        ) {
            return;
        }
        let ver = info.version.clone();
        self.update_state = UpdateUiState::Downloading {
            version: ver.clone(),
        };
        self.settings_feedback = Some((
            true,
            format!("Descargando TaskPulse v{ver} desde GitHub Releases..."),
        ));
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let dl_res = cx
                .background_executor()
                .spawn(async move { download_and_prepare_update(&info) })
                .await;
            let _ = this.update(cx, |view, cx| match dl_res {
                Ok(staged_path) => {
                    view.update_state = UpdateUiState::Installing {
                        version: ver.clone(),
                    };
                    match launch_update_swapper(&staged_path) {
                        Ok(()) => {
                            view.quit_app(cx);
                        }
                        Err(err) => {
                            view.update_state = UpdateUiState::Error(err.clone());
                            view.settings_feedback = Some((false, err.clone()));
                            view.about_feedback = Some((false, err));
                            cx.notify();
                        }
                    }
                }
                Err(err) => {
                    view.update_state = UpdateUiState::Error(err.clone());
                    view.settings_feedback = Some((false, err.clone()));
                    view.about_feedback = Some((false, err));
                    cx.notify();
                }
            });
        });
        self._update_task = Some(task);
    }

    pub(crate) fn open_external_link(&mut self, url: &str, cx: &mut Context<Self>) {
        if let Err(err) = open_url(url) {
            let msg = err.to_string();
            self.about_feedback = Some((false, msg.clone()));
            self.settings_feedback = Some((false, msg));
            cx.notify();
        }
    }

    pub(crate) fn copy_diagnostics(&mut self, cx: &mut Context<Self>) {
        let gpu_name = self
            .snapshot
            .gpus
            .first()
            .map(|g| g.name.as_str())
            .unwrap_or("Sin GPU DXGI");
        let report = format!(
            "TaskPulse v{CURRENT_VERSION} · Suite Pulse (MIT)\nEquipo: {}\nSistema: {}\nCPU: {} ({} hilos lógicos)\nRAM: {} / {}\nGPU: {}\nPrivilegios: {}\nApariencia: {} · {}",
            self.snapshot.host_name,
            self.snapshot.os_name,
            self.snapshot.cpu_brand,
            self.snapshot.logical_cores,
            format_bytes(self.snapshot.memory.used_bytes),
            format_bytes(self.snapshot.memory.total_bytes),
            gpu_name,
            if self.is_elevated {
                "Administrador"
            } else {
                "Estándar"
            },
            if self.is_dark { "Oscuro" } else { "Claro" },
            self.backdrop_mode.label(),
        );
        cx.write_to_clipboard(ClipboardItem::new_string(report));
        self.about_feedback = Some((
            true,
            "Información de diagnóstico copiada al portapapeles.".to_string(),
        ));
        cx.notify();
    }

    pub(crate) fn reset_settings_to_defaults(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings = AppSettings::default();
        self.is_dark = self.settings.dark_mode;
        self.backdrop_mode = BackdropMode::from_key(&self.settings.backdrop);
        self.accent = AccentPreset::from_key(&self.settings.accent);
        self.glass_opacity = self.settings.glass_opacity.clamp(15, 100);
        self.glass_theme = GlassTheme::from_key(&self.settings.glass_theme);
        self.sidebar_collapsed = self.settings.sidebar_collapsed;
        self.process_view_mode = ProcessViewMode::from_key(&self.settings.process_view_mode);
        self.grouped_view = self.process_view_mode == ProcessViewMode::Grouped;
        self.show_pc_panel = self.settings.show_pc_panel;
        self.starred_processes.clear();
        self.apply_runtime_settings();
        apply_root_theme_transparency(self.is_dark, self.backdrop_mode, Some(window), cx);
        window.set_background_appearance(self.backdrop_mode.to_window_appearance());
        sync_window_dwm_backdrop(
            "TaskPulse",
            self.is_dark,
            self.backdrop_mode.to_dwm_kind(),
        );
        self.schedule_dwm_sync(cx);
        self.persist_settings();
        self.rebuild_filtered_services();
        self.rebuild_display_rows();
        self.settings_feedback = Some((true, "Configuración restablecida a valores predeterminados.".to_string()));
        cx.notify();
    }

    pub(crate) fn refresh_startup(&mut self, cx: &mut Context<Self>) {
        self.startup_items = list_startup_items();
        self.icon_cache.warm_paths(
            self.startup_items
                .iter()
                .filter_map(|s| s.exe_path.as_deref()),
            32,
        );
        self.rebuild_filtered_startup();
        cx.notify();
    }

    pub(crate) fn begin_col_resize(
        &mut self,
        col: ResizableCol,
        start_x: f32,
        invert_delta: bool,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        if click_count >= 2 {
            col.set(&mut self.col_widths, col.default_width());
            self.col_resize = None;
        } else {
            self.col_resize = Some(ActiveColResize {
                col,
                start_x,
                start_width: col.get(&self.col_widths),
                invert_delta,
            });
        }
        cx.notify();
    }

    pub(crate) fn update_col_resize(&mut self, cur_x: f32, cx: &mut Context<Self>) {
        if let Some(r) = self.col_resize {
            let sign = if r.invert_delta { -1.0 } else { 1.0 };
            let delta = (cur_x - r.start_x) * sign;
            r.col.set(&mut self.col_widths, r.start_width + delta);
            cx.notify();
        }
    }

    pub(crate) fn render_col_resize_handle(
        &self,
        id: &'static str,
        col: ResizableCol,
        invert_delta: bool,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.col_resize.is_some_and(|r| r.col == col);
        let base = div()
            .id(id)
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeColumn)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.begin_col_resize(col, ev.position.x.as_f32(), invert_delta, ev.click_count, cx);
                }),
            )
            .child(
                div()
                    .w(px(1.5))
                    .h(px(18.))
                    .rounded_full()
                    .bg(if active { p.accent } else { p.border_subtle }),
            );
        if invert_delta {
            base.left(px(-4.))
        } else {
            base.right(px(-4.))
        }
    }

    pub(crate) fn toggle_startup_item(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(entry) = self.startup_items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let next = !entry.enabled;
        let name = entry.name.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let res = set_startup_enabled(&entry, next);
                    let fresh = if res.is_ok() {
                        Some(list_startup_items())
                    } else {
                        None
                    };
                    (res, fresh)
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    (Ok(()), Some(fresh)) => {
                        view.startup_items = fresh;
                        view.rebuild_filtered_startup();
                        view.startup_feedback = Some((
                            true,
                            format!(
                                "'{name}' {} en el inicio.",
                                if next { "habilitado" } else { "deshabilitado" }
                            ),
                        ));
                    }
                    (Ok(()), None) => {}
                    (Err(err), _) => {
                        view.startup_feedback = Some((false, err.to_string()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn scan_file_locks(&mut self, cx: &mut Context<Self>) {
        let path = self.file_lock_input.read(cx).value().to_string();
        match find_file_lockers(&path) {
            Ok(list) => {
                let msg = if list.is_empty() {
                    "Ningún proceso está bloqueando este archivo en este momento.".to_string()
                } else {
                    format!("{} proceso(s) manteniendo este archivo abierto.", list.len())
                };
                self.file_lockers = list;
                self.file_lock_status = Some((true, msg));
            }
            Err(err) => {
                self.file_lockers.clear();
                self.file_lock_status = Some((false, err.to_string()));
            }
        }
        cx.notify();
    }

    fn sample_now(&mut self, cx: &mut Context<Self>) {
        let monitor_bg = Arc::clone(&self.monitor);
        cx.spawn(async move |this, cx| {
            let snap = cx
                .background_executor()
                .spawn(async move {
                    let mut guard = monitor_bg.lock().unwrap_or_else(|e| e.into_inner());
                    guard.sample()
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.apply_snapshot(snap);
                cx.notify();
            });
        })
        .detach();
    }

    fn rebuild_all_filters(&mut self) {
        self.rebuild_filtered_processes();
        self.rebuild_filtered_services();
        self.rebuild_filtered_startup();
        self.rebuild_filtered_connections();
    }

    fn rebuild_filtered_processes(&mut self) {
        self.rebuild_filtered_processes_inner(false);
    }

    fn rebuild_filtered_processes_inner(&mut self, force_sort: bool) {
        // Record last known flags for History & Process Watch badges.
        for pr in &self.snapshot.processes {
            self.last_proc_flags.insert(
                pr.label().to_ascii_lowercase(),
                (pr.is_32bit, pr.signature_status),
            );
            self.last_proc_flags.insert(
                pr.name.to_ascii_lowercase(),
                (pr.is_32bit, pr.signature_status),
            );
        }

        // Freeze row order while pointer hovers over Processes rows so clicks never miss.
        if !force_sort
            && self.settings.pause_sort_on_hover
            && self.process_table_hovered
            && !self.filtered_processes.is_empty()
        {
            let by_pid: HashMap<u32, &ProcessEntry> =
                self.snapshot.processes.iter().map(|p| (p.pid, p)).collect();
            for existing in &mut self.filtered_processes {
                if let Some(fresh) = by_pid.get(&existing.pid) {
                    *existing = (*fresh).clone();
                }
            }
            self.rebuild_display_rows();
            return;
        }

        let mut items = filter_and_sort_processes(
            &self.snapshot.processes,
            &self.global_query,
            self.sort_by,
            self.sort_order,
        );
        if self.active_only {
            items.retain(|p| p.cpu_percent >= 0.05 || p.total_disk_bytes() > 0);
        }
        if self.settings.show_starred_only {
            items.retain(|p| {
                self.starred_processes
                    .contains(&p.name.to_ascii_lowercase())
                    || self
                        .starred_processes
                        .contains(&p.label().to_ascii_lowercase())
            });
        }
        if self.settings.hide_system_processes {
            items.retain(|p| p.kind != ProcessKind::WindowsSystem);
        }
        self.filtered_processes = items;
        self.rebuild_display_rows();
    }

    fn rebuild_display_rows(&mut self) {
        if self.process_view_mode == ProcessViewMode::Flat {
            self.display_rows = self
                .filtered_processes
                .iter()
                .cloned()
                .map(ProcessRow::SingleProcess)
                .collect();
            return;
        }
        if self.process_view_mode == ProcessViewMode::Tree {
            let pid_set: HashSet<u32> = self.filtered_processes.iter().map(|p| p.pid).collect();
            let mut children_map: HashMap<u32, Vec<ProcessEntry>> = HashMap::new();
            let mut roots: Vec<ProcessEntry> = Vec::new();
            for p in &self.filtered_processes {
                if let Some(ppid) = p.parent_pid
                    && ppid != p.pid
                    && pid_set.contains(&ppid)
                {
                    children_map.entry(ppid).or_default().push(p.clone());
                } else {
                    roots.push(p.clone());
                }
            }
            let mut rows = Vec::with_capacity(self.filtered_processes.len());
            let mut visited = HashSet::new();
            fn walk(
                node: ProcessEntry,
                depth: usize,
                children_map: &HashMap<u32, Vec<ProcessEntry>>,
                collapsed: &HashSet<u32>,
                visited: &mut HashSet<u32>,
                out: &mut Vec<ProcessRow>,
            ) {
                if !visited.insert(node.pid) {
                    return;
                }
                let kids = children_map.get(&node.pid);
                let has_children = kids.is_some_and(|k| !k.is_empty());
                let expanded = !collapsed.contains(&node.pid);
                out.push(ProcessRow::TreeNode {
                    proc_entry: node,
                    depth,
                    has_children,
                    expanded,
                });
                if has_children
                    && expanded
                    && let Some(kids) = kids
                {
                    for child in kids {
                        walk(child.clone(), depth + 1, children_map, collapsed, visited, out);
                    }
                }
            }
            for root in roots {
                walk(
                    root,
                    0,
                    &children_map,
                    &self.collapsed_tree_pids,
                    &mut visited,
                    &mut rows,
                );
            }
            self.display_rows = rows;
            return;
        }

        struct GroupBucket {
            key: String,
            name: String,
            exe_path: Option<String>,
            items: Vec<ProcessEntry>,
            total_cpu: f32,
            total_mem: u64,
            total_read: u64,
            total_write: u64,
        }

        let mut buckets: Vec<GroupBucket> = Vec::new();
        let mut index_by_key: HashMap<String, usize> = HashMap::new();

        for proc_entry in &self.filtered_processes {
            let label = proc_entry.label();
            let key = label.to_ascii_lowercase();
            if let Some(&idx) = index_by_key.get(&key) {
                let bucket = &mut buckets[idx];
                bucket.total_cpu += proc_entry.cpu_percent;
                bucket.total_mem = bucket.total_mem.saturating_add(proc_entry.memory_bytes);
                bucket.total_read = bucket.total_read.saturating_add(proc_entry.disk_read_bytes);
                bucket.total_write = bucket
                    .total_write
                    .saturating_add(proc_entry.disk_write_bytes);
                if bucket.exe_path.is_none() && proc_entry.exe_path.is_some() {
                    bucket.exe_path = proc_entry.exe_path.clone();
                }
                bucket.items.push(proc_entry.clone());
            } else {
                let idx = buckets.len();
                index_by_key.insert(key.clone(), idx);
                buckets.push(GroupBucket {
                    key,
                    name: label.to_string(),
                    exe_path: proc_entry.exe_path.clone(),
                    total_cpu: proc_entry.cpu_percent,
                    total_mem: proc_entry.memory_bytes,
                    total_read: proc_entry.disk_read_bytes,
                    total_write: proc_entry.disk_write_bytes,
                    items: vec![proc_entry.clone()],
                });
            }
        }

        buckets.sort_by(|a, b| {
            let ord = match self.sort_by {
                SortColumn::Name => a.key.cmp(&b.key),
                SortColumn::Pid => a.items[0].pid.cmp(&b.items[0].pid),
                SortColumn::Cpu => a
                    .total_cpu
                    .total_cmp(&b.total_cpu)
                    .then_with(|| a.total_mem.cmp(&b.total_mem)),
                SortColumn::Memory => a.total_mem.cmp(&b.total_mem),
                SortColumn::Disk => (a.total_read + a.total_write).cmp(&(b.total_read + b.total_write)),
                SortColumn::DiskRead => a.total_read.cmp(&b.total_read),
                SortColumn::DiskWrite => a.total_write.cmp(&b.total_write),
                SortColumn::Signature => {
                    let rank = |items: &[ProcessEntry]| {
                        items
                            .iter()
                            .map(|p| signature_sort_rank(p.signature_status))
                            .min()
                            .unwrap_or(2)
                    };
                    rank(&a.items)
                        .cmp(&rank(&b.items))
                        .then_with(|| a.key.cmp(&b.key))
                }
                SortColumn::Status => a.items[0].status.cmp(&b.items[0].status),
            };
            match self.sort_order {
                SortOrder::Ascending => ord,
                SortOrder::Descending => ord.reverse(),
            }
        });

        let mut rows = Vec::with_capacity(self.filtered_processes.len());
        for bucket in buckets {
            if bucket.items.len() == 1 {
                if let Some(single) = bucket.items.into_iter().next() {
                    rows.push(ProcessRow::SingleProcess(single));
                }
            } else {
                let expanded = self.expanded_groups.contains(&bucket.key);
                let count = bucket.items.len();
                let primary_pid = bucket.items[0].pid;
                let status = bucket.items[0].status.clone();
                let pids: Vec<u32> = bucket.items.iter().map(|p| p.pid).collect();
                let any_32bit = bucket.items.iter().any(|p| p.is_32bit);
                let any_hung = bucket.items.iter().any(|p| p.is_not_responding);
                let any_elevated_user = bucket.items.iter().any(|p| p.is_elevated_user);
                let sig_status = if bucket
                    .items
                    .iter()
                    .any(|p| p.signature_status == SignatureStatus::Invalid)
                {
                    SignatureStatus::Invalid
                } else if bucket
                    .items
                    .iter()
                    .any(|p| p.signature_status == SignatureStatus::Unsigned)
                {
                    SignatureStatus::Unsigned
                } else if bucket
                    .items
                    .iter()
                    .any(|p| p.signature_status == SignatureStatus::Valid)
                {
                    SignatureStatus::Valid
                } else {
                    SignatureStatus::Pending
                };
                let kind = if bucket
                    .items
                    .iter()
                    .any(|p| p.kind == ProcessKind::Application)
                {
                    ProcessKind::Application
                } else if bucket
                    .items
                    .iter()
                    .all(|p| p.kind == ProcessKind::WindowsSystem)
                {
                    ProcessKind::WindowsSystem
                } else {
                    ProcessKind::Background
                };
                rows.push(ProcessRow::GroupHeader {
                    key: bucket.key,
                    name: bucket.name,
                    exe_path: bucket.exe_path,
                    pids,
                    count,
                    total_cpu: bucket.total_cpu.clamp(0.0, 100.0),
                    total_mem: bucket.total_mem,
                    total_read: bucket.total_read,
                    total_write: bucket.total_write,
                    primary_pid,
                    status,
                    expanded,
                    any_32bit,
                    any_hung,
                    any_elevated_user,
                    sig_status,
                    kind,
                });
                if expanded {
                    for item in &bucket.items {
                        for win in &item.windows {
                            rows.push(ProcessRow::WindowRow {
                                window: win.clone(),
                                parent_pid: item.pid,
                            });
                        }
                    }
                    for item in bucket.items.into_iter() {
                        rows.push(ProcessRow::GroupChild { proc_entry: item });
                    }
                }
            }
        }
        self.display_rows = rows;
    }

    fn rebuild_filtered_services(&mut self) {
        let query = self.global_query.clone();
        let pinned = &self.settings.pinned_services;
        self.filtered_services = self
            .services
            .iter()
            .filter(|svc| {
                let pid_s = svc.pid.map(|p| p.to_string()).unwrap_or_default();
                matches_multi_query(
                    &[&svc.display_name, &svc.name, &svc.description, &pid_s],
                    &query,
                )
            })
            .cloned()
            .collect();
        let sort_by = self.service_sort_by;
        let sort_order = self.service_sort_order;
        self.filtered_services.sort_by(|a, b| {
            let a_pin = pinned.contains(&a.name.to_ascii_lowercase());
            let b_pin = pinned.contains(&b.name.to_ascii_lowercase());
            let ord = match sort_by {
                ServiceSortColumn::DisplayName => {
                    a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase())
                }
                ServiceSortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                ServiceSortColumn::Pid => a.pid.unwrap_or(0).cmp(&b.pid.unwrap_or(0)),
                ServiceSortColumn::State => a.state.to_lowercase().cmp(&b.state.to_lowercase()),
                ServiceSortColumn::StartType => {
                    a.start_type.to_lowercase().cmp(&b.start_type.to_lowercase())
                }
                ServiceSortColumn::Description => {
                    a.description.to_lowercase().cmp(&b.description.to_lowercase())
                }
            };
            let directed = match sort_order {
                SortOrder::Ascending => ord,
                SortOrder::Descending => ord.reverse(),
            };
            b_pin
                .cmp(&a_pin)
                .then(directed)
                .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
        });
    }

    fn rebuild_filtered_startup(&mut self) {
        let query = self.global_query.clone();
        self.filtered_startup = self
            .startup_items
            .iter()
            .filter(|item| {
                matches_multi_query(
                    &[&item.name, &item.command, &item.location, &item.trigger],
                    &query,
                )
            })
            .cloned()
            .collect();
        let sort_by = self.startup_sort_by;
        let sort_order = self.startup_sort_order;
        self.filtered_startup.sort_by(|a, b| {
            let ord = match sort_by {
                StartupSortColumn::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                StartupSortColumn::Enabled => a.enabled.cmp(&b.enabled),
                StartupSortColumn::Trigger => {
                    a.trigger.to_lowercase().cmp(&b.trigger.to_lowercase())
                }
                StartupSortColumn::Location => {
                    a.location.to_lowercase().cmp(&b.location.to_lowercase())
                }
                StartupSortColumn::Command => {
                    a.command.to_lowercase().cmp(&b.command.to_lowercase())
                }
            };
            let directed = match sort_order {
                SortOrder::Ascending => ord,
                SortOrder::Descending => ord.reverse(),
            };
            directed.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }

    fn rebuild_filtered_connections(&mut self) {
        let query = self.global_query.clone();
        self.filtered_connections = self
            .connections
            .iter()
            .filter(|conn| {
                let lport = conn.local_port.to_string();
                let rport = conn.remote_port.to_string();
                let pid_s = conn.pid.to_string();
                matches_multi_query(
                    &[
                        conn.protocol.label(),
                        &conn.local_addr,
                        &lport,
                        &conn.remote_addr,
                        &rport,
                        &conn.state,
                        &pid_s,
                        &conn.process_name,
                    ],
                    &query,
                )
            })
            .cloned()
            .collect();
        let sort_by = self.conn_sort_by;
        let sort_order = self.conn_sort_order;
        self.filtered_connections.sort_by(|a, b| {
            let ord = match sort_by {
                ConnectionSortColumn::Protocol => a.protocol.label().cmp(b.protocol.label()),
                ConnectionSortColumn::LocalAddr => a
                    .local_addr
                    .cmp(&b.local_addr)
                    .then_with(|| a.local_port.cmp(&b.local_port)),
                ConnectionSortColumn::RemoteAddr => a
                    .remote_addr
                    .cmp(&b.remote_addr)
                    .then_with(|| a.remote_port.cmp(&b.remote_port)),
                ConnectionSortColumn::State => a.state.cmp(&b.state),
                ConnectionSortColumn::Pid => a.pid.cmp(&b.pid),
                ConnectionSortColumn::ProcessName => {
                    a.process_name.to_lowercase().cmp(&b.process_name.to_lowercase())
                }
            };
            let directed = match sort_order {
                SortOrder::Ascending => ord,
                SortOrder::Descending => ord.reverse(),
            };
            directed
                .then_with(|| a.pid.cmp(&b.pid))
                .then_with(|| a.local_port.cmp(&b.local_port))
        });
    }

    /// Custom frameless titlebar: transparent so it never double-paints alpha over the root shell.
    /// `WindowControlArea::Drag` ONLY wraps empty drag spaces so clicks on controls are never swallowed.
    #[inline(never)]
    fn render_top_title_bar(
        &self,
        window: &Window,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let maximized = window.is_maximized();
        let show_search = matches!(
            self.active_tab,
            MonitorTab::Processes
                | MonitorTab::Services
                | MonitorTab::Startup
                | MonitorTab::Connections
        );
        let hud_on = self.settings.desktop_widget_enabled;

        h_flex()
            .w_full()
            .h(px(42.))
            .flex_shrink_0()
            .pl_2p5()
            .pr_1()
            .items_center()
            .border_b_1()
            .border_color(p.border_subtle.alpha(0.55))
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .gap_2()
                    .pr_3()
                    .child(
                        Button::new("tb-sidebar-toggle")
                            .xsmall()
                            .ghost()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::PanelRight))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_sidebar(cx);
                            })),
                    )
                    .child(
                        h_flex()
                            .h_full()
                            .items_center()
                            .gap_2()
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .size(px(22.))
                                    .rounded(px(6.))
                                    .bg(p.accent.alpha(0.20))
                                    .border_1()
                                    .border_color(p.accent.alpha(0.40))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Activity)
                                            .size(px(13.))
                                            .text_color(p.accent),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child("TaskPulse"),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(if show_search {
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .flex_shrink_0()
                    .child(div().w(px(290.)).child(Input::new(&self.global_search_input)))
                    .child(
                        h_flex()
                            .id("tb-cmdk-btn")
                            .h(px(26.))
                            .px_2()
                            .rounded(px(6.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .items_center()
                            .text_size(px(10.5))
                            .text_color(p.text_muted)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_command_palette(window, cx);
                            }))
                            .child("Ctrl+K"),
                    )
                    .into_any_element()
            } else {
                h_flex()
                    .id("tb-cmdk-bar")
                    .w(px(340.))
                    .h(px(28.))
                    .px_2p5()
                    .flex_shrink_0()
                    .rounded(px(8.))
                    .bg(p.card_bg)
                    .border_1()
                    .border_color(p.card_border)
                    .hover(move |s| s.bg(p.surface_hover).border_color(p.accent.alpha(0.35)))
                    .cursor_pointer()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_command_palette(window, cx);
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Icon::new(IconName::Search)
                                    .size(px(12.))
                                    .text_color(p.text_muted),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_muted)
                                    .child("Buscar comandos, procesos o acciones..."),
                            ),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(p.surface_elevated)
                            .text_size(px(10.))
                            .text_color(p.text_secondary)
                            .child("Ctrl+K"),
                    )
                    .into_any_element()
            })
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .when(self.settings.notify_updates, |row| {
                        if let UpdateUiState::Available(ref info) = self.update_state {
                            row.child(
                                h_flex()
                                    .id("tb-update-pill")
                                    .h(px(24.))
                                    .px_2p5()
                                    .mr_1()
                                    .rounded_full()
                                    .bg(p.accent.alpha(0.14))
                                    .border_1()
                                    .border_color(p.accent.alpha(0.38))
                                    .hover(move |s| s.bg(p.accent.alpha(0.22)))
                                    .cursor_pointer()
                                    .items_center()
                                    .gap_1p5()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.set_tab(MonitorTab::Settings, cx);
                                        this.settings_section = SettingsSection::Updates;
                                        cx.notify();
                                    }))
                                    .child(
                                        Icon::new(IconName::Download)
                                            .size(px(12.))
                                            .text_color(p.accent),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.accent)
                                            .child(format!("v{} disponible", info.version)),
                                    ),
                            )
                        } else {
                            row
                        }
                    })
                    .child(
                        Button::new("tb-hud-toggle")
                            .xsmall()
                            .with_variant(if hud_on {
                                gpui_kit::component::button::ButtonVariant::Primary
                            } else {
                                gpui_kit::component::button::ButtonVariant::Ghost
                            })
                            .cursor_pointer()
                            .icon(Icon::new(IconName::Monitor))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_desktop_hud(cx);
                            })),
                    )
                    .child(
                        h_flex()
                            .id("tb-backdrop")
                            .h(px(24.))
                            .px_2()
                            .rounded(px(6.))
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .items_center()
                            .gap_1()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cycle_backdrop(window, cx);
                            }))
                            .child(
                                Icon::new(IconName::Layers)
                                    .size(px(12.))
                                    .text_color(p.accent),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.text_secondary)
                                    .child(self.backdrop_mode.label()),
                            ),
                    )
                    .child(
                        Button::new("tb-theme")
                            .xsmall()
                            .ghost()
                            .cursor_pointer()
                            .icon(Icon::new(if self.is_dark {
                                IconName::Sun
                            } else {
                                IconName::Moon
                            }))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_theme(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .w(px(1.))
                            .h(px(14.))
                            .mx_1()
                            .bg(p.border_subtle),
                    )
                    .child(
                        h_flex()
                            .h_full()
                            .items_center()
                            .child(
                                div()
                                    .id("cap-min")
                                    .w(px(42.))
                                    .h(px(34.))
                                    .rounded(px(6.))
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(|_, window, _| window.minimize_window())
                                    .child(
                                        Icon::new(IconName::Minus)
                                            .size(px(13.))
                                            .text_color(p.text_secondary),
                                    ),
                            )
                            .child(
                                div()
                                    .id("cap-max")
                                    .w(px(42.))
                                    .h(px(34.))
                                    .rounded(px(6.))
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(|_, _, _| toggle_maximize_main_window())
                                    .child(
                                        Icon::new(if maximized {
                                            IconName::Copy
                                        } else {
                                            IconName::Square
                                        })
                                        .size(px(12.))
                                        .text_color(p.text_secondary),
                                    ),
                            )
                            .child(
                                div()
                                    .id("cap-close")
                                    .w(px(42.))
                                    .h(px(34.))
                                    .rounded(px(6.))
                                    .hover(move |s| s.bg(p.danger.alpha(0.85)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.settings.tray_show_icon
                                            && this.settings.tray_keep_on_close
                                        {
                                            hide_main_window();
                                        } else if (this.settings.desktop_widget_enabled
                                            || this.settings.taskbar_monitor_enabled)
                                            && this.settings.ask_close_with_widgets
                                        {
                                            this.pending_close_prompt = true;
                                            this.close_prompt_dont_ask = false;
                                            cx.notify();
                                        } else {
                                            this.quit_app(cx);
                                        }
                                    }))
                                    .child(
                                        Icon::new(IconName::X)
                                            .size(px(13.))
                                            .text_color(p.text_secondary),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    #[inline(never)]
    fn render_glass_sidebar(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.sidebar_collapsed;
        let width = if collapsed { px(56.) } else { px(206.) };
        let proc_count = self.snapshot.processes.len();

        let nav_section_label = |title: &'static str| -> AnyElement {
            if collapsed {
                div().w_full().h(px(1.)).my_1p5().bg(p.border_subtle).into_any_element()
            } else {
                div()
                    .px_2p5()
                    .pt_2p5()
                    .pb_1()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(title)
                    .into_any_element()
            }
        };

        let render_item = |tab: MonitorTab,
                           icon: IconName,
                           badge: Option<String>,
                           cx: &mut Context<Self>|
         -> AnyElement {
            let active = self.active_tab == tab;
            h_flex()
                .id(("sb-tab", tab as usize))
                .relative()
                .w_full()
                .h(px(33.))
                .px(if collapsed { px(0.) } else { px(10.) })
                .rounded(px(8.))
                .bg(if active {
                    p.accent.alpha(0.14)
                } else {
                    transparent_black()
                })
                .border_1()
                .border_color(if active {
                    p.accent.alpha(0.28)
                } else {
                    transparent_black()
                })
                .hover(move |s| s.bg(if active { p.accent.alpha(0.18) } else { p.nav_active_bg }))
                .cursor_pointer()
                .items_center()
                .justify_center()
                .when(!collapsed, |el| el.justify_between())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_tab(tab, cx);
                }))
                .when(active && !collapsed, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top(px(7.))
                            .bottom(px(7.))
                            .w(px(3.))
                            .rounded_full()
                            .bg(p.accent),
                    )
                })
                .child(
                    h_flex()
                        .items_center()
                        .gap_2p5()
                        .child(
                            Icon::new(icon)
                                .size(px(15.))
                                .text_color(if active { p.accent } else { p.text_secondary }),
                        )
                        .when(!collapsed, |row| {
                            row.child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active {
                                        p.text_primary
                                    } else {
                                        p.text_secondary
                                    })
                                    .child(tab.label()),
                            )
                        }),
                )
                .when(!collapsed && badge.is_some(), |el| {
                    el.child(
                        div()
                            .px_1p5()
                            .py(px(1.))
                            .rounded_full()
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .text_size(px(10.))
                            .font_features(tabular_nums())
                            .text_color(p.text_muted)
                            .child(badge.unwrap_or_default()),
                    )
                })
                .into_any_element()
        };

        v_flex()
            .w(width)
            .h_full()
            .flex_shrink_0()
            .bg(p.sidebar_bg)
            .border_r_1()
            .border_color(p.border_subtle.alpha(0.65))
            .px_2()
            .py_2()
            .justify_between()
            .child(
                v_flex()
                    .id("sidebar-nav-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(2.))
                    .child(nav_section_label("MONITOREO"))
                    .child(render_item(MonitorTab::Overview, IconName::LayoutGrid, None, cx))
                    .child(render_item(
                        MonitorTab::Processes,
                        IconName::Activity,
                        Some(proc_count.to_string()),
                        cx,
                    ))
                    .child(render_item(MonitorTab::Performance, IconName::Gauge, None, cx))
                    .child(render_item(MonitorTab::History, IconName::Clock, None, cx))
                    .child(nav_section_label("SISTEMA"))
                    .child(render_item(MonitorTab::Services, IconName::Zap, None, cx))
                    .child(render_item(MonitorTab::Startup, IconName::Rocket, None, cx))
                    .child(render_item(MonitorTab::Connections, IconName::Network, None, cx))
                    .child(render_item(MonitorTab::FileLocks, IconName::Lock, None, cx))
                    .child(nav_section_label("CONTROL"))
                    .child(render_item(MonitorTab::Components, IconName::Layers, None, cx))
                    .child(render_item(MonitorTab::Settings, IconName::Settings, None, cx))
                    .child(render_item(MonitorTab::About, IconName::Info, None, cx)),
            )
            .when(!collapsed, |sb| sb.child(self.render_sidebar_footer(p, cx)))
            .into_any_element()
    }

    #[inline(never)]
    fn render_sidebar_footer(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let cpu_frac = (self.snapshot.cpu_total_percent / 100.0).clamp(0.0, 1.0);
        let mem_frac = (self.snapshot.memory.usage_percent() / 100.0).clamp(0.0, 1.0);

        v_flex()
            .w_full()
            .p_2p5()
            .mt_2()
            .rounded(px(10.))
            .bg(p.card_bg)
            .border_1()
            .border_color(p.card_border)
            .gap_1p5()
            .font_features(tabular_nums())
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(10.5))
                    .child(div().text_color(p.text_muted).child("CPU"))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.cpu)
                            .child(format!("{:.0}%", self.snapshot.cpu_total_percent)),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(p.track_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(cpu_frac))
                            .rounded_full()
                            .bg(p.cpu),
                    ),
            )
            .child(
                h_flex()
                    .pt_0p5()
                    .items_center()
                    .justify_between()
                    .text_size(px(10.5))
                    .child(div().text_color(p.text_muted).child("RAM"))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.memory)
                            .child(format!("{:.0}%", self.snapshot.memory.usage_percent())),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(p.track_bg)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(relative(mem_frac))
                            .rounded_full()
                            .bg(p.memory),
                    ),
            )
            .child(
                h_flex()
                    .pt_1()
                    .border_t_1()
                    .border_color(p.border_subtle)
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(p.text_secondary)
                            .child(self.active_power_plan.label()),
                    )
                    .child(
                        div()
                            .id("sb-quick-trim")
                            .size(px(20.))
                            .rounded(px(5.))
                            .hover(move |s| s.bg(p.accent.alpha(0.18)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.run_ram_trim(cx);
                            }))
                            .child(
                                Icon::new(IconName::Zap)
                                    .size(px(11.))
                                    .text_color(p.accent),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_contextual_action_bar(&self, p: UiPalette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(
            self.active_tab,
            MonitorTab::Processes | MonitorTab::Services | MonitorTab::Startup | MonitorTab::Connections
        ) {
            return None;
        }
        Some(
            h_flex()
                .w_full()
                .h(px(36.))
                .flex_shrink_0()
                .px_3()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(self.active_tab.label()),
                )
                .child(self.render_tab_quick_actions(p, cx))
                .into_any_element(),
        )
    }

    fn render_tab_quick_actions(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        match self.active_tab {
            MonitorTab::Processes => h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    h_flex()
                        .p(px(2.))
                        .rounded(px(7.))
                        .bg(p.card_bg)
                        .border_1()
                        .border_color(p.card_border)
                        .gap(px(2.))
                        .children(
                            [
                                (ProcessViewMode::Grouped, "Agrupado"),
                                (ProcessViewMode::Tree, "Árbol"),
                                (ProcessViewMode::Distribution, "Distribución"),
                                (ProcessViewMode::Flat, "Lista"),
                            ]
                            .into_iter()
                            .map(|(mode, label)| {
                                let active = self.process_view_mode == mode;
                                div()
                                    .id(("qa-vm", mode as usize))
                                    .px_2()
                                    .py(px(3.))
                                    .rounded(px(5.))
                                    .bg(if active {
                                        p.accent.alpha(0.18)
                                    } else {
                                        transparent_black()
                                    })
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .cursor_pointer()
                                    .text_size(px(11.5))
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(if active {
                                        p.accent
                                    } else {
                                        p.text_secondary
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_process_view_mode(mode, cx);
                                    }))
                                    .child(label)
                            }),
                        ),
                )
                .child(
                    Button::new("qa-starred")
                        .xsmall()
                        .with_variant(if self.settings.show_starred_only {
                            gpui_kit::component::button::ButtonVariant::Primary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .icon(Icon::new(IconName::Star))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_setting(cx, |st| {
                                st.show_starred_only = !st.show_starred_only
                            });
                            this.rebuild_filtered_processes();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("qa-hide-sys")
                        .xsmall()
                        .with_variant(if self.settings.hide_system_processes {
                            gpui_kit::component::button::ButtonVariant::Primary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .label("Sin sistema")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.update_setting(cx, |st| {
                                st.hide_system_processes = !st.hide_system_processes
                            });
                            this.rebuild_filtered_processes();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("qa-active")
                        .xsmall()
                        .with_variant(if self.active_only {
                            gpui_kit::component::button::ButtonVariant::Primary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .label("Solo activos")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_active_only(cx);
                        })),
                )
                .child(
                    Button::new("qa-pc-panel")
                        .xsmall()
                        .with_variant(if self.show_pc_panel {
                            gpui_kit::component::button::ButtonVariant::Secondary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .icon(Icon::new(IconName::PanelRight))
                        .label("Este PC")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_pc_panel(cx);
                        })),
                )
                .into_any_element(),
            MonitorTab::Services => {
                let has_sel = self.selected_service.is_some();
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .when(has_sel, |row| {
                        row.child(
                            Button::new("qa-svc-start")
                                .xsmall()
                                .secondary()
                                .icon(Icon::new(IconName::Play))
                                .label("Iniciar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.control_selected_service("start", cx);
                                })),
                        )
                        .child(
                            Button::new("qa-svc-stop")
                                .xsmall()
                                .secondary()
                                .icon(Icon::new(IconName::Square))
                                .label("Detener")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.control_selected_service("stop", cx);
                                })),
                        )
                        .child(
                            Button::new("qa-svc-restart")
                                .xsmall()
                                .secondary()
                                .icon(Icon::new(IconName::RotateCw))
                                .label("Reiniciar")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.control_selected_service("restart", cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("qa-svc-refresh")
                            .xsmall()
                            .ghost()
                            .icon(Icon::new(IconName::RefreshCw))
                            .label("Actualizar")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh_services(cx);
                            })),
                    )
                    .into_any_element()
            }
            MonitorTab::Startup => Button::new("qa-startup-refresh")
                .xsmall()
                .ghost()
                .icon(Icon::new(IconName::RefreshCw))
                .label("Actualizar")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_startup(cx);
                }))
                .into_any_element(),
            MonitorTab::Connections => Button::new("qa-conn-refresh")
                .xsmall()
                .ghost()
                .icon(Icon::new(IconName::RefreshCw))
                .label("Actualizar")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_connections(cx);
                }))
                .into_any_element(),
            MonitorTab::Settings => div().into_any_element(),
            _ => Button::new("qa-go-settings")
                .xsmall()
                .ghost()
                .cursor_pointer()
                .icon(Icon::new(IconName::Settings))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_tab(MonitorTab::Settings, cx);
                }))
                .into_any_element(),
        }
    }

    #[inline(never)]
    fn render_status_bar(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        let perf = &self.snapshot.perf;
        let threads = if perf.thread_count > 0 {
            format_thousands(perf.thread_count as u64)
        } else {
            "—".to_string()
        };
        let handles = if perf.handle_count > 0 {
            format_thousands(perf.handle_count as u64)
        } else {
            "—".to_string()
        };
        let interval_label = match self.settings.sample_interval_ms {
            0..=550 => "0,5 s",
            551..=1200 => "1 s",
            1201..=2500 => "2 s",
            _ => "5 s",
        };
        let status_item = |label: &'static str, val: String| {
            h_flex()
                .items_center()
                .gap_1()
                .child(div().text_color(p.text_muted).child(label))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text_secondary)
                        .child(val),
                )
        };

        h_flex()
            .w_full()
            .h(px(30.))
            .flex_shrink_0()
            .px_3p5()
            .border_t_1()
            .border_color(p.border_subtle.alpha(0.5))
            .items_center()
            .justify_between()
            .text_size(px(11.5))
            .font_features(tabular_nums())
            .child(
                h_flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .text_color(p.text_muted)
                            .child(format!("v{CURRENT_VERSION}")),
                    )
                    .child(status_item("Subprocesos", threads))
                    .child(status_item("Identificadores", handles))
                    .child(status_item("En caché", format_bytes(perf.system_cache_bytes)))
                    .child(status_item(
                        "Bloque paginado",
                        format_bytes(perf.kernel_paged_bytes),
                    ))
                    .child(status_item(
                        "Tiempo activo",
                        format_uptime(self.snapshot.uptime_secs),
                    )),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .id("sb-interval-pill")
                            .h(px(22.))
                            .px_2p5()
                            .rounded_full()
                            .bg(p.card_bg)
                            .border_1()
                            .border_color(p.card_border)
                            .hover(move |s| s.bg(p.surface_hover))
                            .cursor_pointer()
                            .items_center()
                            .gap_1p5()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let next = match this.settings.sample_interval_ms {
                                    0..=550 => 1000,
                                    551..=1200 => 2000,
                                    1201..=2500 => 5000,
                                    _ => 500,
                                };
                                this.update_setting(cx, |st| st.sample_interval_ms = next);
                            }))
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(if self.paused { p.warning } else { p.success }),
                            )
                            .child(
                                div()
                                    .text_color(p.text_secondary)
                                    .child(if self.paused {
                                        "En pausa".to_string()
                                    } else {
                                        format!("Actualiza cada {interval_label}")
                                    }),
                            ),
                    )
                    .child(
                        Button::new("sb-pause-btn")
                            .xsmall()
                            .ghost()
                            .cursor_pointer()
                            .icon(Icon::new(if self.paused {
                                IconName::Play
                            } else {
                                IconName::Pause
                            }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_pause(cx);
                            })),
                    )
                    .child(
                        h_flex()
                            .id("sb-admin-pill")
                            .h(px(22.))
                            .px_2()
                            .rounded_full()
                            .bg(if self.is_elevated {
                                p.accent.alpha(0.12)
                            } else {
                                p.card_bg
                            })
                            .border_1()
                            .border_color(if self.is_elevated {
                                p.accent.alpha(0.35)
                            } else {
                                p.card_border
                            })
                            .when(!self.is_elevated, |el| {
                                el.cursor_pointer()
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Err(err) = relaunch_as_admin() {
                                            this.settings_feedback = Some((false, err.to_string()));
                                            cx.notify();
                                        }
                                    }))
                            })
                            .items_center()
                            .gap_1()
                            .child(
                                Icon::new(IconName::Shield)
                                    .size(px(11.))
                                    .text_color(if self.is_elevated {
                                        p.accent
                                    } else {
                                        p.text_muted
                                    }),
                            )
                            .child(
                                div()
                                    .text_color(if self.is_elevated {
                                        p.accent
                                    } else {
                                        p.text_secondary
                                    })
                                    .child(if self.is_elevated {
                                        "Administrador"
                                    } else {
                                        "Estándar"
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }
    #[inline(never)]
    fn render_close_prompt_modal(&self, p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("close-prompt-backdrop")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.48))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.pending_close_prompt = false;
                cx.notify();
            }))
            .child(
                v_flex()
                    .id("close-prompt-dialog")
                    .w(px(430.))
                    .p_5()
                    .gap_4()
                    .rounded(px(12.))
                    .bg(p.popup_bg)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(card_shadow(p.is_dark))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(36.))
                                    .flex_shrink_0()
                                    .rounded(px(8.))
                                    .bg(p.accent.alpha(0.14))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Monitor)
                                            .size(px(18.))
                                            .text_color(p.accent),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_primary)
                                            .child("¿Cerrar la ventana de TaskPulse?"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child("Tienes un monitor flotante o barra compacta activos."),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .id("close-dont-ask")
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.close_prompt_dont_ask = !this.close_prompt_dont_ask;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .size(px(15.))
                                    .rounded(px(4.))
                                    .bg(if self.close_prompt_dont_ask {
                                        p.accent
                                    } else {
                                        transparent_black()
                                    })
                                    .border_1()
                                    .border_color(if self.close_prompt_dont_ask {
                                        p.accent
                                    } else {
                                        p.border_strong
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(self.close_prompt_dont_ask, |el| {
                                        el.child(
                                            Icon::new(IconName::Check)
                                                .size(px(11.))
                                                .text_color(rgb(0x0f172a)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child("No volver a preguntar"),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("btn-close-cancel")
                                    .small()
                                    .ghost()
                                    .label("Cancelar")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_close_prompt = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("btn-close-exit")
                                    .small()
                                    .secondary()
                                    .label("Salir de todos modos")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_close_prompt = false;
                                        if this.close_prompt_dont_ask {
                                            this.settings.ask_close_with_widgets = false;
                                            this.persist_settings();
                                        }
                                        this.quit_app(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-close-keep")
                                    .small()
                                    .primary()
                                    .label("Seguir ejecutando")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_close_prompt = false;
                                        this.settings.tray_keep_on_close = true;
                                        this.persist_settings();
                                        hide_main_window();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_confirm_kill_modal(
        &self,
        action: &PendingKillAction,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (title, body, confirm_label) = match action {
            PendingKillAction::Single { pid, name, .. } => (
                "Finalizar proceso".to_string(),
                format!(
                    "¿Deseas finalizar \"{name}\" (PID {pid})? Los cambios no guardados podrían perderse."
                ),
                "Finalizar proceso".to_string(),
            ),
            PendingKillAction::Tree { pid, name } => (
                "Finalizar árbol de procesos".to_string(),
                format!(
                    "¿Deseas finalizar \"{name}\" (PID {pid}) y todos sus procesos hijos?"
                ),
                "Finalizar árbol".to_string(),
            ),
            PendingKillAction::Group { name, pids } => (
                "Finalizar grupo de procesos".to_string(),
                format!(
                    "¿Deseas finalizar las {} instancias de \"{name}\"?",
                    pids.len()
                ),
                "Finalizar todo".to_string(),
            ),
        };

        div()
            .id("confirm-kill-backdrop")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.48))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, _, cx| {
                this.cancel_pending_kill(cx);
            }))
            .child(
                v_flex()
                    .id("confirm-kill-dialog")
                    .w(px(400.))
                    .p_5()
                    .gap_4()
                    .rounded(px(12.))
                    .bg(p.popup_bg)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow(card_shadow(p.is_dark))
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(36.))
                                    .flex_shrink_0()
                                    .rounded(px(8.))
                                    .bg(p.danger.alpha(0.14))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::TriangleAlert)
                                            .size(px(18.))
                                            .text_color(p.danger),
                                    ),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_0p5()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.text_primary)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child("Confirmación de seguridad activada"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(body),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("btn-cancel-kill")
                                    .small()
                                    .ghost()
                                    .cursor_pointer()
                                    .label("Cancelar")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cancel_pending_kill(cx);
                                    })),
                            )
                            .child(
                                Button::new("btn-confirm-kill")
                                    .small()
                                    .danger()
                                    .cursor_pointer()
                                    .icon(Icon::new(IconName::OctagonX))
                                    .label(confirm_label)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm_pending_kill(cx);
                                    })),
                            ),
                    ),
            )
    }
}

impl Render for MonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chart_visible = match self.active_tab {
            MonitorTab::Overview | MonitorTab::Performance | MonitorTab::History => true,
            MonitorTab::Processes => self.settings.show_process_strip || self.selected_pid.is_some(),
            _ => false,
        };
        if !self.paused
            && self.settings.smooth_60fps
            && self.settings.chart_fps_mode == "60"
            && chart_visible
        {
            window.request_animation_frame();
        }

        let p = self.palette();
        let viewport = window.viewport_size();
        let is_split_rail_tab = matches!(
            self.active_tab,
            MonitorTab::Overview | MonitorTab::Performance | MonitorTab::Components | MonitorTab::Settings
        );
        let action_bar = self.render_contextual_action_bar(p, cx);

        v_flex()
            .relative()
            .size_full()
            .track_focus(&self.focus_handle)
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.col_resize.is_some() {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.col_resize = None;
                        cx.notify();
                    } else {
                        this.update_col_resize(ev.position.x.as_f32(), cx);
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.col_resize.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.col_resize.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                if ev.keystroke.modifiers.control && key.eq_ignore_ascii_case("k") {
                    if this.cmd_palette_open {
                        this.close_command_palette(cx);
                    } else {
                        this.open_command_palette(window, cx);
                    }
                    cx.stop_propagation();
                } else if key.eq_ignore_ascii_case("escape") {
                    if this.cmd_palette_open {
                        this.close_command_palette(cx);
                    } else if this.pending_kill.is_some() {
                        this.cancel_pending_kill(cx);
                    } else if this.context_menu.is_some() {
                        this.close_context_menu(cx);
                    } else if this.service_context_menu.is_some() {
                        this.close_service_context_menu(cx);
                    }
                } else if this.active_tab == MonitorTab::History
                    && !this.cmd_palette_open
                    && this.pending_kill.is_none()
                    && this.context_menu.is_none()
                    && this.service_context_menu.is_none()
                {
                    let rows = this.build_history_process_rows(this.history_window_secs);
                    if !rows.is_empty() {
                        if key.eq_ignore_ascii_case("up") || key.eq_ignore_ascii_case("arrowup") {
                            let next = this
                                .history_selected_idx
                                .map(|i| i.saturating_sub(1))
                                .unwrap_or(0);
                            this.history_selected_idx = Some(next.min(rows.len() - 1));
                            cx.notify();
                            cx.stop_propagation();
                        } else if key.eq_ignore_ascii_case("down")
                            || key.eq_ignore_ascii_case("arrowdown")
                        {
                            let next = this
                                .history_selected_idx
                                .map(|i| (i + 1).min(rows.len() - 1))
                                .unwrap_or(0);
                            this.history_selected_idx = Some(next);
                            cx.notify();
                            cx.stop_propagation();
                        } else if key.eq_ignore_ascii_case("enter")
                            && let Some(sel) = this.history_selected_idx
                            && let Some(row) = rows.get(sel)
                        {
                            let alive = this
                                .snapshot
                                .processes
                                .iter()
                                .any(|pr| pr.pid == row.pid);
                            if alive {
                                this.jump_to_process_details(row.pid, cx);
                            } else {
                                let name = row.name.clone();
                                this.active_tab = MonitorTab::Processes;
                                this.global_query = name.clone();
                                this.global_search_input.update(cx, |st, cx| {
                                    st.set_value(name, window, cx);
                                });
                                this.rebuild_all_filters();
                                cx.notify();
                            }
                            cx.stop_propagation();
                        }
                    }
                }
            }))
            .font_family("Segoe UI Variable")
            .bg(p.shell_bg)
            .text_color(p.text_primary)
            .child(self.render_top_title_bar(window, p, cx))
            .child(
                h_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_glass_sidebar(p, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .when_some(self.active_alert.as_ref(), |col, (is_crit, msg)| {
                                let tone = if *is_crit { p.danger } else { p.warning };
                                col.child(
                                    h_flex()
                                        .w_full()
                                        .px_3p5()
                                        .py_1p5()
                                        .bg(tone.alpha(0.16))
                                        .border_b_1()
                                        .border_color(tone.alpha(0.42))
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            h_flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Icon::new(IconName::TriangleAlert)
                                                        .size(px(14.))
                                                        .text_color(tone),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(tone)
                                                        .child(msg.clone()),
                                                ),
                                        )
                                        .child(
                                            Button::new("btn-dismiss-alert")
                                                .xsmall()
                                                .ghost()
                                                .icon(Icon::new(IconName::X))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.dismiss_alert(cx);
                                                })),
                                        ),
                                )
                            })
                            .when_some(action_bar, |col, bar| col.child(bar))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .w_full()
                                    .min_h_0()
                                    .overflow_hidden()
                                    .when(!is_split_rail_tab, |el| {
                                        el.mx_2p5()
                                            .mb_2()
                                            .rounded(px(12.))
                                            .bg(p.layer_bg)
                                            .border_1()
                                            .border_color(p.card_border)
                                    })
                                    .child(match self.active_tab {
                                        MonitorTab::Overview => {
                                            self.render_dashboard(p, cx).into_any_element()
                                        }
                                        MonitorTab::Processes => {
                                            self.render_processes(p, viewport.width.as_f32(), cx)
                                                .into_any_element()
                                        }
                                        MonitorTab::Performance => {
                                            self.render_performance(p, cx).into_any_element()
                                        }
                                        MonitorTab::Services => {
                                            self.render_services(p, cx).into_any_element()
                                        }
                                        MonitorTab::Startup => {
                                            self.render_startup(p, cx).into_any_element()
                                        }
                                        MonitorTab::Connections => {
                                            self.render_connections(p, cx).into_any_element()
                                        }
                                        MonitorTab::FileLocks => {
                                            self.render_file_locks(p, cx).into_any_element()
                                        }
                                        MonitorTab::History => {
                                            self.render_history(p, cx).into_any_element()
                                        }
                                        MonitorTab::Components => {
                                            self.render_components(p, cx).into_any_element()
                                        }
                                        MonitorTab::Settings => {
                                            self.render_settings(p, cx).into_any_element()
                                        }
                                        MonitorTab::About => {
                                            self.render_about(p, cx).into_any_element()
                                        }
                                    }),
                            ),
                    ),
            )
            .when(self.settings.show_status_bar, |root| {
                root.child(self.render_status_bar(p, cx))
            })
            .when(self.cmd_palette_open, |root| {
                root.child(self.render_command_palette(p, cx))
            })
            .when_some(self.context_menu.as_ref(), |root, menu| {
                root.child(self.render_context_menu_overlay(menu, viewport, p, cx))
            })
            .when_some(self.service_context_menu.as_ref(), |root, menu| {
                root.child(self.render_service_context_menu_overlay(menu, viewport, p, cx))
            })
            .when(self.pending_close_prompt, |root| {
                root.child(self.render_close_prompt_modal(p, cx))
            })
            .when_some(self.pending_kill.as_ref(), |root, action| {
                root.child(self.render_confirm_kill_modal(action, p, cx))
            })
    }
}

fn build_process_name_map(processes: &[ProcessEntry]) -> HashMap<u32, String> {
    processes
        .iter()
        .map(|p| (p.pid, p.name.clone()))
        .collect()
}
