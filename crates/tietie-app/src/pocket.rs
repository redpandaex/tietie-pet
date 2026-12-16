//! 活体桌面工具（Drop-to-Bear）：
//! - 拖文件到一二：收进随身中转兜，随时按住条目直接拖出到微信/浏览器/资源管理器或一键复制文件；
//! - 拖图片到布布：自动无损压体积 + 裁多余透明边（可选转 WebP），结果放剪贴板并收进中转兜；
//! - 按住 `Shift` 拖给任意小熊（或在兜里点「揉掉」）：触发揉纸团动画并安全送入 Windows 回收站。

use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui_kit::{
    App, Bounds, BoxShadow, Context, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent,
    MouseButton, MouseDownEvent, ObjectFit, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, img, point, prelude::*, px, rgb, rgba, size,
};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::{ColorType, ImageEncoder, RgbaImage};
use tietie_core::BearKind;

use crate::platform;
use crate::state::{self, AppState};

pub const POCKET_W: f32 = 304.0;
pub const POCKET_H: f32 = 348.0;

const BG_CARD: u32 = 0xFFFCF8;
const BORDER_CARD: u32 = 0xE6D7C9;
const DIVIDER: u32 = 0xEFE3D8;
const INK_PRIMARY: u32 = 0x3C2922;
const INK_SECONDARY: u32 = 0x7E6659;
const ACCENT: u32 = 0x9B4937;
const BG_SOFT: u32 = 0xF7ECE2;
const BG_SELECTED: u32 = 0xF6DDD0;
const BORDER_SELECTED: u32 = 0xC88A74;
const DANGER_INK: u32 = 0x99423E;
const DANGER_BG: u32 = 0xF7DDDA;
const BADGE_IMG_BG: u32 = 0xFCE8DF;
const BADGE_IMG_INK: u32 = 0xA84B36;
const BADGE_DIR_BG: u32 = 0xE8EFF7;
const BADGE_DIR_INK: u32 = 0x426389;
const BADGE_FILE_BG: u32 = 0xEFE7DF;

#[derive(Debug, Clone)]
pub struct PocketItem {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub is_image: bool,
    pub note: Option<String>,
    pub stashed_by: BearKind,
}

pub struct PocketState {
    pub items: Vec<PocketItem>,
    next_id: u64,
    pub window: Option<WindowHandle<PocketView>>,
    opening: bool,
    window_seq: u64,
    /// 最近一次揉纸团送回收站的动效截止时间（触发 `BreakPose::Paper` 演出）。
    shred_anim: Option<(BearKind, Instant)>,
    /// 最近一次收到文件时持续展示抱包裹动作的截止时间。
    hold_burst_until: Option<(BearKind, Instant)>,
}

impl Default for PocketState {
    fn default() -> Self {
        Self::new()
    }
}

impl PocketState {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
            window: None,
            opening: false,
            window_seq: 0,
            shred_anim: None,
            hold_burst_until: None,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn shred_paper_elapsed(&self, kind: BearKind) -> Option<f32> {
        let (who, started) = self.shred_anim?;
        if who != kind {
            return None;
        }
        let elapsed = started.elapsed().as_secs_f32();
        (elapsed < 1.55).then_some(elapsed)
    }

    pub fn is_holding_burst(&self, kind: BearKind) -> bool {
        self.hold_burst_until
            .is_some_and(|(who, until)| who == kind && Instant::now() < until)
    }

    pub fn stash_paths(&mut self, paths: &[PathBuf], by: BearKind, note: Option<String>) -> usize {
        let mut added = 0;
        for raw in paths {
            if !raw.exists() {
                continue;
            }
            if let Some(existing) = self.items.iter_mut().find(|item| item.path == *raw) {
                if note.is_some() {
                    existing.note = note.clone();
                }
                existing.size_bytes = fs::metadata(raw).map(|m| m.len()).unwrap_or(0);
                continue;
            }
            let meta = fs::metadata(raw).ok();
            let is_dir = meta.as_ref().is_some_and(|m| m.is_dir());
            let size_bytes = if is_dir {
                0
            } else {
                meta.map(|m| m.len()).unwrap_or(0)
            };
            let name = raw
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| raw.display().to_string());
            let is_image = !is_dir && is_supported_image_path(raw);
            let id = self.next_id;
            self.next_id += 1;
            self.items.insert(
                0,
                PocketItem {
                    id,
                    path: raw.clone(),
                    name,
                    size_bytes,
                    is_dir,
                    is_image,
                    note: note.clone(),
                    stashed_by: by,
                },
            );
            added += 1;
        }
        self.items.truncate(24);
        if added > 0 {
            self.hold_burst_until = Some((by, Instant::now() + Duration::from_secs(4)));
        }
        added
    }

    pub fn prune_missing(&mut self) {
        self.items.retain(|item| item.path.exists());
    }
}

pub fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct OptimizedImageResult {
    pub output_path: PathBuf,
    pub old_bytes: u64,
    pub new_bytes: u64,
    pub trimmed: bool,
}

impl OptimizedImageResult {
    pub fn summary_badge(&self) -> String {
        if self.old_bytes > 0 && self.new_bytes < self.old_bytes {
            let pct = ((self.old_bytes - self.new_bytes) as f64 / self.old_bytes as f64 * 100.0)
                .round() as u32;
            if self.trimmed {
                format!("裁边 -{pct}%")
            } else {
                format!("压小 -{pct}%")
            }
        } else if self.trimmed {
            "已裁透明边".to_string()
        } else {
            format_bytes(self.new_bytes)
        }
    }
}

/// 纯本地图片魔法：清理透明脏像素 + 自动裁掉多余透明白边 + 最高压缩重编码（PNG 或无损 WebP），
/// 输出到同目录新文件，不破坏原图。
pub fn optimize_image_file(path: &Path, to_webp: bool) -> Result<OptimizedImageResult> {
    let old_bytes = fs::metadata(path)
        .with_context(|| format!("读取图片信息失败: {}", path.display()))?
        .len();
    let img = image::open(path)
        .with_context(|| format!("解码图片失败: {}", path.display()))?
        .to_rgba8();

    let (cleaned, trimmed) = clean_and_trim_rgba(img);
    let out_path = unique_output_path(path, to_webp);

    if to_webp {
        let file = File::create(&out_path)
            .with_context(|| format!("创建输出文件失败: {}", out_path.display()))?;
        let encoder = WebPEncoder::new_lossless(BufWriter::new(file));
        encoder.encode(
            cleaned.as_raw(),
            cleaned.width(),
            cleaned.height(),
            ColorType::Rgba8.into(),
        )?;
    } else {
        let file = File::create(&out_path)
            .with_context(|| format!("创建输出文件失败: {}", out_path.display()))?;
        let encoder = PngEncoder::new_with_quality(
            BufWriter::new(file),
            CompressionType::Best,
            FilterType::Adaptive,
        );
        encoder.write_image(
            cleaned.as_raw(),
            cleaned.width(),
            cleaned.height(),
            ColorType::Rgba8.into(),
        )?;
    }

    let new_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(OptimizedImageResult {
        output_path: out_path,
        old_bytes,
        new_bytes,
        trimmed,
    })
}

fn clean_and_trim_rgba(mut img: RgbaImage) -> (RgbaImage, bool) {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut any_opaque = false;

    for (x, y, px) in img.enumerate_pixels_mut() {
        if px[3] == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else {
            any_opaque = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }

    if !any_opaque {
        return (img, false);
    }

    // 保留 2px 呼吸边距，仅在四周确实有多余透明边（累计 > 8px）时才裁剪
    let crop_x = min_x.saturating_sub(2);
    let crop_y = min_y.saturating_sub(2);
    let crop_right = (max_x + 3).min(w);
    let crop_bottom = (max_y + 3).min(h);
    let crop_w = crop_right.saturating_sub(crop_x).max(1);
    let crop_h = crop_bottom.saturating_sub(crop_y).max(1);
    let trimmed = (w - crop_w) + (h - crop_h) >= 8;

    if trimmed {
        let sub = image::imageops::crop_imm(&img, crop_x, crop_y, crop_w, crop_h).to_image();
        (sub, true)
    } else {
        (img, false)
    }
}

fn unique_output_path(input: &Path, to_webp: bool) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let ext = if to_webp { "webp" } else { "png" };
    let base_name = if to_webp {
        format!("{stem}.webp")
    } else {
        format!("{stem}_tietie.png")
    };
    let first = parent.join(&base_name);
    if !first.exists() {
        return first;
    }
    for n in 2..=999 {
        let candidate = parent.join(format!("{stem}_tietie_{n}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    first
}

/// 处理拖放到小熊身上的文件：
/// - 按住 `Shift`：直接揉成纸团安全送进回收站；
/// - 拖 1~4 张图片给布布：自动后台跑图片魔法（压缩 + 去透明边）并把结果复制到剪贴板；
/// - 其他情况：收进随身中转兜并展开中转兜浮窗。
pub fn handle_dropped_paths(kind: BearKind, paths: &[PathBuf], cx: &mut App) {
    let valid: Vec<PathBuf> = paths.iter().filter(|p| p.exists()).cloned().collect();
    if valid.is_empty() {
        return;
    }

    if platform::is_shift_key_down() {
        shred_paths_to_recycle_bin(kind, &valid, cx);
        return;
    }

    let pack = cx.global::<AppState>().save.preferences.active_pack;
    let slot_name = pack.slot_name(kind);
    let all_images =
        valid.len() <= 4 && valid.iter().all(|p| !p.is_dir() && is_supported_image_path(p));
    if !pack.is_solo() && kind == BearKind::Bubu && all_images {
        state::show_bear_bubble(kind, format!("收到图片！{slot_name}正在施展压图魔法~"), 3.2, cx);
        cx.spawn(async move |cx| {
            let paths_bg = valid.clone();
            let results: Vec<(PathBuf, Result<OptimizedImageResult>)> = cx
                .background_executor()
                .spawn(async move {
                    paths_bg
                        .into_iter()
                        .map(|p| {
                            let res = optimize_image_file(&p, false);
                            (p, res)
                        })
                        .collect()
                })
                .await;
            cx.update(|cx| {
                let mut ok_paths = Vec::new();
                let mut first_badge = None;
                for (orig, res) in results {
                    match res {
                        Ok(info) => {
                            let badge = info.summary_badge();
                            if first_badge.is_none() {
                                first_badge = Some(badge.clone());
                            }
                            ok_paths.push(info.output_path.clone());
                            cx.global_mut::<AppState>().pocket.stash_paths(
                                &[info.output_path],
                                BearKind::Bubu,
                                Some(badge),
                            );
                        }
                        Err(err) => {
                            log::warn!("image magic failed for {}: {err:#}", orig.display());
                            cx.global_mut::<AppState>().pocket.stash_paths(
                                &[orig],
                                BearKind::Bubu,
                                None,
                            );
                        }
                    }
                }
                let copied = !ok_paths.is_empty()
                    && platform::copy_paths_to_clipboard(&ok_paths).is_ok();
                let bubble = match (first_badge, copied) {
                    (Some(badge), true) => format!("处理完成（{badge}），已复制到剪贴板！"),
                    (Some(badge), false) => format!("处理完成（{badge}），已收进随身兜~"),
                    (None, _) => "图片已收进随身兜啦~".to_string(),
                };
                state::show_bear_bubble(BearKind::Bubu, bubble, 4.0, cx);
                refresh_or_open_pocket(cx, true);
            });
        })
        .detach();
        return;
    }

    let added = cx
        .global_mut::<AppState>()
        .pocket
        .stash_paths(&valid, kind, None);
    let total = cx.global::<AppState>().pocket.len();
    let msg = match kind {
        BearKind::Yier => {
            if added > 0 {
                format!("{slot_name}帮你抱好 {total} 项啦！点小背包随时拖走~")
            } else {
                format!("已经在随身兜里啦（共 {total} 项）~")
            }
        }
        BearKind::Bubu => format!("{slot_name}已暂存 {total} 项，随时可以拖出或压缩~"),
    };
    state::show_bear_bubble(kind, msg, 3.6, cx);
    refresh_or_open_pocket(cx, true);
}

pub fn shred_paths_to_recycle_bin(kind: BearKind, paths: &[PathBuf], cx: &mut App) {
    match platform::send_paths_to_recycle_bin(paths) {
        Ok(count) if count > 0 => {
            {
                let pocket = &mut cx.global_mut::<AppState>().pocket;
                pocket.shred_anim = Some((kind, Instant::now()));
                pocket.items.retain(|item| !paths.contains(&item.path));
            }
            let msg = if count == 1 {
                "揉成纸团送进回收站啦~".to_string()
            } else {
                format!("揉了 {count} 个纸团送进回收站啦~")
            };
            state::show_bear_bubble(kind, msg, 3.2, cx);
            refresh_pocket_window(cx);
            state::refresh_companion_and_tray(cx);
        }
        Ok(_) => {
            state::show_bear_bubble(kind, "文件已经不在原位置啦~", 2.4, cx);
        }
        Err(err) => {
            log::warn!("recycle bin failed: {err:#}");
            state::show_bear_bubble(kind, "送进回收站失败了，可能被占用中~", 3.0, cx);
        }
    }
}

pub fn toggle_pocket_window(cx: &mut App) {
    if cx.global::<AppState>().pocket.window.is_some() {
        close_pocket_window(cx);
    } else {
        open_pocket_window(cx);
    }
}

pub fn close_pocket_window(cx: &mut App) {
    let handle = {
        let pocket = &mut cx.global_mut::<AppState>().pocket;
        pocket.window_seq = pocket.window_seq.wrapping_add(1);
        pocket.opening = false;
        pocket.window.take()
    };
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

pub fn refresh_pocket_window(cx: &mut App) {
    if let Some(handle) = cx.global::<AppState>().pocket.window {
        let alive = handle.update(cx, |_, _, cx| cx.notify()).is_ok();
        if !alive {
            cx.global_mut::<AppState>().pocket.window = None;
        }
    }
}

fn refresh_or_open_pocket(cx: &mut App, auto_open: bool) {
    if cx.global::<AppState>().pocket.window.is_some() {
        refresh_pocket_window(cx);
    } else if auto_open {
        open_pocket_window(cx);
    }
    state::refresh_companion_and_tray(cx);
}

pub fn open_pocket_window(cx: &mut App) {
    cx.global_mut::<AppState>().pocket.prune_missing();
    if let Some(existing) = cx.global::<AppState>().pocket.window {
        let ok = existing
            .update(cx, |_, window, cx| {
                platform::activate_control_window(window);
                cx.notify();
            })
            .is_ok();
        if ok {
            return;
        }
        cx.global_mut::<AppState>().pocket.window = None;
    }

    let seq = {
        let pocket = &mut cx.global_mut::<AppState>().pocket;
        if pocket.opening {
            return;
        }
        pocket.opening = true;
        pocket.window_seq = pocket.window_seq.wrapping_add(1);
        pocket.window_seq
    };

    let (work_area, dpi) = if let Some(pt) = platform::cursor_pos_physical() {
        platform::work_area_for_point_physical(pt)
    } else {
        platform::primary_work_area_logical()
    };
    let x = (work_area.right() - POCKET_W - 18.0).max(work_area.left + 8.0);
    let y = (work_area.bottom() - POCKET_H - 18.0).max(work_area.top + 8.0);
    let bounds = Bounds::new(point(px(x), px(y)), size(px(POCKET_W), px(POCKET_H)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let open_task = cx.open_window(options, move |window, cx| {
        if let Some(handle) = platform::extract_native_handle(window) {
            platform::configure_quick_menu_window(handle);
            platform::move_window_logical(handle, x, y, dpi.max(0.5), true);
        }
        platform::activate_control_window(window);
        cx.new(|cx| PocketView::new(window, cx))
    });

    cx.spawn(async move |cx| {
        let result = open_task.await;
        cx.update(|cx| {
            let pocket = &mut cx.global_mut::<AppState>().pocket;
            pocket.opening = false;
            match result {
                Ok(handle) if pocket.window_seq == seq => {
                    pocket.window = Some(handle);
                }
                Ok(handle) => {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
                Err(err) => {
                    log::error!("failed to open pocket shelf window: {err}");
                }
            }
        });
    })
    .detach();
}

pub struct PocketView {
    focus_handle: FocusHandle,
    status_hint: Option<String>,
}

impl PocketView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            focus_handle,
            status_hint: None,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.defer(close_pocket_window);
        }
    }

    fn set_hint(&mut self, msg: impl Into<String>, cx: &mut Context<Self>) {
        self.status_hint = Some(msg.into());
        cx.notify();
    }

    fn run_image_magic(&mut self, path: PathBuf, to_webp: bool, cx: &mut Context<Self>) {
        self.set_hint(
            if to_webp {
                "正在转无损 WebP…"
            } else {
                "正在无损压图并裁透明边…"
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { optimize_image_file(&path, to_webp) })
                .await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(info) => {
                    let badge = info.summary_badge();
                    let _ = platform::copy_paths_to_clipboard(std::slice::from_ref(&info.output_path));
                    cx.global_mut::<AppState>().pocket.stash_paths(
                        &[info.output_path],
                        BearKind::Bubu,
                        Some(badge.clone()),
                    );
                    view.set_hint(format!("完成（{badge}），已复制到剪贴板！"), cx);
                    state::show_bear_bubble(
                        BearKind::Bubu,
                        format!("图片魔法完成（{badge}），可直接 Ctrl+V~"),
                        3.6,
                        cx,
                    );
                }
                Err(err) => {
                    view.set_hint(format!("处理失败: {err}"), cx);
                }
            });
        })
        .detach();
    }
}

impl Render for PocketView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = cx.global::<AppState>();
        let items = app.pocket.items.clone();
        let yier_portrait = app.sprites.portrait(BearKind::Yier);
        let bubu_portrait = app.sprites.portrait(BearKind::Bubu);
        let all_paths: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
        let hint_text = self.status_hint.clone();

        div()
            .id("tietie-pocket-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_drop::<ExternalPaths>(cx.listener(|view, paths: &ExternalPaths, _, cx| {
                let dropped = paths.paths().to_vec();
                view.set_hint(format!("已收入 {} 项，可按住条目直接拖出~", dropped.len()), cx);
                cx.defer(move |cx| handle_dropped_paths(BearKind::Yier, &dropped, cx));
            }))
            .size_full()
            .p(px(8.0))
            .font_family("Microsoft YaHei UI")
            .text_color(rgb(INK_PRIMARY))
            .child(
                div()
                    .size_full()
                    .px(px(11.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .rounded(px(14.0))
                    .bg(rgb(BG_CARD))
                    .border_1()
                    .border_color(rgb(BORDER_CARD))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(3.0), rgba(0x3C292228).into())
                            .blur_radius(px(9.0)),
                    ])
                    // 顶栏
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        img(yier_portrait)
                                            .size(px(22.0))
                                            .object_fit(ObjectFit::Contain),
                                    )
                                    .child(
                                        img(bubu_portrait)
                                            .size(px(22.0))
                                            .object_fit(ObjectFit::Contain),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(format!("随身中转兜 · {}", items.len())),
                                    ),
                            )
                            .child(
                                div()
                                    .id("pocket-close-btn")
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(7.0))
                                    .cursor_pointer()
                                    .text_size(px(12.0))
                                    .text_color(rgb(INK_SECONDARY))
                                    .hover(|s| s.bg(rgb(BG_SOFT)).text_color(rgb(INK_PRIMARY)))
                                    .on_click(|_, _, cx| cx.defer(close_pocket_window))
                                    .child("收起"),
                            ),
                    )
                    .child(div().w_full().h(px(1.0)).bg(rgb(DIVIDER)))
                    // 文件列表区
                    .child(
                        div()
                            .id("pocket-items-scroll")
                            .flex_1()
                            .w_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .when(items.is_empty(), |box_el| {
                                box_el.justify_center().items_center().child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(18.0))
                                        .rounded(px(11.0))
                                        .bg(rgb(BG_SOFT))
                                        .border_1()
                                        .border_color(rgb(BORDER_CARD))
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(ACCENT))
                                                .child("把文件或图片拖到小熊身上"),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(rgb(INK_SECONDARY))
                                                .child("拖给一二暂存 · 拖图给布布自动压缩"),
                                        ),
                                )
                            })
                            .children(items.into_iter().map(|item| {
                                let item_id = item.id;
                                let drag_path = item.path.clone();
                                let copy_path = item.path.clone();
                                let reveal_path = item.path.clone();
                                let png_path = item.path.clone();
                                let webp_path = item.path.clone();
                                let shred_path = item.path.clone();
                                let shred_bear = item.stashed_by;
                                let (badge_label, badge_bg, badge_ink) = if item.is_image {
                                    ("IMG", BADGE_IMG_BG, BADGE_IMG_INK)
                                } else if item.is_dir {
                                    ("DIR", BADGE_DIR_BG, BADGE_DIR_INK)
                                } else {
                                    ("FILE", BADGE_FILE_BG, INK_SECONDARY)
                                };

                                div()
                                    .w_full()
                                    .p(px(7.0))
                                    .rounded(px(10.0))
                                    .bg(rgb(BG_SOFT))
                                    .border_1()
                                    .border_color(rgb(BORDER_CARD))
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.0))
                                    // 上半：可按住直接向外部软件拖出
                                    .child(
                                        div()
                                            .id(("pocket-drag", item_id))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .cursor_grab()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                                                    let p = drag_path.clone();
                                                    match platform::start_outbound_file_drag(&[p]) {
                                                        Ok(true) => view.set_hint("已拖出到目标窗口~", cx),
                                                        Ok(false) => {}
                                                        Err(err) => {
                                                            log::warn!("outbound drag failed: {err:#}");
                                                        }
                                                    }
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.0))
                                                    .child(
                                                        div()
                                                            .px(px(4.5))
                                                            .py(px(1.0))
                                                            .rounded(px(4.5))
                                                            .bg(rgb(badge_bg))
                                                            .text_size(px(9.5))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(badge_ink))
                                                            .child(badge_label),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_size(px(11.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .child(item.name),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(px(10.0))
                                                    .text_color(rgb(INK_SECONDARY))
                                                    .child(item.note.unwrap_or_else(|| {
                                                        if item.is_dir {
                                                            "文件夹".to_string()
                                                        } else {
                                                            format_bytes(item.size_bytes)
                                                        }
                                                    })),
                                            ),
                                    )
                                    // 下半：快捷动作按钮
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .child(mini_action_chip(
                                                ("pocket-copy", item_id),
                                                "复制",
                                                BG_CARD,
                                                INK_PRIMARY,
                                                cx.listener(move |view, _, _, cx| {
                                                    if platform::copy_paths_to_clipboard(
                                                        std::slice::from_ref(&copy_path),
                                                    )
                                                    .is_ok()
                                                    {
                                                        view.set_hint(
                                                            "已复制文件，可直接 Ctrl+V 粘贴~",
                                                            cx,
                                                        );
                                                    }
                                                }),
                                            ))
                                            .when(item.is_image, |row| {
                                                row.child(mini_action_chip(
                                                    ("pocket-png", item_id),
                                                    "压图",
                                                    BG_SELECTED,
                                                    ACCENT,
                                                    cx.listener(move |view, _, _, cx| {
                                                        view.run_image_magic(
                                                            png_path.clone(),
                                                            false,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                                .child(mini_action_chip(
                                                    ("pocket-webp", item_id),
                                                    "WebP",
                                                    BG_SELECTED,
                                                    ACCENT,
                                                    cx.listener(move |view, _, _, cx| {
                                                        view.run_image_magic(
                                                            webp_path.clone(),
                                                            true,
                                                            cx,
                                                        );
                                                    }),
                                                ))
                                            })
                                            .child(mini_action_chip(
                                                ("pocket-open", item_id),
                                                "定位",
                                                BG_CARD,
                                                INK_SECONDARY,
                                                cx.listener(move |_, _, _, _| {
                                                    platform::reveal_in_explorer(&reveal_path);
                                                }),
                                            ))
                                            .child(mini_action_chip(
                                                ("pocket-shred", item_id),
                                                "揉掉",
                                                DANGER_BG,
                                                DANGER_INK,
                                                cx.listener(move |view, _, _, cx| {
                                                    let target = shred_path.clone();
                                                    view.set_hint("已揉成纸团送进回收站~", cx);
                                                    cx.defer(move |cx| {
                                                        shred_paths_to_recycle_bin(
                                                            shred_bear,
                                                            &[target],
                                                            cx,
                                                        );
                                                    });
                                                }),
                                            ))
                                            .child(mini_action_chip(
                                                ("pocket-rm", item_id),
                                                "×",
                                                BG_CARD,
                                                INK_SECONDARY,
                                                cx.listener(move |_, _, _, cx| {
                                                    cx.global_mut::<AppState>()
                                                        .pocket
                                                        .items
                                                        .retain(|i| i.id != item_id);
                                                    cx.notify();
                                                    cx.defer(state::refresh_companion_and_tray);
                                                }),
                                            )),
                                    )
                            })),
                    )
                    // 状态反馈 / 提示条
                    .when_some(hint_text, |card, text| {
                        card.child(
                            div()
                                .w_full()
                                .px(px(8.0))
                                .py(px(4.0))
                                .rounded(px(7.0))
                                .bg(rgb(BG_SELECTED))
                                .text_size(px(10.5))
                                .text_color(rgb(ACCENT))
                                .child(text),
                        )
                    })
                    .child(div().w_full().h(px(1.0)).bg(rgb(DIVIDER)))
                    // 底部操作栏
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(5.0))
                            .child({
                                let drag_all = all_paths.clone();
                                div()
                                    .id("pocket-drag-all")
                                    .flex_1()
                                    .h(px(26.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(if drag_all.is_empty() {
                                        BG_SOFT
                                    } else {
                                        BG_SELECTED
                                    }))
                                    .border_1()
                                    .border_color(rgb(if drag_all.is_empty() {
                                        BORDER_CARD
                                    } else {
                                        BORDER_SELECTED
                                    }))
                                    .cursor_grab()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if drag_all.is_empty() {
                                        INK_SECONDARY
                                    } else {
                                        ACCENT
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                                            if !drag_all.is_empty()
                                                && let Ok(true) =
                                                    platform::start_outbound_file_drag(&drag_all)
                                            {
                                                view.set_hint("全部文件已拖出~", cx);
                                            }
                                        }),
                                    )
                                    .child("按住拖出全部")
                            })
                            .child({
                                let copy_all = all_paths.clone();
                                div()
                                    .id("pocket-copy-all")
                                    .px(px(9.0))
                                    .h(px(26.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(BG_SOFT))
                                    .border_1()
                                    .border_color(rgb(BORDER_CARD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(rgb(INK_PRIMARY))
                                    .hover(|s| s.bg(rgb(BG_SELECTED)))
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        if !copy_all.is_empty()
                                            && platform::copy_paths_to_clipboard(&copy_all).is_ok()
                                        {
                                            view.set_hint("已复制全部文件到剪贴板~", cx);
                                        }
                                    }))
                                    .child("复制")
                            })
                            .child(
                                div()
                                    .id("pocket-clear-all")
                                    .px(px(9.0))
                                    .h(px(26.0))
                                    .rounded(px(8.0))
                                    .bg(rgb(BG_SOFT))
                                    .border_1()
                                    .border_color(rgb(BORDER_CARD))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(11.0))
                                    .text_color(rgb(INK_SECONDARY))
                                    .hover(|s| s.bg(rgb(DANGER_BG)).text_color(rgb(DANGER_INK)))
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        cx.global_mut::<AppState>().pocket.items.clear();
                                        view.set_hint("随身兜已清空（原文件不受影响）", cx);
                                        cx.defer(state::refresh_companion_and_tray);
                                    }))
                                    .child("清空"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(10.0))
                            .text_color(rgb(INK_SECONDARY))
                            .child("提示：按住条目拖到微信/桌面；Shift+拖给小熊直接进回收站"),
                    ),
            )
    }
}

fn mini_action_chip(
    id: (&'static str, u64),
    label: &'static str,
    bg: u32,
    ink: u32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(6.5))
        .py(px(2.0))
        .rounded(px(6.0))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(BORDER_CARD))
        .cursor_pointer()
        .text_size(px(10.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(ink))
        .hover(|s| s.border_color(rgb(BORDER_SELECTED)))
        .on_click(on_click)
        .child(label)
}

fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn clean_and_trim_removes_transparent_margin_and_zeroes_dirty_rgb() {
        let mut img = RgbaImage::from_pixel(64, 64, Rgba([255, 120, 80, 0]));
        for y in 20..36 {
            for x in 20..36 {
                img.put_pixel(x, y, Rgba([100, 180, 220, 255]));
            }
        }
        let (out, trimmed) = clean_and_trim_rgba(img);
        assert!(trimmed);
        assert!(out.width() < 30 && out.height() < 30);
        // 保留的 2px 透明边距 RGB 已全部归零
        let corner = out.get_pixel(0, 0);
        assert_eq!(corner.0, [0, 0, 0, 0]);
    }
}
