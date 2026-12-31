//! Switchblade-style rich sub-views, Hero Answer cards, sunburst disk chart,
//! clipboard preview pane, ports/processes dashboard, timers, weather, and `Ctrl+K` Actions menu.

use std::f32::consts::PI;

use gpui::{
    canvas, div, img, point, prelude::*, px, FontWeight, Hsla, MouseButton, PathBuilder, Rgba,
    SharedString, WeakEntity,
};

use crate::clipboard::{self, ClipItem, ClipKind};
use crate::config::ResolvedTheme;
use crate::math::{ColorResult, MathResult};
use crate::ports::{self, EntryKind, PortProcessEntry};
use crate::storage::StorageSnapshot;
use crate::timers::ActiveTimer;
use crate::ui::launcher_view::LauncherView;
use crate::weather::WeatherData;

#[derive(Debug, Clone)]
pub struct ActionEntry {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub danger: bool,
}

const SUNBURST_PALETTE: [u32; 8] = [
    0x6EA8FE, // blue
    0x63D297, // green
    0xA58DF7, // purple
    0xF6B36B, // amber
    0xF28B82, // coral
    0x64D2E8, // cyan
    0xE799C8, // rose
    0x9CA3AF, // slate
];

pub fn palette_color(idx: usize, alpha: f32) -> Hsla {
    let hex = SUNBURST_PALETTE[idx % SUNBURST_PALETTE.len()];
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;
    Rgba { r, g, b, a: alpha }.into()
}

/// Large two-column Switchblade-style Answer card (`20% off 150  =  120`).
pub fn render_hero_math_card(
    ix: usize,
    m: &MathResult,
    is_selected: bool,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let view_click = view;
    div()
        .w_full()
        .py(px(4.0))
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_muted)
                .px(px(6.0))
                .pb(px(4.0))
                .child("Answer"),
        )
        .child(
            div()
                .id(("hero_math", ix))
                .w_full()
                .h(px(76.0))
                .rounded(px(11.0))
                .px(px(20.0))
                .bg(if is_selected {
                    theme.row_selected
                } else {
                    theme.surface
                })
                .border_1()
                .border_color(if is_selected {
                    theme.badge_math_text.opacity(0.28)
                } else {
                    theme.border
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                    let _ = view_click.update(cx, |this, cx| {
                        this.activate_index(ix, false, cx);
                    });
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(18.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(theme.text_secondary)
                        .truncate()
                        .child(m.expression.clone()),
                )
                .child(
                    div()
                        .px(px(14.0))
                        .font_family(mono_font.clone())
                        .text_size(px(18.0))
                        .text_color(theme.text_muted)
                        .child("="),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(mono_font.clone())
                        .text_size(px(22.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(m.formatted.clone()),
                ),
        )
}

/// Live Color Converter card with swatch + Hex / RGB / HSL readouts.
pub fn render_color_card(
    ix: usize,
    c: &ColorResult,
    is_selected: bool,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let swatch: Hsla = Rgba {
        r: c.rgba[0],
        g: c.rgba[1],
        b: c.rgba[2],
        a: c.rgba[3],
    }
    .into();
    let hex_c = c.hex.clone();
    let rgb_c = c.rgb.clone();
    let hsl_c = c.hsl.clone();
    let v1 = view.clone();
    let v2 = view.clone();
    let v3 = view;

    div()
        .w_full()
        .py(px(4.0))
        .child(
            div()
                .id(("hero_color", ix))
                .w_full()
                .h(px(68.0))
                .rounded(px(11.0))
                .px(px(16.0))
                .bg(if is_selected {
                    theme.row_selected
                } else {
                    theme.surface
                })
                .border_1()
                .border_color(if is_selected {
                    theme.accent.opacity(0.24)
                } else {
                    theme.border
                })
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded(px(9.0))
                        .bg(swatch)
                        .border_1()
                        .border_color(theme.border),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .font_family(mono_font.clone())
                        .text_size(px(12.0))
                        .child(color_chip("HEX", &hex_c.clone(), theme, move |cx| {
                            let _ = v1.update(cx, |this, cx| this.copy_text_and_hint(&hex_c, cx));
                        }))
                        .child(color_chip("RGB", &rgb_c.clone(), theme, move |cx| {
                            let _ = v2.update(cx, |this, cx| this.copy_text_and_hint(&rgb_c, cx));
                        }))
                        .child(color_chip("HSL", &hsl_c.clone(), theme, move |cx| {
                            let _ = v3.update(cx, |this, cx| this.copy_text_and_hint(&hsl_c, cx));
                        })),
                ),
        )
}

fn color_chip(
    label: &str,
    value: &str,
    theme: &ResolvedTheme,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("color_chip_{label}_{value}")))
        .flex_1()
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(theme.background.opacity(0.65))
        .border_1()
        .border_color(theme.border_subtle)
        .cursor_pointer()
        .hover(|s| s.border_color(theme.accent.opacity(0.35)))
        .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
            on_click(cx);
        })
        .flex()
        .flex_col()
        .gap(px(1.0))
        .child(
            div()
                .text_size(px(9.0))
                .text_color(theme.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .truncate()
                .child(value.to_string()),
        )
}

/// Interactive Storage Explorer with left folder list + right radial sunburst chart.
#[allow(clippy::too_many_arguments)]
pub fn render_storage_view(
    snapshot: Option<&StorageSnapshot>,
    scanning: bool,
    filter: &str,
    selected_idx: usize,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let Some(snap) = snapshot else {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(theme.text_muted)
            .child(if scanning {
                "Scanning disk usage…"
            } else {
                "No storage data"
            })
            .into_any_element();
    };

    let q_lower = filter.trim().to_ascii_lowercase();
    let visible: Vec<(usize, &_)> = snap
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| q_lower.is_empty() || e.name.to_ascii_lowercase().contains(&q_lower))
        .take(12)
        .collect();

    let sel_entry = visible
        .get(selected_idx.min(visible.len().saturating_sub(1)))
        .map(|(_, e)| *e);
    let center_size = sel_entry
        .map(|e| e.size_label())
        .unwrap_or_else(|| ports::format_bytes(snap.total_bytes));
    let center_name = sel_entry
        .map(|e| e.name.clone())
        .unwrap_or_else(|| "Folder".to_string());

    let root_name = snap
        .root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| snap.root.display().to_string());

    // Build sunburst segment specs for GPUI canvas
    let total_f = snap.total_bytes.max(1) as f32;
    let chart_entries: Vec<(usize, f32, bool, Vec<f32>)> = visible
        .iter()
        .enumerate()
        .filter(|(_, (_, e))| e.bytes > 0)
        .map(|(row_i, (orig_i, e))| {
            let frac = (e.bytes as f32 / total_f).max(0.015);
            let subs: Vec<f32> = e
                .sub_bytes
                .iter()
                .map(|b| (*b as f32 / e.bytes.max(1) as f32).clamp(0.03, 1.0))
                .collect();
            (*orig_i, frac, row_i == selected_idx, subs)
        })
        .collect();

    let border_col = theme.background;
    let item_count_str = format!("{} items", format_with_commas(snap.item_count));
    let free_str = format!(
        "{} free{}",
        snap.free_label(),
        if scanning { " · Scanning…" } else { " · Scan complete" }
    );

    let left_list = div()
        .w(px(330.0))
        .h_full()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .overflow_hidden()
        .child(
            div()
                .px(px(10.0))
                .pb(px(4.0))
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .truncate()
                .child(root_name),
        )
        .children(visible.iter().enumerate().map(|(row_i, (orig_i, entry))| {
            let is_sel = row_i == selected_idx;
            let dot_col = palette_color(*orig_i, 1.0);
            let v_click = view.clone();
            let v_hov = view.clone();
            div()
                .id(("st_row", row_i))
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(7.0))
                .bg(if is_sel {
                    theme.row_selected
                } else {
                    Hsla::transparent_black()
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .on_hover(move |hov, _w, cx| {
                    if *hov {
                        let _ = v_hov.update(cx, |this, cx| {
                            this.set_subview_selected(row_i, cx);
                        });
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
                    let _ = v_click.update(cx, |this, cx| {
                        this.activate_storage_row(row_i, cx);
                    });
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_w_0()
                        .child(div().size(px(7.0)).rounded(px(4.0)).bg(dot_col))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(if is_sel {
                                    theme.text_primary
                                } else {
                                    theme.text_secondary
                                })
                                .truncate()
                                .child(entry.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .font_family(mono_font.clone())
                        .text_size(px(11.0))
                        .text_color(if is_sel {
                            theme.text_primary
                        } else {
                            theme.text_muted
                        })
                        .child(entry.size_label())
                        .when(entry.is_dir, |el| el.child("›")),
                )
        }))
        .child(
            div()
                .mt_auto()
                .pt(px(6.0))
                .px(px(10.0))
                .text_size(px(10.5))
                .text_color(theme.text_muted)
                .child(free_str),
        );

    let sunburst = div()
        .relative()
        .flex_1()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .size(px(238.0))
                .child(
                    canvas(
                        move |_bounds, _w, _cx| (),
                        move |bounds, _, window, _cx| {
                            let cx_p = f32::from(bounds.origin.x + bounds.size.width * 0.5);
                            let cy_p = f32::from(bounds.origin.y + bounds.size.height * 0.5);
                            let r_inner = 56.0f32;
                            let r_mid = 88.0f32;
                            let r_outer = 114.0f32;

                            let sum: f32 = chart_entries.iter().map(|(_, f, _, _)| *f).sum::<f32>().max(0.001);
                            let mut angle = -PI * 0.5;
                            let gap = 0.025f32;

                            for (orig_i, frac, is_sel, subs) in &chart_entries {
                                let sweep = (*frac / sum) * (2.0 * PI);
                                let a0 = angle + gap * 0.5;
                                let a1 = (angle + sweep - gap * 0.5).max(a0 + 0.01);
                                let alpha = if *is_sel { 0.98 } else { 0.72 };
                                let col = palette_color(*orig_i, alpha);
                                if let Some(path) = build_ring_wedge(cx_p, cy_p, r_inner, r_mid, a0, a1) {
                                    window.paint_path(path, col);
                                }
                                if *is_sel {
                                    if let Some(stroke_p) = build_ring_wedge(cx_p, cy_p, r_inner - 1.0, r_mid + 1.0, a0, a1) {
                                        let _ = stroke_p;
                                    }
                                }

                                // Outer ring slices for sub-children
                                if !subs.is_empty() && sweep > 0.08 {
                                    let sub_sum: f32 = subs.iter().sum::<f32>().max(0.001);
                                    let mut sa = a0;
                                    for sf in subs {
                                        let ss = (*sf / sub_sum) * (a1 - a0);
                                        let sa0 = sa + 0.008;
                                        let sa1 = (sa + ss - 0.008).max(sa0 + 0.005);
                                        let scol = palette_color(*orig_i, if *is_sel { 0.78 } else { 0.45 });
                                        if let Some(sp) = build_ring_wedge(cx_p, cy_p, r_mid + 3.0, r_outer, sa0, sa1) {
                                            window.paint_path(sp, scol);
                                        }
                                        sa += ss;
                                    }
                                }

                                angle += sweep;
                            }

                            // Center cutout ring
                            let _ = border_col;
                        },
                    )
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .px(px(62.0))
                        .child(
                            div()
                                .font_family(mono_font.clone())
                                .text_size(px(16.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme.text_primary)
                                .child(center_size),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(theme.text_secondary)
                                .truncate()
                                .child(center_name),
                        ),
                ),
        )
        .child(
            div()
                .pt(px(8.0))
                .text_size(px(10.5))
                .text_color(theme.text_muted)
                .child(item_count_str),
        );

    div()
        .size_full()
        .px(px(12.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(left_list)
        .child(sunburst)
        .into_any_element()
}

fn build_ring_wedge(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
) -> Option<gpui::Path<gpui::Pixels>> {
    let steps = (((a1 - a0).abs() * 20.0).ceil() as usize).clamp(4, 48);
    let mut b = PathBuilder::fill();
    b.move_to(point(px(cx + r_out * a0.cos()), px(cy + r_out * a0.sin())));
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        b.line_to(point(px(cx + r_out * a.cos()), px(cy + r_out * a.sin())));
    }
    for i in (0..=steps).rev() {
        let t = i as f32 / steps as f32;
        let a = a0 + (a1 - a0) * t;
        b.line_to(point(px(cx + r_in * a.cos()), px(cy + r_in * a.sin())));
    }
    b.close();
    b.build().ok()
}

fn format_with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Ports & Processes Dashboard.
pub fn render_ports_view(
    entries: &[PortProcessEntry],
    show_processes: bool,
    selected_idx: usize,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let v_tab1 = view.clone();
    let v_tab2 = view.clone();

    let tabs = div()
        .px(px(14.0))
        .pt(px(8.0))
        .pb(px(6.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(tab_chip(
                    "Listening Ports",
                    !show_processes,
                    theme,
                    move |cx| {
                        let _ = v_tab1.update(cx, |this, cx| this.set_ports_mode(false, cx));
                    },
                ))
                .child(tab_chip(
                    "Processes",
                    show_processes,
                    theme,
                    move |cx| {
                        let _ = v_tab2.update(cx, |this, cx| this.set_ports_mode(true, cx));
                    },
                )),
        )
        .child(
            div()
                .text_size(px(10.5))
                .font_family(mono_font.clone())
                .text_color(theme.text_muted)
                .child(format!("{} active", entries.len())),
        );

    let max_mem = entries
        .iter()
        .map(|e| e.memory_bytes)
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let list = if entries.is_empty() {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.5))
            .text_color(theme.text_muted)
            .child("No matching ports or processes")
            .into_any_element()
    } else {
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .px(px(10.0))
            .pb(px(6.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(entries.iter().take(11).enumerate().map(|(ix, entry)| {
                let is_sel = ix == selected_idx;
                let mem_ratio = (entry.memory_bytes as f32 / max_mem).clamp(0.03, 1.0);
                let badge_col = match entry.kind {
                    EntryKind::TcpPort => theme.badge_store_text,
                    EntryKind::UdpPort => theme.badge_math_text,
                    EntryKind::Process => theme.badge_system_text,
                };
                let v_click = view.clone();
                let v_hov = view.clone();
                div()
                    .id(("port_row", ix))
                    .h(px(33.0))
                    .px(px(10.0))
                    .rounded(px(7.0))
                    .bg(if is_sel {
                        theme.row_selected
                    } else {
                        Hsla::transparent_black()
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .on_hover(move |hov, _w, cx| {
                        if *hov {
                            let _ = v_hov.update(cx, |this, cx| {
                                this.set_subview_selected(ix, cx);
                            });
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
                        let _ = v_click.update(cx, |this, cx| {
                            this.kill_selected_port(ix, false, cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.0))
                            .min_w_0()
                            .child(
                                div()
                                    .w(px(76.0))
                                    .font_family(mono_font.clone())
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(badge_col)
                                    .child(entry.display_key()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .font_family(mono_font.clone())
                                    .text_size(px(10.0))
                                    .text_color(theme.text_muted)
                                    .child(format!("PID {}", entry.pid)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(56.0))
                                    .h(px(4.0))
                                    .rounded(px(2.0))
                                    .bg(theme.border)
                                    .child(
                                        div()
                                            .h_full()
                                            .w(px(56.0 * mem_ratio))
                                            .rounded(px(2.0))
                                            .bg(badge_col.opacity(0.75)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(52.0))
                                    .flex()
                                    .justify_end()
                                    .font_family(mono_font.clone())
                                    .text_size(px(11.0))
                                    .text_color(theme.text_secondary)
                                    .child(entry.memory_label()),
                            ),
                    )
            }))
            .into_any_element()
    };

    div().size_full().flex().flex_col().child(tabs).child(list)
}

fn tab_chip(
    label: &str,
    active: bool,
    theme: &ResolvedTheme,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("tab_chip_{label}")))
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .bg(if active {
            theme.row_selected
        } else {
            Hsla::transparent_black()
        })
        .border_1()
        .border_color(if active {
            theme.accent.opacity(0.22)
        } else {
            theme.border_subtle
        })
        .cursor_pointer()
        .text_size(px(11.0))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if active {
            theme.text_primary
        } else {
            theme.text_muted
        })
        .on_mouse_down(MouseButton::Left, move |_, _w, cx| on_click(cx))
        .child(label.to_string())
}

/// Clipboard History view: left list + right rich preview pane (text, color swatch, image thumbnail).
pub fn render_clipboard_view(
    items: &[ClipItem],
    selected_idx: usize,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    if items.is_empty() {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .text_size(px(12.5))
            .text_color(theme.text_muted)
            .child("Clipboard history is empty")
            .child(
                div()
                    .text_size(px(11.0))
                    .child("Copy text or screenshots — Velvet records them locally."),
            )
            .into_any_element();
    }

    let sel = &items[selected_idx.min(items.len().saturating_sub(1))];

    let left = div()
        .w(px(280.0))
        .flex_shrink_0()
        .h_full()
        .border_r_1()
        .border_color(theme.border_subtle)
        .px(px(8.0))
        .py(px(6.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .overflow_hidden()
        .children(items.iter().take(10).enumerate().map(|(ix, it)| {
            let is_sel = ix == selected_idx;
            let one_line: String = it
                .text
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(44)
                .collect();
            let v_click = view.clone();
            let v_hov = view.clone();
            div()
                .id(("cb_row", ix))
                .h(px(36.0))
                .px(px(9.0))
                .rounded(px(7.0))
                .bg(if is_sel {
                    theme.row_selected
                } else {
                    Hsla::transparent_black()
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .on_hover(move |hov, _w, cx| {
                    if *hov {
                        let _ = v_hov.update(cx, |this, cx| this.set_subview_selected(ix, cx));
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
                    let _ = v_click.update(cx, |this, cx| this.activate_clipboard_row(ix, false, cx));
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .min_w_0()
                        .child(match &it.kind {
                            ClipKind::Color(hex) => {
                                let col = crate::config::parse_hex_color(hex, "#666666");
                                div().size(px(12.0)).rounded(px(3.0)).bg(col).border_1().border_color(theme.border).into_any_element()
                            }
                            ClipKind::Image { .. } => {
                                if let Some(th) = &it.thumbnail {
                                    img(th.clone()).size(px(20.0)).rounded(px(3.0)).into_any_element()
                                } else {
                                    div().text_size(px(11.0)).text_color(theme.badge_store_text).child("IMG").into_any_element()
                                }
                            }
                            ClipKind::Url => div()
                                .font_family(mono_font.clone())
                                .text_size(px(10.0))
                                .text_color(theme.badge_math_text)
                                .child("URL")
                                .into_any_element(),
                            ClipKind::Text => div()
                                .font_family(mono_font.clone())
                                .text_size(px(10.0))
                                .text_color(theme.text_muted)
                                .child("TXT")
                                .into_any_element(),
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_size(px(12.0))
                                .text_color(if is_sel {
                                    theme.text_primary
                                } else {
                                    theme.text_secondary
                                })
                                .truncate()
                                .child(one_line),
                        ),
                )
                .when(it.pinned, |el| {
                    el.child(
                        div()
                            .text_size(px(10.0))
                            .text_color(theme.accent)
                            .child("●"),
                    )
                })
        }));

    let preview_body = match &sel.kind {
        ClipKind::Image { width, height } => {
            let max_w = 310.0f32;
            let max_h = 210.0f32;
            let aspect = (*width as f32).max(1.0) / (*height as f32).max(1.0);
            let (disp_w, disp_h) = if aspect > max_w / max_h {
                (max_w, (max_w / aspect).max(24.0))
            } else {
                ((max_h * aspect).max(24.0), max_h)
            };
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .when_some(sel.thumbnail.clone(), |el, th| {
                    el.child(
                        div()
                            .rounded(px(8.0))
                            .overflow_hidden()
                            .border_1()
                            .border_color(theme.border)
                            .child(img(th).w(px(disp_w)).h(px(disp_h))),
                    )
                })
                .child(
                    div()
                        .font_family(mono_font.clone())
                        .text_size(px(11.0))
                        .text_color(theme.text_secondary)
                        .child(format!("{width} × {height} px")),
                )
                .into_any_element()
        }
        ClipKind::Color(hex) => {
            let col = crate::config::parse_hex_color(hex, "#666666");
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(72.0))
                        .rounded(px(14.0))
                        .bg(col)
                        .border_1()
                        .border_color(theme.border),
                )
                .child(
                    div()
                        .font_family(mono_font.clone())
                        .text_size(px(15.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text_primary)
                        .child(hex.clone()),
                )
                .into_any_element()
        }
        _ => {
            let preview_text: String = sel.text.chars().take(1200).collect();
            div()
                .flex_1()
                .w_full()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .p(px(12.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border_subtle)
                .font_family(mono_font.clone())
                .text_size(px(11.5))
                .text_color(theme.text_primary)
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .child(preview_text),
                )
                .into_any_element()
        }
    };

    let meta = format!(
        "{}{}{}",
        if sel.pinned { "Pinned · " } else { "" },
        if sel.source_app.is_empty() {
            "Local"
        } else {
            &sel.source_app
        },
        format!(" · {}", clipboard::relative_time_label(sel.timestamp_unix)),
    );

    let right = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(preview_body)
        .child(
            div()
                .text_size(px(10.5))
                .text_color(theme.text_muted)
                .child(meta),
        );

    div().size_full().flex().child(left).child(right).into_any_element()
}

/// Timers & Countdowns view with quick presets and live ticking progress bars.
pub fn render_timers_view(
    timers: &[ActiveTimer],
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let presets = [("5m", "5m Break"), ("15m", "15m Tea"), ("25m", "25m Focus"), ("1h", "1h Timer")];
    let preset_row = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .children(presets.iter().map(|(spec, label)| {
            let spec_s = (*spec).to_string();
            let lbl_s = (*label).to_string();
            let v = view.clone();
            div()
                .id(SharedString::from(format!("tm_preset_{spec_s}")))
                .flex_1()
                .py(px(8.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border_subtle)
                .cursor_pointer()
                .hover(|s| s.bg(theme.row_selected).border_color(theme.accent.opacity(0.25)))
                .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
                    let _ = v.update(cx, |this, cx| this.start_timer_spec(&spec_s, cx));
                })
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(lbl_s)
        }));

    let body = if timers.is_empty() {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.0))
            .text_size(px(12.5))
            .text_color(theme.text_muted)
            .child("No active timers")
            .child(
                div()
                    .text_size(px(11.0))
                    .child("Type e.g. \"10m coffee\" or \"90s\" and press Enter."),
            )
            .into_any_element()
    } else {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(timers.iter().map(|t| {
                let tid = t.id;
                let v_pause = view.clone();
                let v_cancel = view.clone();
                let prog = t.progress();
                div()
                    .p(px(12.0))
                    .rounded(px(10.0))
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .font_family(mono_font.clone())
                                            .text_size(px(20.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme.text_primary)
                                            .child(t.format_remaining()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(theme.text_secondary)
                                            .child(t.label.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(tab_chip(
                                        if t.paused { "Resume" } else { "Pause" },
                                        false,
                                        theme,
                                        move |cx| {
                                            let _ = v_pause.update(cx, |this, cx| {
                                                this.toggle_timer_pause(tid, cx);
                                            });
                                        },
                                    ))
                                    .child(tab_chip("Cancel", false, theme, move |cx| {
                                        let _ = v_cancel.update(cx, |this, cx| {
                                            this.cancel_timer(tid, cx);
                                        });
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .w_full()
                            .rounded(px(2.0))
                            .bg(theme.border)
                            .child(
                                div()
                                    .h_full()
                                    .w(px(600.0 * prog))
                                    .rounded(px(2.0))
                                    .bg(theme.accent),
                            ),
                    )
            }))
            .into_any_element()
    };

    div()
        .size_full()
        .p(px(14.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(preset_row)
        .child(body)
}

/// Weather dashboard sub-view with °C/°F toggle, hero temp, hourly strip, and 5-day forecast bars.
pub fn render_weather_view(
    data: Option<&WeatherData>,
    error: Option<&str>,
    loading: bool,
    use_fahrenheit: bool,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    let fmt_temp = |c: f32| -> String {
        if use_fahrenheit {
            format!("{:.0}°", c * 9.0 / 5.0 + 32.0)
        } else {
            format!("{:.0}°", c)
        }
    };

    if loading && data.is_none() {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.0))
            .text_color(theme.text_muted)
            .child("Loading weather…")
            .into_any_element();
    }

    if let Some(err) = error {
        if data.is_none() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.5))
                .text_color(theme.badge_system_text)
                .child(err.to_string())
                .into_any_element();
        }
    }

    let Some(w) = data else {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.5))
            .text_color(theme.text_muted)
            .child("Type a city name and press Enter")
            .into_any_element();
    };

    let v_unit = view;
    let hero = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(
                    div()
                        .font_family(mono_font.clone())
                        .text_size(px(46.0))
                        .font_weight(FontWeight::LIGHT)
                        .text_color(theme.text_primary)
                        .child(fmt_temp(w.temp_c)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(format!("{} · {}", w.city, w.region)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.text_secondary)
                                .child(WeatherData::condition_label(w.weather_code)),
                        )
                        .child(
                            div()
                                .font_family(mono_font.clone())
                                .text_size(px(11.0))
                                .text_color(theme.text_muted)
                                .child(format!("H {}  L {}", fmt_temp(w.high_c), fmt_temp(w.low_c))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .child(tab_chip(
                            if use_fahrenheit { "°F" } else { "°C" },
                            true,
                            theme,
                            move |cx| {
                                let _ = v_unit.update(cx, |this, cx| this.toggle_weather_unit(cx));
                            },
                        )),
                )
                .child(
                    div()
                        .font_family(mono_font.clone())
                        .text_size(px(10.5))
                        .text_color(theme.text_secondary)
                        .child(format!(
                            "Feels {} · {}% · {:.0} km/h",
                            fmt_temp(w.feels_like_c),
                            w.humidity,
                            w.wind_kmh
                        )),
                ),
        );

    let hourly_strip = div()
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border_subtle)
        .flex()
        .items_center()
        .justify_between()
        .children(w.hourly.iter().enumerate().map(|(i, h)| {
            div()
                .flex_1()
                .py(px(4.0))
                .rounded(px(7.0))
                .bg(if i == 0 {
                    theme.row_selected
                } else {
                    Hsla::transparent_black()
                })
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .text_color(theme.text_muted)
                        .child(h.label.clone()),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .child(WeatherData::condition_glyph(h.weather_code)),
                )
                .child(
                    div()
                        .font_family(mono_font.clone())
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_primary)
                        .child(fmt_temp(h.temp_c)),
                )
        }));

    let week_min = w.daily.iter().map(|d| d.min_c).fold(f32::INFINITY, f32::min);
    let week_max = w.daily.iter().map(|d| d.max_c).fold(f32::NEG_INFINITY, f32::max);
    let span = (week_max - week_min).max(1.0);

    let daily_list = div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .children(w.daily.iter().map(|d| {
            let start_frac = ((d.min_c - week_min) / span).clamp(0.0, 1.0);
            let width_frac = ((d.max_c - d.min_c) / span).clamp(0.08, 1.0 - start_frac);
            let bar_w = 180.0f32;
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(6.0))
                .child(
                    div()
                        .w(px(52.0))
                        .text_size(px(11.5))
                        .text_color(theme.text_primary)
                        .child(d.day.clone()),
                )
                .child(
                    div()
                        .w(px(22.0))
                        .text_size(px(12.0))
                        .child(WeatherData::condition_glyph(d.weather_code)),
                )
                .child(
                    div()
                        .w(px(34.0))
                        .font_family(mono_font.clone())
                        .text_size(px(10.5))
                        .text_color(theme.badge_store_text)
                        .child(if d.precip_prob > 0 {
                            format!("{}%", d.precip_prob)
                        } else {
                            String::new()
                        }),
                )
                .child(
                    div()
                        .w(px(34.0))
                        .font_family(mono_font.clone())
                        .text_size(px(11.0))
                        .text_color(theme.text_muted)
                        .child(fmt_temp(d.min_c)),
                )
                .child(
                    div()
                        .relative()
                        .w(px(bar_w))
                        .h(px(5.0))
                        .rounded(px(3.0))
                        .bg(theme.border)
                        .child(
                            div()
                                .absolute()
                                .left(px(bar_w * start_frac))
                                .w(px(bar_w * width_frac))
                                .h_full()
                                .rounded(px(3.0))
                                .bg(palette_color(3, 0.90)),
                        ),
                )
                .child(
                    div()
                        .w(px(34.0))
                        .font_family(mono_font.clone())
                        .text_size(px(11.0))
                        .text_color(theme.text_primary)
                        .child(fmt_temp(d.max_c)),
                )
        }));

    div()
        .size_full()
        .px(px(18.0))
        .py(px(14.0))
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(10.0))
        .child(hero)
        .child(hourly_strip)
        .child(daily_list)
        .into_any_element()
}

/// Filterable `Ctrl+K` Actions menu anchored at the bottom-right above the footer bar.
pub fn render_actions_menu(
    actions: &[ActionEntry],
    selected_idx: usize,
    filter: &str,
    theme: &ResolvedTheme,
    mono_font: &SharedString,
    view: WeakEntity<LauncherView>,
) -> impl IntoElement {
    div()
        .absolute()
        .right(px(14.0))
        .bottom(px(38.0))
        .w(px(236.0))
        .rounded(px(10.0))
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .p(px(6.0))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .children(actions.iter().enumerate().map(|(ix, act)| {
            let is_sel = ix == selected_idx;
            let v_click = view.clone();
            let v_hov = view.clone();
            div()
                .id(("act_item", ix))
                .h(px(30.0))
                .px(px(10.0))
                .rounded(px(6.0))
                .bg(if is_sel {
                    theme.row_selected
                } else {
                    Hsla::transparent_black()
                })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .on_hover(move |hov, _w, cx| {
                    if *hov {
                        let _ = v_hov.update(cx, |this, cx| {
                            this.set_action_selected(ix, cx);
                        });
                    }
                })
                .on_mouse_down(MouseButton::Left, move |_, _w, cx| {
                    let _ = v_click.update(cx, |this, cx| {
                        this.execute_action_menu_index(ix, cx);
                    });
                })
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(if act.danger {
                            theme.badge_system_text
                        } else {
                            theme.text_primary
                        })
                        .child(act.label.clone()),
                )
                .when_some(act.shortcut.clone(), |el, sc| {
                    el.child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .font_family(mono_font.clone())
                            .text_size(px(9.5))
                            .text_color(theme.text_muted)
                            .child(sc),
                    )
                })
        }))
        .child(
            div()
                .mt(px(4.0))
                .pt(px(5.0))
                .px(px(8.0))
                .border_t_1()
                .border_color(theme.border_subtle)
                .text_size(px(11.0))
                .text_color(if filter.is_empty() {
                    theme.text_muted
                } else {
                    theme.text_primary
                })
                .child(if filter.is_empty() {
                    "Filter actions…".to_string()
                } else {
                    filter.to_string()
                }),
        )
}
