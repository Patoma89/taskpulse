mod about_view;
mod charts;
mod components_view;
mod connections_view;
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

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, Sizable as _, Theme, ThemeMode, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use monitor_core::format::{format_bytes, format_uptime, set_decimal_byte_units};
use monitor_core::{
    AppSettings, CURRENT_VERSION, ConnectionEntry, FileLocker, NvmeSmartInfo, PawnIoState, ProcessDetails,
    ProcessEntry, ProcessPriority, ProcessRule, ServiceEntry, ServiceStartMode, SortColumn,
    SortOrder, StartupEntry, SystemMonitor, SystemSnapshot, TrayController, TrayEvent, TrayWorkArea,
    UpdateCheckOutcome, UpdateReleaseInfo, check_for_updates, delete_service,
    download_and_prepare_update, download_pawnio_modules, export_settings_backup,
    filter_and_sort_processes, find_file_lockers, hide_main_window, import_settings_json,
    inspect_process_details, is_autostart_enabled, is_process_elevated, is_taskmgr_replaced,
    launch_update_swapper, list_connections, list_services, list_startup_items, load_settings,
    open_url, open_windows_task_manager, pawnio_status, read_nvme_smart, reconnect_pawnio,
    relaunch_as_admin, restart_service, reveal_in_explorer, save_settings, set_autostart_enabled,
    set_efficiency_mode, set_pawnio_enabled, set_process_priority, set_process_suspended,
    set_service_start_mode, set_startup_enabled, set_taskmgr_replaced, show_main_window,
    start_service, stop_service, terminate_pids, terminate_process, terminate_process_tree,
    toggle_main_window,
};
use tray_popup::{TrayHoverView, TrayQuickPanelView, TraySharedState, popup_bounds_above_taskbar};

use icon_cache::ProcessIconCache;
pub use palette::BackdropMode;
use palette::{AccentPreset, UiPalette, card_shadow, format_thousands, tabular_nums};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorTab {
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

    pub fn all() -> [Self; 10] {
        [
            Self::Processes,
            Self::Performance,
            Self::Services,
            Self::Startup,
            Self::Connections,
            Self::History,
            Self::Components,
            Self::FileLocks,
            Self::Settings,
            Self::About,
        ]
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
    },
    SingleProcess(ProcessEntry),
    GroupChild {
        proc_entry: ProcessEntry,
    },
}

pub struct MonitorView {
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
    show_pc_panel: bool,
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
    expanded_groups: HashSet<String>,
    sort_by: SortColumn,
    sort_order: SortOrder,
    filtered_processes: Vec<ProcessEntry>,
    display_rows: Vec<ProcessRow>,
    selected_pid: Option<u32>,
    selected_proc_cpu_history: VecDeque<f32>,
    selected_proc_details: Option<(u32, ProcessDetails)>,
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
    selected_service: Option<String>,
    service_feedback: Option<(bool, String)>,
    service_context_menu: Option<ServiceContextMenu>,
    editing_service_note: Option<String>,
    service_note_input: Entity<InputState>,
    service_list_scroll: UniformListScrollHandle,

    // Startup state
    startup_items: Vec<StartupEntry>,
    filtered_startup: Vec<StartupEntry>,
    startup_feedback: Option<(bool, String)>,
    startup_list_scroll: UniformListScrollHandle,

    // Connections state
    connections: Vec<ConnectionEntry>,
    filtered_connections: Vec<ConnectionEntry>,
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
    tray_hover_win: Option<(AnyWindowHandle, Entity<TrayHoverView>)>,
    tray_quick_win: Option<(AnyWindowHandle, Entity<TrayQuickPanelView>)>,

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

        let initial_hist_cap = ((settings.history_retention_mins as usize) * 60).clamp(60, 1800);
        let mut monitor = SystemMonitor::new(initial_hist_cap);
        monitor.set_record_history(settings.record_history_enabled);
        let initial_snapshot = monitor.sample();
        let monitor = Arc::new(Mutex::new(monitor));

        let services = list_services();
        let startup_items = list_startup_items();

        let mut icon_cache = ProcessIconCache::default();
        icon_cache.warm_paths(
            initial_snapshot
                .processes
                .iter()
                .filter_map(|p| p.exe_path.as_deref())
                .chain(startup_items.iter().filter_map(|s| s.exe_path.as_deref())),
            64,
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

        let mut active_tab = MonitorTab::Processes;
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
        let connections = list_connections(&process_names);

        let sampler_monitor = Arc::clone(&monitor);
        let initial_sample_period_secs = (settings.sample_interval_ms as f32 / 1000.0).max(0.25);
        let mut next_sleep_ms = settings.sample_interval_ms.clamp(250, 10_000);
        let sampler_task = cx.spawn(async move |this, cx| {
            loop {
                let (paused, interval_ms) = this
                    .read_with(cx, |view, _| {
                        (view.paused, view.settings.sample_interval_ms.clamp(250, 10_000))
                    })
                    .unwrap_or((true, 1000));

                cx.background_executor()
                    .timer(Duration::from_millis(next_sleep_ms.min(interval_ms)))
                    .await;

                if paused {
                    next_sleep_ms = interval_ms;
                    continue;
                }

                let sample_start = Instant::now();
                let monitor_bg = Arc::clone(&sampler_monitor);
                let next_snapshot = cx
                    .background_executor()
                    .spawn(async move {
                        let mut guard = monitor_bg.lock().unwrap_or_else(|e| e.into_inner());
                        guard.sample()
                    })
                    .await;
                let sample_elapsed_ms = sample_start.elapsed().as_millis() as u64;
                next_sleep_ms = interval_ms.saturating_sub(sample_elapsed_ms).max(50);

                let update_res = this.update(cx, |view, cx| {
                    view.apply_snapshot(next_snapshot);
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
        let disk_smart = read_nvme_smart();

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
                        MonitorTab::Performance | MonitorTab::History => true,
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
            show_pc_panel,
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
            expanded_groups: HashSet::new(),
            sort_by: SortColumn::Cpu,
            sort_order: SortOrder::Descending,
            filtered_processes: Vec::new(),
            display_rows: Vec::new(),
            selected_pid: None,
            selected_proc_cpu_history: VecDeque::with_capacity(30),
            selected_proc_details: None,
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
            selected_service: None,
            service_feedback: None,
            service_context_menu: None,
            editing_service_note: None,
            service_note_input,
            service_list_scroll: UniformListScrollHandle::new(),
            startup_items,
            filtered_startup: Vec::new(),
            startup_feedback: None,
            startup_list_scroll: UniformListScrollHandle::new(),
            connections,
            filtered_connections: Vec::new(),
            connection_list_scroll: UniformListScrollHandle::new(),
            file_lock_input,
            file_lockers: initial_lockers,
            file_lock_status: initial_lock_status,
            history_window_secs: 300,
            history_metric: HistoryMetric::Cpu,
            history_overlay: Some(HistoryMetric::Memory),
            history_table_mode: HistoryTableMode::Moment,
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
            tray_hover_win: None,
            tray_quick_win: None,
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
        view.sync_tray_metrics(cx);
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
        UiPalette::for_mode(self.is_dark, self.backdrop_mode, self.accent)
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
        let mut guard = self.monitor.lock().unwrap_or_else(|e| e.into_inner());
        guard.set_record_history(rec);
        guard.set_history_capacity(cap);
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
            24,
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
            let exe = proc_entry.exe_path.clone();
            self.selected_proc_details = Some((
                pid,
                inspect_process_details(pid, exe.as_deref(), &self.snapshot.processes),
            ));
        }

        self.rebuild_filtered_processes();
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
        self.close_tray_hover(cx);
        self.close_tray_quick(cx);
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
            .take(30)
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
            .take(30)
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
                .take(30)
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
                .take(30)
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
            .take(30)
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
            .map(|pr| (pr.name.clone(), pr.cpu_percent))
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

    pub(crate) fn set_dark_mode(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_dark = dark;
        let next_mode = if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(next_mode, Some(window), cx);
        self.persist_settings();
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
        window.set_background_appearance(backdrop.to_window_appearance());
        self.persist_settings();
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
                SortColumn::Name | SortColumn::Pid | SortColumn::Status => SortOrder::Ascending,
                SortColumn::Cpu | SortColumn::Memory | SortColumn::Disk => SortOrder::Descending,
            };
        }
        self.rebuild_filtered_processes();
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
                self.grouped_view = self.settings.grouped_processes;
                self.show_pc_panel = self.settings.show_pc_panel;
                self.starred_processes = self
                    .settings
                    .starred_processes
                    .iter()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                Theme::change(
                    if self.is_dark {
                        ThemeMode::Dark
                    } else {
                        ThemeMode::Light
                    },
                    Some(window),
                    cx,
                );
                window.set_background_appearance(self.backdrop_mode.to_window_appearance());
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
        self.grouped_view = self.settings.grouped_processes;
        self.show_pc_panel = self.settings.show_pc_panel;
        self.starred_processes.clear();
        self.apply_runtime_settings();
        Theme::change(
            if self.is_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(window),
            cx,
        );
        window.set_background_appearance(self.backdrop_mode.to_window_appearance());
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

    pub(crate) fn toggle_startup_item(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(entry) = self.startup_items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let next = !entry.enabled;
        match set_startup_enabled(&entry, next) {
            Ok(()) => {
                self.startup_feedback = Some((
                    true,
                    format!(
                        "'{}' {} en el inicio.",
                        entry.name,
                        if next { "habilitado" } else { "deshabilitado" }
                    ),
                ));
                self.refresh_startup(cx);
            }
            Err(err) => {
                self.startup_feedback = Some((false, err.to_string()));
                cx.notify();
            }
        }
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
        let mut items = filter_and_sort_processes(
            &self.snapshot.processes,
            &self.global_query,
            self.sort_by,
            self.sort_order,
        );
        if self.active_only {
            items.retain(|p| p.cpu_percent >= 0.05 || p.total_disk_bytes() > 0);
        }
        self.filtered_processes = items;
        self.rebuild_display_rows();
    }

    fn rebuild_display_rows(&mut self) {
        if !self.grouped_view {
            self.display_rows = self
                .filtered_processes
                .iter()
                .cloned()
                .map(ProcessRow::SingleProcess)
                .collect();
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
            let key = proc_entry.name.to_ascii_lowercase();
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
                    name: proc_entry.name.clone(),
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
                });
                if expanded {
                    for item in bucket.items.into_iter() {
                        rows.push(ProcessRow::GroupChild {
                            proc_entry: item,
                        });
                    }
                }
            }
        }
        self.display_rows = rows;
    }

    fn rebuild_filtered_services(&mut self) {
        let needle = self.global_query.trim().to_lowercase();
        let pinned = &self.settings.pinned_services;
        self.filtered_services = self
            .services
            .iter()
            .filter(|svc| {
                if needle.is_empty() {
                    return true;
                }
                svc.display_name.to_lowercase().contains(&needle)
                    || svc.name.to_lowercase().contains(&needle)
                    || svc.description.to_lowercase().contains(&needle)
                    || svc.pid.is_some_and(|p| p.to_string().contains(&needle))
            })
            .cloned()
            .collect();
        self.filtered_services.sort_by(|a, b| {
            let a_pin = pinned.contains(&a.name.to_ascii_lowercase());
            let b_pin = pinned.contains(&b.name.to_ascii_lowercase());
            b_pin
                .cmp(&a_pin)
                .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
        });
    }

    fn rebuild_filtered_startup(&mut self) {
        let needle = self.global_query.trim().to_lowercase();
        self.filtered_startup = self
            .startup_items
            .iter()
            .filter(|item| {
                if needle.is_empty() {
                    return true;
                }
                item.name.to_lowercase().contains(&needle)
                    || item.command.to_lowercase().contains(&needle)
                    || item.location.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
    }

    fn rebuild_filtered_connections(&mut self) {
        let needle = self.global_query.trim().to_lowercase();
        self.filtered_connections = self
            .connections
            .iter()
            .filter(|conn| {
                if needle.is_empty() {
                    return true;
                }
                conn.protocol.label().to_lowercase().contains(&needle)
                    || conn.local_addr.to_lowercase().contains(&needle)
                    || conn.local_port.to_string().contains(&needle)
                    || conn.remote_addr.to_lowercase().contains(&needle)
                    || conn.remote_port.to_string().contains(&needle)
                    || conn.state.to_lowercase().contains(&needle)
                    || conn.pid.to_string().contains(&needle)
                    || conn.process_name.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect();
    }

    /// Custom frameless titlebar: `WindowControlArea::Drag` ONLY wraps empty drag spaces
    /// so clicks on the centered search box, skin/theme toggle, and backdrop button are never swallowed.
    fn render_top_title_bar(
        &self,
        window: &Window,
        p: UiPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let maximized = window.is_maximized();
        let show_search = matches!(
            self.active_tab,
            MonitorTab::Processes
                | MonitorTab::Services
                | MonitorTab::Startup
                | MonitorTab::Connections
        );

        h_flex()
            .w_full()
            .h(px(38.))
            .flex_shrink_0()
            .pl_3p5()
            .pr_1()
            .items_center()
            .bg(p.shell_bg)
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .gap_2()
                    .pr_3()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(px(22.))
                            .rounded(px(6.))
                            .bg(p.accent.alpha(0.18))
                            .border_1()
                            .border_color(p.accent.alpha(0.35))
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
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .when(show_search, |bar| {
                bar.child(
                    div()
                        .w(px(320.))
                        .flex_shrink_0()
                        .child(Input::new(&self.global_search_input)),
                )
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
                        Button::new("tb-backdrop")
                            .xsmall()
                            .ghost()
                            .cursor_pointer()
                            .icon(Icon::new(IconName::Layers))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cycle_backdrop(window, cx);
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
                                    .window_control_area(WindowControlArea::Min)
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
                                    .window_control_area(WindowControlArea::Max)
                                    .hover(move |s| s.bg(p.surface_hover))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(|_, window, _| window.zoom_window())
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
                                    .window_control_area(WindowControlArea::Close)
                                    .hover(move |s| s.bg(p.danger.alpha(0.85)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if this.settings.tray_show_icon && this.settings.tray_keep_on_close {
                                            hide_main_window();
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
    }

    fn render_top_nav_bar(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .w_full()
            .h(px(38.))
            .flex_shrink_0()
            .px_3p5()
            .bg(p.shell_bg)
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .gap_1p5()
                    .children(MonitorTab::all().into_iter().map(|tab| {
                        let active = self.active_tab == tab;
                        v_flex()
                            .id(("top-tab", tab as usize))
                            .h_full()
                            .px_2p5()
                            .justify_center()
                            .items_center()
                            .relative()
                            .cursor_pointer()
                            .rounded(px(6.))
                            .hover(move |s| s.bg(p.nav_active_bg))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_tab(tab, cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(13.))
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
                            .when(active, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .bottom(px(3.))
                                        .w(px(18.))
                                        .h(px(2.5))
                                        .rounded_full()
                                        .bg(p.accent),
                                )
                            })
                    })),
            )
            .child(self.render_tab_quick_actions(p, cx))
    }

    fn render_tab_quick_actions(&self, _p: UiPalette, cx: &mut Context<Self>) -> AnyElement {
        match self.active_tab {
            MonitorTab::Processes => h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    Button::new("qa-grouped")
                        .xsmall()
                        .with_variant(if self.grouped_view {
                            gpui_kit::component::button::ButtonVariant::Primary
                        } else {
                            gpui_kit::component::button::ButtonVariant::Ghost
                        })
                        .icon(Icon::new(IconName::Layers))
                        .label(if self.grouped_view { "Agrupado" } else { "Lista" })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.toggle_grouped_view(cx);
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

    fn render_status_bar(&self, p: UiPalette, cx: &mut Context<Self>) -> impl IntoElement {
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
            .bg(p.shell_bg)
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
            MonitorTab::Performance | MonitorTab::History => true,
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
            MonitorTab::Performance | MonitorTab::Components | MonitorTab::Settings
        );

        v_flex()
            .relative()
            .size_full()
            .font_family("Segoe UI Variable")
            .bg(p.shell_bg)
            .text_color(p.text_primary)
            .child(self.render_top_title_bar(window, p, cx))
            .child(self.render_top_nav_bar(p, cx))
            .child(
                v_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_hidden()
                    .when(!is_split_rail_tab, |el| {
                        el.mx_2()
                            .mb_1p5()
                            .rounded(px(10.))
                            .bg(p.layer_bg)
                            .border_1()
                            .border_color(p.card_border)
                    })
                    .child(match self.active_tab {
                        MonitorTab::Processes => {
                            self.render_processes(p, cx).into_any_element()
                        }
                        MonitorTab::Performance => {
                            self.render_performance(p, cx).into_any_element()
                        }
                        MonitorTab::Services => {
                            self.render_services(p, cx).into_any_element()
                        }
                        MonitorTab::Startup => self.render_startup(p, cx).into_any_element(),
                        MonitorTab::Connections => {
                            self.render_connections(p, cx).into_any_element()
                        }
                        MonitorTab::FileLocks => {
                            self.render_file_locks(p, cx).into_any_element()
                        }
                        MonitorTab::History => self.render_history(p, cx).into_any_element(),
                        MonitorTab::Components => {
                            self.render_components(p, cx).into_any_element()
                        }
                        MonitorTab::Settings => self.render_settings(p, cx).into_any_element(),
                        MonitorTab::About => self.render_about(p, cx).into_any_element(),
                    }),
            )
            .when(self.settings.show_status_bar, |root| {
                root.child(self.render_status_bar(p, cx))
            })
            .when_some(self.context_menu.as_ref(), |root, menu| {
                root.child(self.render_context_menu_overlay(menu, viewport, p, cx))
            })
            .when_some(self.service_context_menu.as_ref(), |root, menu| {
                root.child(self.render_service_context_menu_overlay(menu, viewport, p, cx))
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
