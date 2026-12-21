use gpui_kit::{
    Bounds, ContentMask, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled as _, canvas, fill,
    hsla, linear_color_stop, linear_gradient, point, px, size,
};

const LIVE_WINDOW_SLOTS: usize = 60;

/// Evaluates the exact point where the last cubic-Bezier segment crosses `edge_x = left + w`
/// when points glide rigidly leftward at constant velocity (`B_x(t) = phase`).
fn bezier_edge_point(points: &[Point<Pixels>], edge_x: Pixels, phase: f32) -> Option<Point<Pixels>> {
    let n = points.len();
    if n < 2 {
        return points.last().copied();
    }
    let p0 = points[n - 2];
    let p1 = points[n - 1];
    let target = phase.clamp(0.0, 1.0);
    let mut t = target;
    for _ in 0..4 {
        let bx = 1.5 * t - 1.5 * t * t + t * t * t;
        let dbx = 1.5 - 3.0 * t + 3.0 * t * t;
        if dbx.abs() > 1e-4 {
            t = (t - (bx - target) / dbx).clamp(0.0, 1.0);
        }
    }
    let sy = 3.0 * t * t - 2.0 * t * t * t;
    let y = p0.y + (p1.y - p0.y) * sy;
    Some(point(edge_x, y))
}

/// Renders a GPU-accelerated, 60 FPS continuously scrolling smooth cubic-Bezier area chart
/// with a glowing halo stroke, vertical gradient fill, breathing live beacon, and optional
/// interactive hover crosshair driven by the cursor inside the plot bounds.
#[allow(clippy::too_many_arguments)]
pub fn smooth_area_chart(
    samples: Vec<f32>,
    max_val: f32,
    color: Hsla,
    grid_color: Hsla,
    show_grid: bool,
    stroke_width: f32,
    scroll_phase: f32,
    interactive_hover: bool,
) -> impl IntoElement {
    let smooth = scroll_phase >= 0.0;
    let phase = scroll_phase.clamp(0.0, 1.0);

    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad_top = px(4.);
            let pad_bottom = px(3.);
            let plot_h = (h - pad_top - pad_bottom).max(px(1.));

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if show_grid {
                    for frac in [0.25_f32, 0.50, 0.75] {
                        let y = top + pad_top + plot_h * frac;
                        let mut grid_line = PathBuilder::stroke(px(1.));
                        grid_line.move_to(point(left, y));
                        grid_line.line_to(point(left + w, y));
                        if let Ok(path) = grid_line.build() {
                            window.paint_path(path, grid_color);
                        }
                    }
                    for step in 1..6 {
                        let x = left + w * (step as f32 / 6.0);
                        let mut vline = PathBuilder::stroke(px(1.));
                        vline.move_to(point(x, top + pad_top));
                        vline.line_to(point(x, bottom - pad_bottom));
                        if let Ok(path) = vline.build() {
                            window.paint_path(path, grid_color.alpha(0.65));
                        }
                    }
                }

                let safe_max = max_val.max(1.0);
                let mut series = samples;
                if series.is_empty() {
                    series.push(0.0);
                    series.push(0.0);
                } else if series.len() == 1 {
                    series.insert(0, series[0]);
                }

                let points = build_smooth_points(
                    &series,
                    safe_max,
                    left,
                    w,
                    bottom,
                    pad_bottom,
                    plot_h,
                    scroll_phase,
                );
                let count = series.len();

                let mut glow_stroke = PathBuilder::stroke(px(stroke_width * 3.4));
                let mut stroke = PathBuilder::stroke(px(stroke_width));
                let mut area = PathBuilder::fill();

                let first = points[0];
                glow_stroke.move_to(first);
                stroke.move_to(first);
                area.move_to(point(first.x, bottom));
                area.line_to(first);

                for pair in points.windows(2) {
                    let p0 = pair[0];
                    let p1 = pair[1];
                    let mid_x = (p0.x + p1.x) * 0.5;
                    let ctrl_a = point(mid_x, p0.y);
                    let ctrl_b = point(mid_x, p1.y);
                    glow_stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                    stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                    area.cubic_bezier_to(p1, ctrl_a, ctrl_b);
                }

                let Some(&last) = points.last() else {
                    return;
                };
                area.line_to(point(last.x, bottom));
                area.line_to(point(first.x, bottom));

                if let Ok(fill_path) = area.build() {
                    let gradient = linear_gradient(
                        180.0,
                        linear_color_stop(color.alpha(0.18), 0.0),
                        linear_color_stop(color.alpha(0.02), 1.0),
                    );
                    window.paint_path(fill_path, gradient);
                }

                if let Ok(glow_path) = glow_stroke.build() {
                    window.paint_path(glow_path, color.alpha(0.09));
                }

                if let Ok(stroke_path) = stroke.build() {
                    window.paint_path(stroke_path, color);
                }

                // Animated breathing live beacon anchored cleanly on the right edge.
                let beacon_pt = if smooth && count >= 3 {
                    bezier_edge_point(&points, left + w, phase).unwrap_or(last)
                } else {
                    last
                };
                let pulse = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
                let dot_size = if stroke_width >= 1.8 { px(6.) } else { px(4.5) };
                let halo_scale = 1.65 + pulse * 0.55;
                let halo_size = dot_size * halo_scale;
                let halo_half = halo_size * 0.5;
                let halo_bounds = Bounds::new(
                    point(beacon_pt.x - halo_half, beacon_pt.y - halo_half),
                    size(halo_size, halo_size),
                );
                window.paint_quad(
                    fill(halo_bounds, color.alpha(0.16 + pulse * 0.12)).corner_radii(halo_half),
                );

                let half = dot_size * 0.5;
                let dot_bounds = Bounds::new(
                    point(beacon_pt.x - half, beacon_pt.y - half),
                    size(dot_size, dot_size),
                );
                window.paint_quad(fill(dot_bounds, color).corner_radii(half));

                let core_size = dot_size * 0.42;
                let core_half = core_size * 0.5;
                let core_bounds = Bounds::new(
                    point(beacon_pt.x - core_half, beacon_pt.y - core_half),
                    size(core_size, core_size),
                );
                window.paint_quad(
                    fill(core_bounds, hsla(0., 0., 1., 0.88)).corner_radii(core_half),
                );

                // Interactive hover crosshair driven directly by cursor position inside the chart.
                if interactive_hover {
                    let mouse = window.mouse_position();
                    if bounds.contains(&mouse) {
                        let rx = ((mouse.x - left) / w).clamp(0.0, 1.0);
                        let (val, _) = sample_at_ratio(&series, rx);
                        let y_ratio = (val / safe_max).clamp(0.0, 1.0);
                        let hx = left + w * rx;
                        let hy = bottom - pad_bottom - plot_h * y_ratio;

                        let mut guide = PathBuilder::stroke(px(1.));
                        guide.move_to(point(hx, top));
                        guide.line_to(point(hx, bottom));
                        if let Ok(guide_path) = guide.build() {
                            window.paint_path(guide_path, color.alpha(0.45));
                        }

                        let hover_halo = px(12.);
                        let hh = hover_halo * 0.5;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(hx - hh, hy - hh), size(hover_halo, hover_halo)),
                                color.alpha(0.24),
                            )
                            .corner_radii(hh),
                        );

                        let hover_dot = px(6.5);
                        let hd = hover_dot * 0.5;
                        window.paint_quad(
                            fill(
                                Bounds::new(point(hx - hd, hy - hd), size(hover_dot, hover_dot)),
                                color,
                            )
                            .corner_radii(hd),
                        );
                    }
                }
            });
        },
    )
    .size_full()
}

/// Interpolates `(value, seconds_ago)` at normalized horizontal ratio `0.0..=1.0`.
pub fn sample_at_ratio(samples: &[f32], ratio: f32) -> (f32, usize) {
    if samples.is_empty() {
        return (0.0, 0);
    }
    if samples.len() == 1 {
        return (samples[0], 0);
    }
    let rx = ratio.clamp(0.0, 1.0);
    let max_idx = (samples.len() - 1) as f32;
    let pos = rx * max_idx;
    let idx_lo = (pos.floor() as usize).min(samples.len() - 1);
    let idx_hi = (idx_lo + 1).min(samples.len() - 1);
    let frac = pos - idx_lo as f32;
    let value = samples[idx_lo] + (samples[idx_hi] - samples[idx_lo]) * frac;
    let secs_ago = ((1.0 - rx) * max_idx).round() as usize;
    (value, secs_ago)
}

/// Scales dynamic throughput series (disk / network B/s) into `0..=100` percentages
/// using a fixed/damped ceiling so the Y axis never jumps abruptly frame to frame.
pub fn normalize_rates_with_ceiling(rates: &[f64], ceiling: f64) -> Vec<f32> {
    let safe = ceiling.max(1.0);
    rates
        .iter()
        .map(|r| ((*r / safe) * 100.0).clamp(0.0, 100.0) as f32)
        .collect()
}

/// Rounds a peak throughput rate (`bytes/s` with 15% headroom) up to a clean ladder step
/// so small fluctuations within the same order of magnitude keep the Y scale steady.
pub fn nice_rate_ceiling(peak_bytes_per_sec: f64, min_ceiling: f64) -> f64 {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * MIB;
    const STEPS: [f64; 17] = [
        64.0 * 1024.0,
        128.0 * 1024.0,
        256.0 * 1024.0,
        512.0 * 1024.0,
        1.0 * MIB,
        2.0 * MIB,
        5.0 * MIB,
        10.0 * MIB,
        25.0 * MIB,
        50.0 * MIB,
        100.0 * MIB,
        250.0 * MIB,
        500.0 * MIB,
        1.0 * GIB,
        2.0 * GIB,
        5.0 * GIB,
        10.0 * GIB,
    ];
    let needed = (peak_bytes_per_sec.max(0.0) * 1.15).max(min_ceiling.max(1.0));
    for step in STEPS {
        if step >= needed {
            return step;
        }
    }
    needed
}

/// Smoothly adapts a throughput Y-axis ceiling: jumps up immediately to avoid clipping
/// new spikes, and decays gently downward when old peaks leave the window.
pub fn smooth_peak_ceiling(current: f64, raw_peak: f64, min_ceiling: f64) -> f64 {
    let target = nice_rate_ceiling(raw_peak, min_ceiling);
    if current <= 0.0 || target >= current {
        target
    } else {
        let next = current * 0.85 + target * 0.15;
        if (next - target).abs() / target.max(1.0) < 0.02 {
            target
        } else {
            next
        }
    }
}

/// Scales dynamic throughput series (disk / network B/s) into `0..=100` percentages
/// and returns `(normalized_samples, peak_rate_bytes_per_sec)`.
pub fn normalize_rates(rates: &[f64], min_ceiling: f64) -> (Vec<f32>, f64) {
    let peak = rates
        .iter()
        .copied()
        .fold(min_ceiling.max(1.0), f64::max);
    let normalized = normalize_rates_with_ceiling(rates, peak);
    (normalized, peak)
}

/// Smooth 60 FPS scrolling timeline chart with gridlines, gradient primary fill,
/// optional secondary right-axis overlay curve, live beacon, and hover crosshair.
#[allow(clippy::too_many_arguments)]
pub fn stepped_history_chart(
    primary: Vec<f32>,
    primary_max: f32,
    primary_color: Hsla,
    secondary: Option<(Vec<f32>, f32, Hsla)>,
    grid_color: Hsla,
    show_grid: bool,
    interactive_hover: bool,
    window_slots: usize,
    scroll_phase: f32,
) -> impl IntoElement {
    let smooth = scroll_phase >= 0.0;
    let phase = scroll_phase.clamp(0.0, 1.0);

    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad_top = px(6.);
            let pad_bottom = px(4.);
            let plot_h = (h - pad_top - pad_bottom).max(px(1.));
            let baseline = bottom - pad_bottom;

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if show_grid {
                    for frac in [0.0_f32, 0.25, 0.50, 0.75, 1.0] {
                        let y = top + pad_top + plot_h * frac;
                        let mut line = PathBuilder::stroke(px(1.));
                        line.move_to(point(left, y));
                        line.line_to(point(left + w, y));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, grid_color);
                        }
                    }
                    for step in 1..8 {
                        let x = left + w * (step as f32 / 8.0);
                        let mut vline = PathBuilder::stroke(px(1.));
                        vline.move_to(point(x, top + pad_top));
                        vline.line_to(point(x, baseline));
                        if let Ok(path) = vline.build() {
                            window.paint_path(path, grid_color.alpha(0.55));
                        }
                    }
                }

                let safe_max = primary_max.max(0.001);
                let mut series = primary;
                if series.is_empty() {
                    series.extend([0.0, 0.0]);
                } else if series.len() == 1 {
                    series.insert(0, series[0]);
                }

                let pri_pts = build_history_points(
                    &series,
                    safe_max,
                    left,
                    w,
                    bottom,
                    pad_bottom,
                    plot_h,
                    window_slots,
                    scroll_phase,
                );

                if let Some((mut sec_series, sec_max, sec_color)) = secondary {
                    if sec_series.len() == 1 {
                        sec_series.insert(0, sec_series[0]);
                    }
                    if sec_series.len() >= 2 {
                        let safe_sec_max = sec_max.max(0.001);
                        let sec_pts = build_history_points(
                            &sec_series,
                            safe_sec_max,
                            left,
                            w,
                            bottom,
                            pad_bottom,
                            plot_h,
                            window_slots,
                            scroll_phase,
                        );
                        paint_smooth_curve(
                            &sec_pts,
                            baseline,
                            sec_color.alpha(0.92),
                            1.35,
                            0.08,
                            window,
                        );
                    }
                }

                paint_smooth_curve(&pri_pts, baseline, primary_color, 1.8, 0.24, window);

                if smooth
                    && let Some(beacon) =
                        bezier_edge_point(&pri_pts, left + w, phase)
                {
                    let pulse = 0.5 + 0.5 * (phase * std::f32::consts::TAU).sin();
                    let dot_size = px(6.);
                    let halo_size = dot_size * (1.65 + pulse * 0.55);
                    let halo_half = halo_size * 0.5;
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(beacon.x - halo_half, beacon.y - halo_half),
                                size(halo_size, halo_size),
                            ),
                            primary_color.alpha(0.16 + pulse * 0.12),
                        )
                        .corner_radii(halo_half),
                    );
                    let half = dot_size * 0.5;
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(beacon.x - half, beacon.y - half),
                                size(dot_size, dot_size),
                            ),
                            primary_color,
                        )
                        .corner_radii(half),
                    );
                    let core = dot_size * 0.42;
                    let core_half = core * 0.5;
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(beacon.x - core_half, beacon.y - core_half),
                                size(core, core),
                            ),
                            hsla(0., 0., 1., 0.88),
                        )
                        .corner_radii(core_half),
                    );
                }

                if interactive_hover {
                    let mouse = window.mouse_position();
                    if bounds.contains(&mouse) {
                        let pt = pri_pts
                            .iter()
                            .copied()
                            .min_by(|a, b| {
                                let da = if a.x >= mouse.x { a.x - mouse.x } else { mouse.x - a.x };
                                let db = if b.x >= mouse.x { b.x - mouse.x } else { mouse.x - b.x };
                                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .unwrap_or(pri_pts[0]);

                        let mut guide = PathBuilder::stroke(px(1.));
                        guide.move_to(point(pt.x, top + pad_top));
                        guide.line_to(point(pt.x, baseline));
                        if let Ok(guide_path) = guide.build() {
                            window.paint_path(guide_path, primary_color.alpha(0.45));
                        }

                        let dot = px(6.5);
                        let hd = dot * 0.5;
                        window.paint_quad(
                            fill(Bounds::new(point(pt.x - hd, pt.y - hd), size(dot, dot)), primary_color)
                                .corner_radii(hd),
                        );
                    }
                }
            });
        },
    )
    .size_full()
}

#[allow(clippy::too_many_arguments)]
fn build_history_points(
    series: &[f32],
    safe_max: f32,
    left: Pixels,
    w: Pixels,
    bottom: Pixels,
    pad_bottom: Pixels,
    plot_h: Pixels,
    window_slots: usize,
    scroll_phase: f32,
) -> Vec<Point<Pixels>> {
    let count = series.len();
    let total_slots = window_slots.max(count).max(2);
    let step_w = w / (total_slots - 1) as f32;
    let smooth = scroll_phase >= 0.0;
    let phase = scroll_phase.clamp(0.0, 1.0);

    let mut pts = Vec::with_capacity(count);
    if smooth && count >= 3 {
        // Rigid constant-velocity glide: every point moves left by exact `step_w` per sample.
        // The newest segment enters cleanly from `left + w + step_w` clipped by ContentMask,
        // eliminating right-edge cubic easing bounces.
        for (i, val) in series.iter().enumerate() {
            let dist_from_last = (count - 1 - i) as f32;
            let x = left + w + step_w * (1.0 - phase - dist_from_last);
            let yr = (*val / safe_max).clamp(0.0, 1.0);
            pts.push(point(x, bottom - pad_bottom - plot_h * yr));
        }
    } else {
        for (i, val) in series.iter().enumerate() {
            let dist_from_end = (count - 1 - i) as f32;
            let x = left + w - step_w * dist_from_end;
            let yr = (*val / safe_max).clamp(0.0, 1.0);
            pts.push(point(x, bottom - pad_bottom - plot_h * yr));
        }
    }
    pts
}

/// Compact inline sparkline used in the History minimap and "Tendencia" process cells.
pub fn mini_sparkline(samples: Vec<f32>, max_val: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad = px(1.5);
            let plot_h = (h - pad * 2.0).max(px(1.));
            let safe_max = max_val.max(0.001);

            let mut series = samples;
            if series.is_empty() {
                series.extend([0.0, 0.0]);
            } else if series.len() == 1 {
                series.insert(0, series[0]);
            }
            let count = series.len();

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut stroke = PathBuilder::stroke(px(1.2));
                let mut area = PathBuilder::fill();

                for (i, val) in series.iter().enumerate() {
                    let xr = i as f32 / (count - 1) as f32;
                    let yr = (*val / safe_max).clamp(0.0, 1.0);
                    let pt = point(left + w * xr, bottom - pad - plot_h * yr);
                    if i == 0 {
                        area.move_to(point(pt.x, bottom - pad));
                        area.line_to(pt);
                        stroke.move_to(pt);
                    } else {
                        area.line_to(pt);
                        stroke.line_to(pt);
                    }
                }

                area.line_to(point(left + w, bottom - pad));
                area.line_to(point(left, bottom - pad));

                if let Ok(fill_path) = area.build() {
                    let gradient = linear_gradient(
                        180.0,
                        linear_color_stop(color.alpha(0.24), 0.0),
                        linear_color_stop(color.alpha(0.02), 1.0),
                    );
                    window.paint_path(fill_path, gradient);
                }
                if let Ok(stroke_path) = stroke.build() {
                    window.paint_path(stroke_path, color);
                }
            });
        },
    )
    .size_full()
}


#[allow(clippy::too_many_arguments)]
fn build_smooth_points(
    samples: &[f32],
    safe_max: f32,
    left: Pixels,
    w: Pixels,
    bottom: Pixels,
    pad_bottom: Pixels,
    plot_h: Pixels,
    scroll_phase: f32,
) -> Vec<Point<Pixels>> {
    let smooth = scroll_phase >= 0.0;
    let phase = scroll_phase.clamp(0.0, 1.0);
    let mut series = samples.to_vec();
    if series.is_empty() {
        series.extend([0.0, 0.0]);
    } else if series.len() == 1 {
        series.insert(0, series[0]);
    }
    let count = series.len();
    if count >= 3 && smooth {
        let total_slots = LIVE_WINDOW_SLOTS.max(count);
        let step_w = w / (total_slots - 1) as f32;

        let mut pts = Vec::with_capacity(count);
        for (i, val) in series.iter().enumerate() {
            let dist_from_last = (count - 1 - i) as f32;
            let x = left + w + step_w * (1.0 - phase - dist_from_last);
            let y_ratio = (*val / safe_max).clamp(0.0, 1.0);
            pts.push(point(x, bottom - pad_bottom - plot_h * y_ratio));
        }
        pts
    } else {
        series
            .iter()
            .enumerate()
            .map(|(i, val)| {
                let x_ratio = i as f32 / (count - 1) as f32;
                let y_ratio = (*val / safe_max).clamp(0.0, 1.0);
                point(left + w * x_ratio, bottom - pad_bottom - plot_h * y_ratio)
            })
            .collect()
    }
}

fn paint_smooth_curve(
    points: &[Point<Pixels>],
    bottom: Pixels,
    color: Hsla,
    stroke_width: f32,
    fill_alpha_top: f32,
    window: &mut gpui_kit::Window,
) {
    let mut glow_stroke = PathBuilder::stroke(px(stroke_width * 3.0));
    let mut stroke = PathBuilder::stroke(px(stroke_width));
    let mut area = PathBuilder::fill();

    let first = points[0];
    glow_stroke.move_to(first);
    stroke.move_to(first);
    area.move_to(point(first.x, bottom));
    area.line_to(first);

    for pair in points.windows(2) {
        let p0 = pair[0];
        let p1 = pair[1];
        let mid_x = (p0.x + p1.x) * 0.5;
        let ctrl_a = point(mid_x, p0.y);
        let ctrl_b = point(mid_x, p1.y);
        glow_stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
        stroke.cubic_bezier_to(p1, ctrl_a, ctrl_b);
        area.cubic_bezier_to(p1, ctrl_a, ctrl_b);
    }

    let Some(&last) = points.last() else {
        return;
    };
    area.line_to(point(last.x, bottom));
    area.line_to(point(first.x, bottom));

    if fill_alpha_top > 0.0
        && let Ok(fill_path) = area.build()
    {
        let gradient = linear_gradient(
            180.0,
            linear_color_stop(color.alpha(fill_alpha_top), 0.0),
            linear_color_stop(color.alpha(0.015), 1.0),
        );
        window.paint_path(fill_path, gradient);
    }
    if let Ok(glow_path) = glow_stroke.build() {
        window.paint_path(glow_path, color.alpha(0.08));
    }
    if let Ok(stroke_path) = stroke.build() {
        window.paint_path(stroke_path, color);
    }
}

/// Dual-series smooth area chart for Disk (read/write) and Network (rx/tx) telemetry.
#[allow(clippy::too_many_arguments)]
pub fn smooth_dual_area_chart(
    primary: Vec<f32>,
    secondary: Vec<f32>,
    max_val: f32,
    primary_color: Hsla,
    secondary_color: Hsla,
    grid_color: Hsla,
    show_grid: bool,
    stroke_width: f32,
    scroll_phase: f32,
) -> impl IntoElement {
    let phase = scroll_phase;

    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, _, window, _| {
            let w = bounds.size.width;
            let h = bounds.size.height;
            if w <= px(2.) || h <= px(2.) {
                return;
            }

            let left = bounds.origin.x;
            let top = bounds.origin.y;
            let bottom = top + h;
            let pad_top = px(4.);
            let pad_bottom = px(3.);
            let plot_h = (h - pad_top - pad_bottom).max(px(1.));

            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                if show_grid {
                    for frac in [0.25_f32, 0.50, 0.75] {
                        let y = top + pad_top + plot_h * frac;
                        let mut grid_line = PathBuilder::stroke(px(1.));
                        grid_line.move_to(point(left, y));
                        grid_line.line_to(point(left + w, y));
                        if let Ok(path) = grid_line.build() {
                            window.paint_path(path, grid_color);
                        }
                    }
                    for step in 1..6 {
                        let x = left + w * (step as f32 / 6.0);
                        let mut vline = PathBuilder::stroke(px(1.));
                        vline.move_to(point(x, top + pad_top));
                        vline.line_to(point(x, bottom - pad_bottom));
                        if let Ok(path) = vline.build() {
                            window.paint_path(path, grid_color.alpha(0.65));
                        }
                    }
                }

                let safe_max = max_val.max(1.0);
                let sec_pts = build_smooth_points(
                    &secondary, safe_max, left, w, bottom, pad_bottom, plot_h, phase,
                );
                paint_smooth_curve(
                    &sec_pts,
                    bottom,
                    secondary_color.alpha(0.75),
                    (stroke_width - 0.3).max(1.0),
                    0.08,
                    window,
                );

                let pri_pts = build_smooth_points(
                    &primary, safe_max, left, w, bottom, pad_bottom, plot_h, phase,
                );
                paint_smooth_curve(&pri_pts, bottom, primary_color, stroke_width, 0.18, window);
            });
        },
    )
    .size_full()
}
