use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, BoxShadow, ClickEvent, FontFeatures, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
    WindowBackgroundAppearance, div, hsla, point, px, rgb,
};

/// Window backdrop material selectable at runtime on Windows 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropMode {
    Acrylic,
    Mica,
    MicaAlt,
    Glass,
    Opaque,
}

impl BackdropMode {
    pub fn all() -> [Self; 5] {
        [
            Self::Acrylic,
            Self::Mica,
            Self::MicaAlt,
            Self::Glass,
            Self::Opaque,
        ]
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "mica" => Self::Mica,
            "mica_alt" => Self::MicaAlt,
            "glass" => Self::Glass,
            "opaque" => Self::Opaque,
            _ => Self::Acrylic,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Acrylic => "acrylic",
            Self::Mica => "mica",
            Self::MicaAlt => "mica_alt",
            Self::Glass => "glass",
            Self::Opaque => "opaque",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Acrylic => Self::Mica,
            Self::Mica => Self::MicaAlt,
            Self::MicaAlt => Self::Glass,
            Self::Glass => Self::Opaque,
            Self::Opaque => Self::Acrylic,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Acrylic => "Acrylic",
            Self::Mica => "Mica",
            Self::MicaAlt => "Mica Alt",
            Self::Glass => "Glass",
            Self::Opaque => "Sólido",
        }
    }

    pub fn to_window_appearance(self) -> WindowBackgroundAppearance {
        match self {
            // MicaBackdrop clears the DXGI premultiplied alpha target to [0,0,0,0]
            // without triggering legacy SWCA blur, letting DWM DWMSBT_TRANSIENTWINDOW
            // render genuine Windows 11 Acrylic.
            Self::Acrylic => WindowBackgroundAppearance::MicaBackdrop,
            Self::Mica => WindowBackgroundAppearance::MicaBackdrop,
            Self::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            Self::Glass => WindowBackgroundAppearance::Transparent,
            Self::Opaque => WindowBackgroundAppearance::Opaque,
        }
    }

    pub fn to_dwm_kind(self) -> monitor_core::DwmBackdropKind {
        match self {
            Self::Acrylic => monitor_core::DwmBackdropKind::Acrylic,
            Self::Mica => monitor_core::DwmBackdropKind::Mica,
            Self::MicaAlt => monitor_core::DwmBackdropKind::MicaAlt,
            Self::Glass => monitor_core::DwmBackdropKind::Transparent,
            Self::Opaque => monitor_core::DwmBackdropKind::None,
        }
    }
}

/// Curated glass tint preset for the Glass Command Center.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassTheme {
    Obsidian,
    Midnight,
    Frosted,
    Amoled,
}

impl GlassTheme {
    pub fn all() -> [Self; 4] {
        [Self::Obsidian, Self::Midnight, Self::Frosted, Self::Amoled]
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "midnight" => Self::Midnight,
            "frosted" => Self::Frosted,
            "amoled" => Self::Amoled,
            _ => Self::Obsidian,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Obsidian => "obsidian",
            Self::Midnight => "midnight",
            Self::Frosted => "frosted",
            Self::Amoled => "amoled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Midnight => "Midnight",
            Self::Frosted => "Frosted",
            Self::Amoled => "AMOLED",
        }
    }
}

/// User-selectable primary UI accent preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentPreset {
    Cyan,
    Blue,
    Violet,
    Emerald,
    Amber,
}

impl AccentPreset {
    pub fn all() -> [Self; 5] {
        [
            Self::Cyan,
            Self::Blue,
            Self::Violet,
            Self::Emerald,
            Self::Amber,
        ]
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "blue" => Self::Blue,
            "violet" => Self::Violet,
            "emerald" => Self::Emerald,
            "amber" => Self::Amber,
            _ => Self::Cyan,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Violet => "violet",
            Self::Emerald => "emerald",
            Self::Amber => "amber",
        }
    }

    pub fn color(self, is_dark: bool) -> Hsla {
        match (self, is_dark) {
            (Self::Cyan, true) => rgb(0x38bdf8).into(),
            (Self::Cyan, false) => rgb(0x0369a1).into(),
            (Self::Blue, true) => rgb(0x60a5fa).into(),
            (Self::Blue, false) => rgb(0x1d4ed8).into(),
            (Self::Violet, true) => rgb(0xa78bfa).into(),
            (Self::Violet, false) => rgb(0x6d28d9).into(),
            (Self::Emerald, true) => rgb(0x34d399).into(),
            (Self::Emerald, false) => rgb(0x047857).into(),
            (Self::Amber, true) => rgb(0xfbbf24).into(),
            (Self::Amber, false) => rgb(0xb45309).into(),
        }
    }
}

/// Fluent / WinUI 3 inspired neutral-graphite glass palette for RustyTasks.
#[derive(Clone, Copy)]
pub struct UiPalette {
    pub is_dark: bool,
    pub shell_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub canvas_bg: Hsla,
    pub layer_bg: Hsla,
    pub surface: Hsla,
    pub surface_elevated: Hsla,
    pub surface_hover: Hsla,
    pub surface_selected: Hsla,
    pub card_bg: Hsla,
    pub card_border: Hsla,
    pub plot_bg: Hsla,
    pub plot_border: Hsla,
    pub grid_line: Hsla,
    pub nav_active_bg: Hsla,
    pub popup_bg: Hsla,
    pub track_bg: Hsla,
    pub border_subtle: Hsla,
    pub border_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub heat_cell: Hsla,
    pub cpu: Hsla,
    pub memory: Hsla,
    pub disk: Hsla,
    pub network: Hsla,
    pub gpu: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

impl UiPalette {
    pub fn for_mode(is_dark: bool, backdrop: BackdropMode, accent: AccentPreset) -> Self {
        Self::for_config(is_dark, backdrop, accent, 45, GlassTheme::Obsidian)
    }

    pub fn for_config(
        is_dark: bool,
        backdrop: BackdropMode,
        accent: AccentPreset,
        glass_opacity: u8,
        theme: GlassTheme,
    ) -> Self {
        let translucent = backdrop != BackdropMode::Opaque;
        let t = ((glass_opacity.clamp(15, 100) as f32) - 15.0) / 85.0;
        let accent_color = accent.color(is_dark);

        let shell_alpha = match backdrop {
            BackdropMode::Glass => (0.06 + 0.72 * t).min(0.92),
            BackdropMode::Acrylic => (0.08 + 0.74 * t).min(0.92),
            BackdropMode::Mica | BackdropMode::MicaAlt => (0.10 + 0.72 * t).min(0.92),
            BackdropMode::Opaque => 1.0,
        };
        let sidebar_alpha = if translucent {
            (0.06 + 0.34 * t).min(0.55)
        } else {
            1.0
        };
        let layer_alpha = if translucent {
            (0.05 + 0.32 * t).min(0.55)
        } else {
            1.0
        };
        let canvas_alpha = if translucent {
            (0.04 + 0.28 * t).min(0.50)
        } else {
            1.0
        };
        let surface_alpha = if translucent {
            if is_dark {
                (0.12 + 0.42 * t).min(0.72)
            } else {
                (0.36 + 0.44 * t).min(0.88)
            }
        } else {
            1.0
        };
        let elevated_alpha = if translucent {
            (0.18 + 0.48 * t).min(0.82)
        } else {
            1.0
        };

        if is_dark {
            let (hue, sat, base_l) = match theme {
                GlassTheme::Obsidian => (225. / 360., 0.10, 0.09),
                GlassTheme::Midnight => (232. / 360., 0.28, 0.10),
                GlassTheme::Frosted => (215. / 360., 0.14, 0.14),
                GlassTheme::Amoled => (0.0, 0.0, 0.02),
            };
            Self {
                is_dark: true,
                shell_bg: hsla(hue, sat, base_l, shell_alpha),
                sidebar_bg: hsla(hue, sat, (base_l - 0.015).max(0.01), sidebar_alpha),
                canvas_bg: hsla(hue, sat, base_l + 0.02, canvas_alpha),
                layer_bg: hsla(hue, sat, base_l + 0.03, layer_alpha),
                surface: hsla(hue, sat, base_l + 0.055, surface_alpha),
                surface_elevated: hsla(hue, sat, base_l + 0.095, elevated_alpha),
                surface_hover: hsla(hue, sat + 0.03, base_l + 0.16, 0.52),
                surface_selected: accent_color.alpha(0.18),
                card_bg: if translucent {
                    hsla(hue, sat, 1.0, 0.04 + 0.04 * t)
                } else {
                    hsla(hue, sat, base_l + 0.055, 1.0)
                },
                card_border: hsla(hue, 0.20, 0.90, 0.12),
                plot_bg: hsla(
                    hue,
                    sat,
                    base_l,
                    if translucent { 0.16 + 0.24 * t } else { 0.65 },
                ),
                plot_border: hsla(0., 0., 1., 0.10),
                grid_line: hsla(0., 0., 1., 0.052),
                nav_active_bg: hsla(0., 0., 1., 0.075),
                popup_bg: hsla(hue, sat.max(0.08), (base_l + 0.05).max(0.08), 0.94),
                track_bg: hsla(0., 0., 1., 0.10),
                border_subtle: hsla(hue, 0.18, 0.85, 0.08),
                border_strong: hsla(hue, 0.20, 0.88, 0.15),
                text_primary: rgb(0xf3f5f8).into(),
                text_secondary: rgb(0xb8c2d0).into(),
                text_muted: rgb(0x8e99aa).into(),
                accent: accent_color,
                heat_cell: hsla(28. / 360., 0.55, 0.45, 1.0),
                cpu: rgb(0x38bdf8).into(),
                memory: rgb(0xa78bfa).into(),
                disk: rgb(0xf59e0b).into(),
                network: rgb(0x34d399).into(),
                gpu: rgb(0xf472b6).into(),
                success: rgb(0x34d399).into(),
                warning: rgb(0xf59e0b).into(),
                danger: rgb(0xf87171).into(),
            }
        } else {
            let (hue, sat, base_l) = match theme {
                GlassTheme::Midnight => (224. / 360., 0.24, 0.93),
                GlassTheme::Frosted => (212. / 360., 0.20, 0.95),
                _ => (220. / 360., 0.16, 0.94),
            };
            Self {
                is_dark: false,
                shell_bg: hsla(hue, sat, base_l, shell_alpha),
                sidebar_bg: hsla(hue, sat, (base_l + 0.02).min(0.99), (sidebar_alpha + 0.12).min(0.86)),
                canvas_bg: hsla(hue, sat, (base_l + 0.02).min(0.98), (canvas_alpha + 0.16).min(0.90)),
                layer_bg: hsla(0., 0., 1., (layer_alpha + 0.14).min(0.88)),
                surface: hsla(0., 0., 1., surface_alpha),
                surface_elevated: hsla(hue, sat, 0.95, (elevated_alpha + 0.10).min(0.94)),
                surface_hover: hsla(hue, sat, 0.88, 0.72),
                surface_selected: accent_color.alpha(0.14),
                card_bg: if translucent {
                    hsla(0., 0., 1., 0.38 + 0.42 * t)
                } else {
                    hsla(0., 0., 1., 1.0)
                },
                card_border: hsla(220. / 360., 0.18, 0.20, 0.12),
                plot_bg: hsla(
                    hue,
                    sat,
                    0.96,
                    if translucent { 0.36 + 0.34 * t } else { 0.85 },
                ),
                plot_border: hsla(220. / 360., 0.16, 0.15, 0.12),
                grid_line: hsla(220. / 360., 0.14, 0.10, 0.065),
                nav_active_bg: hsla(0., 0., 0., 0.06),
                popup_bg: hsla(220. / 360., 0.20, 0.98, 0.94),
                track_bg: hsla(0., 0., 0., 0.10),
                border_subtle: hsla(220. / 360., 0.16, 0.15, 0.09),
                border_strong: hsla(220. / 360., 0.16, 0.15, 0.17),
                text_primary: rgb(0x0f172a).into(),
                text_secondary: rgb(0x475569).into(),
                text_muted: rgb(0x5b6472).into(),
                accent: accent_color,
                heat_cell: hsla(28. / 360., 0.78, 0.50, 1.0),
                cpu: rgb(0x0369a1).into(),
                memory: rgb(0x6d28d9).into(),
                disk: rgb(0xb45309).into(),
                network: rgb(0x047857).into(),
                gpu: rgb(0xdb2777).into(),
                success: rgb(0x047857).into(),
                warning: rgb(0xb45309).into(),
                danger: rgb(0xdc2626).into(),
            }
        }
    }
}

/// Subtle Fluent elevation shadow for cards and inspector surfaces.
pub fn card_shadow(is_dark: bool) -> Vec<BoxShadow> {
    if is_dark {
        vec![BoxShadow {
            color: hsla(0., 0., 0., 0.24),
            offset: point(px(0.), px(3.)),
            blur_radius: px(12.),
            spread_radius: px(-2.),
            inset: false,
        }]
    } else {
        vec![BoxShadow {
            color: hsla(220. / 360., 0.20, 0.15, 0.07),
            offset: point(px(0.), px(2.)),
            blur_radius: px(8.),
            spread_radius: px(-1.),
            inset: false,
        }]
    }
}

/// OpenType tabular figures (`tnum`) so live numbers never jitter horizontally.
pub fn tabular_nums() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".to_string(), 1)]))
}

/// Formats an integer with dot thousands separators (`5479` -> `"5.479"`).
pub fn format_thousands(n: u64) -> String {
    let s = n.to_string();
    let len = s.len();
    if len <= 3 {
        return s;
    }
    let mut out = String::with_capacity(len + (len - 1) / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Splits a metric string into `(value, optional_unit)` so WinUI 3 KPIs can render
/// the numeric figure large and crisp with a smaller muted unit on the same baseline.
pub fn split_value_unit(raw: &str) -> (&str, Option<&str>) {
    let trimmed = raw.trim();
    if let Some(stripped) = trimmed.strip_suffix('%') {
        return (stripped.trim_end(), Some("%"));
    }
    if let Some((head, tail)) = trimmed.rsplit_once(' ')
        && !head.is_empty()
        && tail
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '°')
    {
        return (head, Some(tail));
    }
    (trimmed, None)
}

/// Computes a deterministic pleasant hue `[0.0, 1.0)` for process fallback badges.
pub fn process_avatar_hue(name: &str) -> f32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in name.bytes() {
        hash ^= u32::from(byte.to_ascii_lowercase());
        hash = hash.wrapping_mul(16_777_619);
    }
    ((hash % 360) as f32) / 360.0
}

/// Returns a restrained warm cell wash for active metric cells in dense tables.
pub fn warm_cell_bg(intensity_pct: f32, p: UiPalette) -> Option<Hsla> {
    if intensity_pct < 0.8 {
        return None;
    }
    let alpha = ((intensity_pct / 40.0).clamp(0.10, 1.0)) * if p.is_dark { 0.24 } else { 0.15 };
    Some(p.heat_cell.alpha(alpha))
}

/// Reusable WinUI 3 pill toggle switch.
pub fn render_toggle_switch(
    id: impl Into<gpui_kit::ElementId>,
    checked: bool,
    enabled: bool,
    p: UiPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let track_bg = if checked {
        p.accent
    } else if p.is_dark {
        hsla(0., 0., 1., 0.05)
    } else {
        hsla(0., 0., 0., 0.06)
    };
    let track_border = if checked {
        p.accent
    } else if p.is_dark {
        hsla(0., 0., 1., 0.34)
    } else {
        hsla(0., 0., 0., 0.32)
    };
    let thumb_bg: Hsla = if checked {
        if p.is_dark {
            rgb(0x0f172a).into()
        } else {
            rgb(0xffffff).into()
        }
    } else {
        p.text_secondary
    };

    div()
        .id(id)
        .w(px(40.))
        .h(px(20.))
        .px(px(3.))
        .rounded_full()
        .bg(track_bg)
        .border_1()
        .border_color(track_border)
        .flex()
        .items_center()
        .when(checked, |el| el.justify_end())
        .when(!checked, |el| el.justify_start())
        .when(enabled, |el| el.cursor_pointer().on_click(on_click))
        .when(!enabled, |el| el.opacity(0.5))
        .child(div().size(px(12.)).rounded_full().bg(thumb_bg))
}

/// WinUI 3 labeled toggle switch with localized state label ("Activado" / "Desactivado").
pub fn render_labeled_toggle_switch(
    id: impl Into<gpui_kit::ElementId>,
    checked: bool,
    enabled: bool,
    p: UiPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    gpui_kit::component::h_flex()
        .items_center()
        .gap_2p5()
        .child(
            div()
                .text_xs()
                .text_color(p.text_secondary)
                .child(if checked { "Activado" } else { "Desactivado" }),
        )
        .child(render_toggle_switch(id, checked, enabled, p, on_click))
}

/// Consistent WinUI 3 Fluent empty state with icon badge, heading, concise hint and optional CTA.
pub fn render_empty_state(
    icon: gpui_kit::assets::IconName,
    title: impl Into<gpui_kit::SharedString>,
    subtitle: impl Into<gpui_kit::SharedString>,
    p: UiPalette,
    action: Option<gpui_kit::AnyElement>,
) -> gpui_kit::AnyElement {
    use gpui_kit::component::{Icon, v_flex};
    use gpui_kit::{FontWeight, TextAlign};

    v_flex()
        .size_full()
        .p_8()
        .items_center()
        .justify_center()
        .gap_2p5()
        .child(
            div()
                .size(px(40.))
                .rounded(px(10.))
                .bg(p.surface_elevated)
                .border_1()
                .border_color(p.card_border)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(px(18.)).text_color(p.text_muted)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_xs()
                .text_color(p.text_muted)
                .text_align(TextAlign::Center)
                .child(subtitle.into()),
        )
        .when_some(action, |el, cta| el.child(div().pt_1().child(cta)))
        .into_any_element()
}
