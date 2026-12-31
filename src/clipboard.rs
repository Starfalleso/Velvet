//! Local-only clipboard history watcher with password-manager privacy guards,
//! image thumbnail capture, smart type detection, and persistent pinned snippets.

use std::ffi::{c_void, OsStr};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_channel::Sender;
use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use smallvec::smallvec;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::commands::AppCommand;
use crate::config::ClipboardConfig;
use crate::ports;

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;
const GMEM_MOVEABLE: u32 = 0x0002;
const MAX_IMAGES_IN_MEMORY: usize = 6;
const MAX_IMAGE_TOTAL_BYTES: usize = 20 * 1024 * 1024;

#[link(name = "user32")]
extern "system" {
    fn GetClipboardSequenceNumber() -> u32;
    fn OpenClipboard(hwnd_new_owner: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> HANDLE;
    fn SetClipboardData(format: u32, h_mem: HANDLE) -> HANDLE;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalLock(h_mem: HGLOBAL) -> *mut c_void;
    fn GlobalUnlock(h_mem: HGLOBAL) -> i32;
    fn GlobalSize(h_mem: HGLOBAL) -> usize;
    fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> HGLOBAL;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Url,
    Color(String),
    Image { width: u32, height: u32 },
}

#[derive(Clone)]
pub struct ClipItem {
    pub id: u64,
    pub kind: ClipKind,
    pub text: String,
    pub source_app: String,
    pub timestamp_unix: u64,
    pub pinned: bool,
    pub image_dib: Option<Arc<Vec<u8>>>,
    pub thumbnail: Option<Arc<RenderImage>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PinnedSnippet {
    text: String,
    source_app: String,
    timestamp_unix: u64,
}

#[derive(Default)]
pub struct ClipboardStore {
    next_id: u64,
    pub items: Vec<ClipItem>,
    pub last_seq: u32,
}

static STORE: OnceLock<Mutex<ClipboardStore>> = OnceLock::new();
static IGNORE_NEXT_SEQ: OnceLock<Mutex<Option<u32>>> = OnceLock::new();

fn store() -> &'static Mutex<ClipboardStore> {
    STORE.get_or_init(|| {
        let mut s = ClipboardStore::default();
        s.load_pins();
        Mutex::new(s)
    })
}

fn pins_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("velvet")
        .join("clipboard_pins.json")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl ClipboardStore {
    fn load_pins(&mut self) {
        let path = pins_path();
        let Ok(raw) = fs::read_to_string(&path) else {
            return;
        };
        let Ok(pins) = serde_json::from_str::<Vec<PinnedSnippet>>(&raw) else {
            return;
        };
        for p in pins {
            self.next_id += 1;
            self.items.push(ClipItem {
                id: self.next_id,
                kind: detect_text_kind(&p.text),
                text: p.text,
                source_app: p.source_app,
                timestamp_unix: p.timestamp_unix,
                pinned: true,
                image_dib: None,
                thumbnail: None,
            });
        }
    }

    fn save_pins(&self) {
        let pins: Vec<PinnedSnippet> = self
            .items
            .iter()
            .filter(|it| it.pinned && it.image_dib.is_none())
            .map(|it| PinnedSnippet {
                text: it.text.clone(),
                source_app: it.source_app.clone(),
                timestamp_unix: it.timestamp_unix,
            })
            .collect();
        let path = pins_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&pins) {
            let _ = fs::write(&path, json);
        }
    }

    fn prune(&mut self, cfg: &ClipboardConfig) {
        let now = now_unix();
        if cfg.ttl_minutes > 0 {
            let ttl_secs = cfg.ttl_minutes * 60;
            self.items
                .retain(|it| it.pinned || now.saturating_sub(it.timestamp_unix) < ttl_secs);
        }

        // Enforce max image count and total memory budget (20 MB)
        let mut img_count = 0usize;
        let mut img_bytes = 0usize;
        self.items.retain(|it| {
            if let Some(dib) = &it.image_dib {
                if it.pinned {
                    return true;
                }
                img_count += 1;
                img_bytes += dib.len();
                img_count <= MAX_IMAGES_IN_MEMORY && img_bytes <= MAX_IMAGE_TOTAL_BYTES
            } else {
                true
            }
        });

        // Enforce max unpinned items
        let max_items = cfg.max_items.max(10);
        let mut unpinned_seen = 0usize;
        self.items.retain(|it| {
            if it.pinned {
                true
            } else {
                unpinned_seen += 1;
                unpinned_seen <= max_items
            }
        });
    }
}

pub fn snapshot_items() -> Vec<ClipItem> {
    let mut items = store()
        .lock()
        .map(|s| s.items.clone())
        .unwrap_or_default();
    items.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.timestamp_unix.cmp(&a.timestamp_unix)).then_with(|| b.id.cmp(&a.id)));
    items
}

pub fn toggle_pin(id: u64) -> bool {
    let Ok(mut s) = store().lock() else {
        return false;
    };
    let mut now_pinned = false;
    if let Some(it) = s.items.iter_mut().find(|it| it.id == id) {
        it.pinned = !it.pinned;
        now_pinned = it.pinned;
    }
    s.save_pins();
    now_pinned
}

pub fn delete_item(id: u64) {
    if let Ok(mut s) = store().lock() {
        s.items.retain(|it| it.id != id);
        s.save_pins();
    }
}

pub fn clear_unpinned() {
    if let Ok(mut s) = store().lock() {
        s.items.retain(|it| it.pinned);
    }
}

pub fn detect_text_kind(text: &str) -> ClipKind {
    let t = text.trim();
    if (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace) {
        return ClipKind::Url;
    }
    if let Some(hex) = crate::math::parse_color_hex(t) {
        return ClipKind::Color(hex);
    }
    ClipKind::Text
}

pub fn relative_time_label(ts: u64) -> String {
    let delta = now_unix().saturating_sub(ts);
    if delta < 10 {
        "just now".to_string()
    } else if delta < 60 {
        format!("{delta}s ago")
    } else if delta < 3600 {
        format!("{}m ago", delta / 60)
    } else if delta < 86400 {
        format!("{}h ago", delta / 3600)
    } else {
        format!("{}d ago", delta / 86400)
    }
}

fn foreground_app_name() -> String {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return String::new();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == 0 {
            return String::new();
        }
        ports::query_process_path(pid)
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default()
    }
}

unsafe fn register_fmt(name: &str) -> u32 {
    let w: Vec<u16> = OsStr::new(name).encode_wide().chain(Some(0)).collect();
    RegisterClipboardFormatW(w.as_ptr())
}

/// Checks Windows' password-manager privacy flags (`CanIncludeInClipboardHistory` == 0 or
/// `ExcludeClipboardContentFromMonitorProcessing` present).
unsafe fn is_excluded_by_privacy_flags() -> bool {
    let exclude_fmt = register_fmt("ExcludeClipboardContentFromMonitorProcessing");
    if exclude_fmt != 0 && IsClipboardFormatAvailable(exclude_fmt) != 0 {
        return true;
    }

    let can_hist_fmt = register_fmt("CanIncludeInClipboardHistory");
    if can_hist_fmt != 0 && IsClipboardFormatAvailable(can_hist_fmt) != 0 {
        let h = GetClipboardData(can_hist_fmt);
        if !h.0.is_null() {
            let ptr = GlobalLock(HGLOBAL(h.0));
            if !ptr.is_null() {
                let sz = GlobalSize(HGLOBAL(h.0));
                let allow = if sz >= 4 {
                    *(ptr as *const u32) != 0
                } else {
                    true
                };
                let _ = GlobalUnlock(HGLOBAL(h.0));
                if !allow {
                    return true;
                }
            }
        }
    }

    false
}

unsafe fn read_clipboard_text() -> Option<String> {
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
        return None;
    }
    let h = GetClipboardData(CF_UNICODETEXT);
    if h.0.is_null() {
        return None;
    }
    let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let max_words = GlobalSize(HGLOBAL(h.0)) / 2;
    let slice = std::slice::from_raw_parts(ptr, max_words);
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    let text = String::from_utf16_lossy(&slice[..len]);
    let _ = GlobalUnlock(HGLOBAL(h.0));
    (!text.is_empty()).then_some(text)
}

fn rgba_to_render_image(dyn_img: image::DynamicImage) -> Option<Arc<RenderImage>> {
    let resized = dyn_img.thumbnail(320, 220).to_rgba8();
    let (w, h) = resized.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut bgra = resized.into_raw();
    let all_zero_alpha = bgra.chunks_exact(4).all(|p| p[3] == 0);
    // GPUI RenderImage expects BGRA channel order; fix BGRX images with zeroed alpha.
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        if all_zero_alpha {
            px[3] = 255;
        }
    }
    let buf: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, bgra)?;
    Some(Arc::new(RenderImage::new(smallvec![Frame::new(buf)])))
}

unsafe fn read_clipboard_png_thumb() -> Option<(u32, u32, Arc<RenderImage>)> {
    let png_fmt = register_fmt("PNG");
    if png_fmt == 0 || IsClipboardFormatAvailable(png_fmt) == 0 {
        return None;
    }
    let h = GetClipboardData(png_fmt);
    if h.0.is_null() {
        return None;
    }
    let ptr = GlobalLock(HGLOBAL(h.0)) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let size = GlobalSize(HGLOBAL(h.0));
    if size < 24 || size > 24 * 1024 * 1024 {
        let _ = GlobalUnlock(HGLOBAL(h.0));
        return None;
    }
    let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
    let _ = GlobalUnlock(HGLOBAL(h.0));

    let dyn_img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    let w = dyn_img.width();
    let h = dyn_img.height();
    let thumb = rgba_to_render_image(dyn_img)?;
    Some((w, h, thumb))
}

unsafe fn read_clipboard_dib() -> Option<(Vec<u8>, u32, u32, Option<Arc<RenderImage>>)> {
    let png_result = read_clipboard_png_thumb();

    let dib = if IsClipboardFormatAvailable(CF_DIB) != 0 {
        let h = GetClipboardData(CF_DIB);
        if !h.0.is_null() {
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u8;
            if !ptr.is_null() {
                let size = GlobalSize(HGLOBAL(h.0));
                let out = if (40..=24 * 1024 * 1024).contains(&size) {
                    Some(std::slice::from_raw_parts(ptr, size).to_vec())
                } else {
                    None
                };
                let _ = GlobalUnlock(HGLOBAL(h.0));
                out
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if let Some((pw, ph, pthumb)) = png_result {
        if let Some(d) = dib {
            return Some((d, pw, ph, Some(pthumb)));
        }
    }

    let dib = dib?;
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    let width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]).unsigned_abs();
    let height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]).unsigned_abs();
    if width == 0 || height == 0 {
        return None;
    }

    let thumb = build_dib_thumbnail(&dib, header_size);
    Some((dib, width, height, thumb))
}

fn build_dib_thumbnail(dib: &[u8], header_size: usize) -> Option<Arc<RenderImage>> {
    if dib.len() < header_size || header_size < 40 {
        return None;
    }
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let colors_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
    let palette_bytes = if bit_count <= 8 {
        let n = if colors_used > 0 {
            colors_used as usize
        } else {
            1usize << bit_count
        };
        n * 4
    } else {
        0
    };
    // BITMAPINFOHEADER (40 bytes) with BI_BITFIELDS (3) or BI_ALPHABITFIELDS (6)
    // stores 3 or 4 u32 color masks immediately after the header.
    let mask_bytes = if header_size == 40 && compression == 3 {
        12
    } else if header_size == 40 && compression == 6 {
        16
    } else {
        0
    };

    let pixel_offset = 14 + header_size + mask_bytes + palette_bytes;
    let file_size = 14 + dib.len();
    let mut bmp = Vec::with_capacity(file_size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(pixel_offset as u32).to_le_bytes());
    bmp.extend_from_slice(dib);

    let dyn_img = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).ok()?;
    rgba_to_render_image(dyn_img)
}

/// Writes raw text to the Win32 clipboard and marks its sequence number ignored by history.
pub fn write_text_to_clipboard(text: &str) -> bool {
    let wide: Vec<u16> = OsStr::new(text).encode_wide().chain(Some(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        if OpenClipboard(HWND::default()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if !h_mem.0.is_null() {
            let dst = GlobalLock(h_mem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                let _ = GlobalUnlock(h_mem);
                let _ = SetClipboardData(CF_UNICODETEXT, HANDLE(h_mem.0));
            }
        }
        let _ = CloseClipboard();
        let seq = GetClipboardSequenceNumber();
        if let Ok(mut g) = IGNORE_NEXT_SEQ.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some(seq);
        }
    }
    true
}

/// Writes raw DIB bytes back to the Win32 clipboard.
pub fn write_dib_to_clipboard(dib: &[u8]) -> bool {
    unsafe {
        if OpenClipboard(HWND::default()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let h_mem = GlobalAlloc(GMEM_MOVEABLE, dib.len());
        if !h_mem.0.is_null() {
            let dst = GlobalLock(h_mem) as *mut u8;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(dib.as_ptr(), dst, dib.len());
                let _ = GlobalUnlock(h_mem);
                let _ = SetClipboardData(CF_DIB, HANDLE(h_mem.0));
            }
        }
        let _ = CloseClipboard();
        let seq = GetClipboardSequenceNumber();
        if let Ok(mut g) = IGNORE_NEXT_SEQ.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some(seq);
        }
    }
    true
}

/// Spawns the lightweight background clipboard watcher thread (polling sequence number every 400ms).
pub fn spawn_watcher(cfg: ClipboardConfig, tx: Sender<AppCommand>) {
    if !cfg.enabled {
        return;
    }
    std::thread::Builder::new()
        .name("velvet-clipboard".to_string())
        .spawn(move || {
            let mut last_seq = unsafe { GetClipboardSequenceNumber() };
            loop {
                std::thread::sleep(Duration::from_millis(400));
                let seq = unsafe { GetClipboardSequenceNumber() };
                if seq == last_seq {
                    continue;
                }
                last_seq = seq;

                if let Ok(mut ign) = IGNORE_NEXT_SEQ.get_or_init(|| Mutex::new(None)).lock() {
                    if *ign == Some(seq) {
                        *ign = None;
                        continue;
                    }
                }

                let app_name = foreground_app_name();
                if !app_name.is_empty()
                    && cfg
                        .ignored_apps
                        .iter()
                        .any(|pat| app_name.eq_ignore_ascii_case(pat))
                {
                    continue;
                }

                let captured = unsafe {
                    if OpenClipboard(HWND::default()) == 0 {
                        continue;
                    }
                    let excluded = is_excluded_by_privacy_flags();
                    let res = if excluded {
                        None
                    } else if let Some((dib, w, h, thumb)) = read_clipboard_dib() {
                        Some(Captured::Image(dib, w, h, thumb))
                    } else if let Some(text) = read_clipboard_text() {
                        Some(Captured::Text(text))
                    } else {
                        None
                    };
                    let _ = CloseClipboard();
                    res
                };

                let Some(captured) = captured else {
                    continue;
                };

                let changed = if let Ok(mut s) = store().lock() {
                    s.last_seq = seq;
                    match captured {
                        Captured::Text(text) => {
                            if s.items.iter().any(|it| !it.pinned && it.image_dib.is_none() && it.text == text) {
                                s.items.retain(|it| it.pinned || it.image_dib.is_some() || it.text != text);
                            }
                            s.next_id += 1;
                            let item = ClipItem {
                                id: s.next_id,
                                kind: detect_text_kind(&text),
                                text,
                                source_app: app_name,
                                timestamp_unix: now_unix(),
                                pinned: false,
                                image_dib: None,
                                thumbnail: None,
                            };
                            s.items.insert(0, item);
                            s.prune(&cfg);
                            true
                        }
                        Captured::Image(dib, width, height, thumbnail) => {
                            s.next_id += 1;
                            let item = ClipItem {
                                id: s.next_id,
                                kind: ClipKind::Image { width, height },
                                text: format!("Image {width}×{height}"),
                                source_app: app_name,
                                timestamp_unix: now_unix(),
                                pinned: false,
                                image_dib: Some(Arc::new(dib)),
                                thumbnail,
                            };
                            s.items.insert(0, item);
                            s.prune(&cfg);
                            true
                        }
                    }
                } else {
                    false
                };

                if changed {
                    let _ = tx.try_send(AppCommand::ClipboardUpdated);
                }
            }
        })
        .ok();
}

enum Captured {
    Text(String),
    Image(Vec<u8>, u32, u32, Option<Arc<RenderImage>>),
}
