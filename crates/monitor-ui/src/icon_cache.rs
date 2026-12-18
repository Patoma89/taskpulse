use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::{
    AnyElement, IntoElement, ParentElement as _, RenderImage, Styled as _, div, hsla, img, px,
};
use image::{Frame, RgbaImage};
use monitor_core::extract_exe_icon_bgra;

use crate::palette::{UiPalette, process_avatar_hue};

/// Loads Patoma89's embedded avatar PNG and converts RGBA -> BGRA for GPUI `RenderImage`.
pub fn load_patoma89_avatar() -> Option<Arc<RenderImage>> {
    let bytes = include_bytes!("../assets/patoma89-avatar.png");
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let mut rgba = dyn_img.to_rgba8();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame = Frame::new(rgba);
    Some(Arc::new(RenderImage::new(smallvec::smallvec![frame])))
}

/// Caches native executable icons converted to GPU-ready `RenderImage`s.
#[derive(Default)]
pub struct ProcessIconCache {
    entries: HashMap<String, Option<Arc<RenderImage>>>,
}

impl ProcessIconCache {
    pub fn get(&self, exe_path: Option<&str>) -> Option<Arc<RenderImage>> {
        let path = exe_path?;
        self.entries.get(path).and_then(|entry| entry.clone())
    }

    /// Extracts up to `budget` unseen executable icons per tick so UI sampling stays non-blocking.
    pub fn warm_paths<'a>(&mut self, paths: impl Iterator<Item = &'a str>, budget: usize) {
        let mut extracted = 0usize;
        for path in paths {
            if path.is_empty() || self.entries.contains_key(path) {
                continue;
            }
            let image = extract_exe_icon_bgra(path).and_then(|raw| {
                let buf = RgbaImage::from_raw(raw.width, raw.height, raw.bgra)?;
                let frame = Frame::new(buf);
                Some(Arc::new(RenderImage::new(smallvec::smallvec![frame])))
            });
            self.entries.insert(path.to_string(), image);
            extracted += 1;
            if extracted >= budget {
                break;
            }
        }
    }
}

/// Renders either the real native app icon or a clean semantic fallback badge.
pub fn render_process_icon(
    icon: Option<Arc<RenderImage>>,
    name: &str,
    size_px: f32,
    p: UiPalette,
) -> AnyElement {
    if let Some(render_img) = icon {
        return div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(5.))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child(img(render_img).size(px(size_px)).rounded(px(4.)))
            .into_any_element();
    }

    let lower = name.to_ascii_lowercase();
    let fallback_icon = if lower.contains("system")
        || lower.contains("svchost")
        || lower.contains("services")
        || lower.contains("dwm")
        || lower.contains("csrss")
    {
        Some(IconName::Cpu)
    } else if lower.contains("cmd")
        || lower.contains("powershell")
        || lower.contains("conhost")
        || lower.contains("terminal")
    {
        Some(IconName::Terminal)
    } else {
        None
    };

    let hue = process_avatar_hue(name);
    let badge_bg = hsla(hue, 0.62, 0.52, 0.16);
    let badge_fg = hsla(hue, 0.72, if p.is_dark { 0.76 } else { 0.38 }, 1.0);

    let mut box_el = div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded(px(6.))
        .bg(badge_bg)
        .border_1()
        .border_color(badge_fg.alpha(0.20))
        .flex()
        .items_center()
        .justify_center();

    if let Some(icon_name) = fallback_icon {
        box_el = box_el.child(
            Icon::new(icon_name)
                .size(px((size_px * 0.58).round()))
                .text_color(badge_fg),
        );
    } else {
        let initial = name
            .chars()
            .next()
            .unwrap_or('?')
            .to_ascii_uppercase()
            .to_string();
        box_el = box_el
            .text_xs()
            .font_weight(gpui_kit::FontWeight::BOLD)
            .text_color(badge_fg)
            .child(initial);
    }

    box_el.into_any_element()
}
