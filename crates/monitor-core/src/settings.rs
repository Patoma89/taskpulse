use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcessRule {
    pub process_name: String,
    pub priority: String,
    pub efficiency_mode: bool,
}

/// Persistent user preferences for TaskPulse stored in `%LOCALAPPDATA%\RustyTasks\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub dark_mode: bool,
    pub theme_mode: String,
    pub backdrop: String,
    pub accent: String,
    pub glass_opacity: u8,
    pub glass_theme: String,
    pub sidebar_collapsed: bool,
    pub process_view_mode: String,
    pub badge_32bit: bool,
    pub badge_not_responding: bool,
    pub badge_signature: bool,
    pub badge_admin_shield: bool,
    pub pause_sort_on_hover: bool,
    pub show_starred_only: bool,
    pub hide_system_processes: bool,
    pub show_signature_col: bool,
    pub ask_close_with_widgets: bool,
    pub persist_history_to_disk: bool,
    pub pause_on_display_off: bool,
    pub treemap_mode: String,
    pub dismissed_pc_hint: bool,
    pub sample_interval_ms: u64,
    pub smooth_60fps: bool,
    pub grouped_processes: bool,
    pub show_pc_panel: bool,

    // UI & layout preferences
    pub compact_density: bool,
    pub ui_scale_pct: u32,
    pub font_size_px: u32,
    pub show_process_strip: bool,
    pub show_status_bar: bool,
    pub show_chart_grid: bool,
    pub confirm_end_task: bool,
    pub history_retention_mins: u32,

    // Permissions & OS integration
    pub run_as_admin_on_startup: bool,
    pub kernel_sensors_enabled: bool,

    // Animations & Rendering
    pub window_transitions_enabled: bool,
    pub ui_animations_enabled: bool,
    pub chart_fps_mode: String,
    pub hardware_acceleration: bool,
    pub render_gpu: String,

    // Data & History granularity
    pub minimized_interval_secs: u64,
    pub release_mem_hidden_mins: u32,
    pub byte_unit_mode: String,
    pub net_speed_unit: String,
    pub record_history_enabled: bool,
    pub history_procs_per_frame: usize,
    pub rec_cpu_detail: bool,
    pub rec_sensors: bool,
    pub rec_memory_detail: bool,
    pub rec_system_counts: bool,
    pub rec_per_disk: bool,
    pub rec_per_net: bool,
    pub rec_per_gpu: bool,
    pub rec_battery: bool,
    pub rec_proc_disk: bool,
    pub rec_proc_net: bool,
    pub rec_proc_gpu: bool,

    // AI Access
    pub ai_mcp_enabled: bool,

    // Updates
    pub auto_check_updates: bool,
    pub notify_updates: bool,
    pub show_changelog_after_update: bool,
    pub update_channel: String,
    pub download_source: String,
    pub star_reminder_enabled: bool,

    // Components: System Tray
    pub tray_show_icon: bool,
    pub tray_icon_style: String,
    pub tray_hover_card: bool,
    pub tray_right_click_mode: String,
    pub tray_keep_on_close: bool,
    pub tray_reopen_mode: String,
    pub tray_bg_interval_secs: u64,

    // Components: Desktop & Taskbar widgets
    pub desktop_widget_enabled: bool,
    pub desktop_widget_always_on_top: bool,
    pub desktop_widget_opacity: u8,
    pub taskbar_monitor_enabled: bool,
    pub taskbar_monitor_style: String,

    // Components: Thresholds (wired live into metric cells & Umbrales table)
    pub heat_highlighting_enabled: bool,
    pub threshold_cpu_warn: u32,
    pub threshold_cpu_crit: u32,
    pub threshold_cpu_temp_warn: u32,
    pub threshold_cpu_temp_crit: u32,
    pub threshold_mem_warn: u32,
    pub threshold_mem_crit: u32,
    pub threshold_gpu_warn: u32,
    pub threshold_gpu_crit: u32,
    pub threshold_gpu_temp_warn: u32,
    pub threshold_gpu_temp_crit: u32,
    pub threshold_disk_temp_warn: u32,
    pub threshold_disk_temp_crit: u32,
    pub threshold_duration_secs: u32,

    // Rules, starred items & service annotations
    pub process_rules: Vec<ProcessRule>,
    pub pinned_services: Vec<String>,
    pub service_notes: HashMap<String, String>,
    pub starred_processes: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            theme_mode: "dark".to_string(),
            backdrop: "acrylic".to_string(),
            accent: "cyan".to_string(),
            glass_opacity: 45,
            glass_theme: "obsidian".to_string(),
            sidebar_collapsed: false,
            process_view_mode: "grouped".to_string(),
            badge_32bit: true,
            badge_not_responding: true,
            badge_signature: true,
            badge_admin_shield: true,
            pause_sort_on_hover: true,
            show_starred_only: false,
            hide_system_processes: false,
            show_signature_col: false,
            ask_close_with_widgets: true,
            persist_history_to_disk: true,
            pause_on_display_off: true,
            treemap_mode: "cpu".to_string(),
            dismissed_pc_hint: false,
            sample_interval_ms: 1000,
            smooth_60fps: true,
            grouped_processes: true,
            show_pc_panel: true,

            compact_density: false,
            ui_scale_pct: 100,
            font_size_px: 13,
            show_process_strip: true,
            show_status_bar: true,
            show_chart_grid: true,
            confirm_end_task: false,
            history_retention_mins: 15,

            run_as_admin_on_startup: false,
            kernel_sensors_enabled: false,

            window_transitions_enabled: true,
            ui_animations_enabled: true,
            chart_fps_mode: "60".to_string(),
            hardware_acceleration: true,
            render_gpu: "auto".to_string(),

            minimized_interval_secs: 5,
            release_mem_hidden_mins: 10,
            byte_unit_mode: "binary".to_string(),
            net_speed_unit: "MB/s".to_string(),
            record_history_enabled: true,
            history_procs_per_frame: 20,
            rec_cpu_detail: true,
            rec_sensors: true,
            rec_memory_detail: true,
            rec_system_counts: true,
            rec_per_disk: true,
            rec_per_net: true,
            rec_per_gpu: true,
            rec_battery: true,
            rec_proc_disk: true,
            rec_proc_net: true,
            rec_proc_gpu: true,

            ai_mcp_enabled: false,

            auto_check_updates: true,
            notify_updates: true,
            show_changelog_after_update: true,
            update_channel: "stable".to_string(),
            download_source: "github".to_string(),
            star_reminder_enabled: true,

            tray_show_icon: true,
            tray_icon_style: "app".to_string(),
            tray_hover_card: true,
            tray_right_click_mode: "quick_panel".to_string(),
            tray_keep_on_close: false,
            tray_reopen_mode: "current".to_string(),
            tray_bg_interval_secs: 5,

            desktop_widget_enabled: false,
            desktop_widget_always_on_top: true,
            desktop_widget_opacity: 90,
            taskbar_monitor_enabled: false,
            taskbar_monitor_style: "compact".to_string(),

            heat_highlighting_enabled: true,
            threshold_cpu_warn: 80,
            threshold_cpu_crit: 95,
            threshold_cpu_temp_warn: 80,
            threshold_cpu_temp_crit: 95,
            threshold_mem_warn: 80,
            threshold_mem_crit: 95,
            threshold_gpu_warn: 80,
            threshold_gpu_crit: 95,
            threshold_gpu_temp_warn: 80,
            threshold_gpu_temp_crit: 95,
            threshold_disk_temp_warn: 70,
            threshold_disk_temp_crit: 85,
            threshold_duration_secs: 0,

            process_rules: Vec::new(),
            pinned_services: Vec::new(),
            service_notes: HashMap::new(),
            starred_processes: Vec::new(),
        }
    }
}

pub fn settings_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data)
            .join("RustyTasks")
            .join("settings.json")
    } else {
        PathBuf::from("rustytasks-settings.json")
    }
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_settings(settings: &AppSettings) -> Result<()> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("No se pudo crear {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(settings)?;
    std::fs::write(&path, json).with_context(|| format!("No se pudo guardar {}", path.display()))
}

pub fn serialize_settings_json(settings: &AppSettings) -> String {
    serde_json::to_string_pretty(settings).unwrap_or_default()
}

pub fn export_settings_backup(settings: &AppSettings) -> Result<PathBuf> {
    let base = settings_path();
    let target = base
        .parent()
        .map(|p| p.join("taskpulse-backup.json"))
        .unwrap_or_else(|| PathBuf::from("taskpulse-backup.json"));
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("No se pudo crear {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(settings)?;
    std::fs::write(&target, json)
        .with_context(|| format!("No se pudo escribir respaldo en {}", target.display()))?;
    Ok(target)
}

pub fn import_settings_json(raw: &str) -> Result<AppSettings> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        anyhow::bail!("El portapapeles está vacío o no contiene configuración JSON.");
    }
    serde_json::from_str::<AppSettings>(trimmed)
        .context("El contenido del portapapeles no es un JSON válido de TaskPulse.")
}
