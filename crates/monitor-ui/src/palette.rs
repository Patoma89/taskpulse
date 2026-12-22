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
    MicaAlt,
    Acrylic,
    Opaque,
}

impl BackdropMode {
    pub fn from_key(key: &str) -> Self {
        match key {
            "acrylic" => Self::Acrylic,
            "opaque" => Self::Opaque,
            _ => Self::MicaAlt,
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::MicaAlt => "mica",
            Self::Acrylic => "acrylic",
            Self::Opaque => "opaque",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::MicaAlt => Self::Acrylic,
            Self::Acrylic => Self::Opaque,
            Self::Opaque => Self::MicaAlt,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MicaAlt => "Mica",
            Self::Acrylic => "Acrylic",
            Self::Opaque => "Sólido",
        }
    }

    pub fn to_window_appearance(self) -> WindowBackgroundAppearance {
        match self {
            Self::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
            Self::Acrylic => WindowBackgroundAppearance::Blurred,
            Self::Opaque => WindowBackgroundAppearance::Opaque,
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
        let translucent = backdrop != BackdropMode::Opaque;
        let shell_alpha = match backdrop {
            BackdropMode::MicaAlt => 0.66,
            BackdropMode::Acrylic => 0.52,
            BackdropMode::Opaque => 1.0,
        };
        let canvas_alpha = if translucent { 0.86 } else { 1.0 };
        let card_alpha = if translucent { 0.80 } else { 1.0 };
        let elevated_alpha = if translucent { 0.88 } else { 1.0 };
        let accent_color = accent.color(is_dark);

        if is_dark {
            Self {
                is_dark: true,
                shell_bg: hsla(225. / 360., 0.08, 0.11, shell_alpha),
                canvas_bg: hsla(225. / 360., 0.07, 0.125, canvas_alpha),
                layer_bg: hsla(225. / 360., 0.07, 0.145, if translucent { 0.78 } else { 1.0 }),
                surface: hsla(225. / 360., 0.07, 0.155, card_alpha),
                surface_elevated: hsla(225. / 360., 0.07, 0.195, elevated_alpha),
                surface_hover: hsla(225. / 360., 0.08, 0.23, 0.72),
                surface_selected: accent_color.alpha(0.16),
                card_bg: hsla(0., 0., 1., 0.036),
                card_border: hsla(0., 0., 1., 0.068),
                plot_bg: hsla(225. / 360., 0.08, 0.105, 0.52),
                plot_border: hsla(0., 0., 1., 0.085),
                grid_line: hsla(0., 0., 1., 0.048),
                nav_active_bg: hsla(0., 0., 1., 0.068),
                popup_bg: rgb(0x1f2228).into(),
                track_bg: hsla(0., 0., 1., 0.09),
                border_subtle: hsla(220. / 360., 0.14, 0.70, 0.065),
                border_strong: hsla(220. / 360., 0.14, 0.72, 0.12),
                text_primary: rgb(0xf1f3f5).into(),
                text_secondary: rgb(0xb4bcc8).into(),
                text_muted: rgb(0x8e96a4).into(),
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
            Self {
                is_dark: false,
                shell_bg: hsla(220. / 360., 0.16, 0.94, shell_alpha),
                canvas_bg: hsla(220. / 360., 0.14, 0.96, if translucent { 0.88 } else { 1.0 }),
                layer_bg: hsla(0., 0., 1., if translucent { 0.82 } else { 1.0 }),
                surface: hsla(0., 0., 1., if translucent { 0.90 } else { 1.0 }),
                surface_elevated: hsla(220. / 360., 0.14, 0.93, if translucent { 0.92 } else { 1.0 }),
                surface_hover: hsla(220. / 360., 0.16, 0.89, 0.86),
                surface_selected: accent_color.alpha(0.12),
                card_bg: hsla(0., 0., 1., 0.88),
                card_border: hsla(220. / 360., 0.14, 0.10, 0.09),
                plot_bg: hsla(220. / 360., 0.16, 0.96, 0.85),
                plot_border: hsla(220. / 360., 0.14, 0.10, 0.12),
                grid_line: hsla(220. / 360., 0.14, 0.10, 0.065),
                nav_active_bg: hsla(0., 0., 0., 0.055),
                popup_bg: rgb(0xf8fafc).into(),
                track_bg: hsla(0., 0., 0., 0.10),
                border_subtle: hsla(220. / 360., 0.14, 0.10, 0.085),
                border_strong: hsla(220. / 360., 0.14, 0.10, 0.17),
                text_primary: rgb(0x111827).into(),
                text_secondary: rgb(0x4b5563).into(),
                text_muted: rgb(0x596270).into(),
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
