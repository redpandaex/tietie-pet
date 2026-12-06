//! GPUI 60% 实体机械键盘渲染组件（与真实物理按键 1:1 实时同步亮灯与下沉）。
//!
//! - 严格采用 15.0u 标准 60% ANSI 键帽比例，适配单熊迷你版（~172px）与双熊宽版（~288px）；
//! - 暖奶油焦糖机身与伴生面板视觉完全统一，按下的真实键帽即时陶土红高亮并下压；
//! - 底部集成手速状态胶囊（待命 / 打字中 / 专注输出 / 狂飙爆汗 / 呼~缓口气）与实时 KPS。

use gpui::{FontWeight, IntoElement, div, prelude::*, px, rgb};
use tietie_core::{KEYBOARD_ROWS, KeySpec, TypingSnapshot, TypingTier};

const CASE_BG: u32 = 0xEAD7C5;
const CASE_BORDER: u32 = 0xCBB09A;
const PLATE_BG: u32 = 0xD8C1AD;
const KEY_ALPHA_BG: u32 = 0xFFFDF9;
const KEY_MOD_BG: u32 = 0xF3E6D8;
const KEY_BORDER: u32 = 0xCCB29C;
const KEY_TEXT: u32 = 0x5A4237;
const KEY_ACTIVE_BG: u32 = 0x9B4937;
const KEY_ACTIVE_BORDER: u32 = 0x7A3425;
const KEY_ACTIVE_TEXT: u32 = 0xFFFAF3;
const KEY_SWEAT_ACTIVE_BG: u32 = 0xC64536;
const KEY_SWEAT_ACTIVE_BORDER: u32 = 0x942D21;

/// 渲染实时响应真实按键的 60% 机械键盘。
///
/// - `width_px`：键盘总宽（例如单熊 `172.0 * scale`，双熊 `288.0 * scale`）；
/// - `show_legends`：宽版显示完整键帽字符，极小缩放时自动精简保持清晰。
pub fn render_mini_keyboard(
    snapshot: &TypingSnapshot,
    width_px: f32,
    show_legends: bool,
) -> impl IntoElement {
    let pad = (width_px * 0.024).clamp(3.0, 7.0);
    let inner_w = (width_px - pad * 2.0 - 2.0).max(100.0);
    let gap = if width_px >= 230.0 { 2.0 } else { 1.5 };
    let key_h = if width_px >= 230.0 {
        (width_px * 0.056).clamp(13.0, 21.0)
    } else {
        (width_px * 0.054).clamp(8.5, 14.0)
    };
    let legend_px = if width_px >= 250.0 {
        (key_h * 0.46).clamp(7.0, 9.5)
    } else {
        (key_h * 0.48).clamp(5.5, 7.5)
    };
    let is_sweat = snapshot.tier == TypingTier::Sweat;

    let (badge_bg, badge_ink) = match snapshot.tier {
        TypingTier::Idle => (0xF5EBDF, 0x70564A),
        TypingTier::Normal => (0xF6DDD0, 0x9B4937),
        TypingTier::Fast => (0xF5D2BF, 0x8D3A28),
        TypingTier::Sweat => (0xC64536, 0xFFFAF3),
        TypingTier::Cooldown => (0xE5EFF6, 0x3A6888),
    };

    let kps_text = if snapshot.kps >= 0.3 {
        format!("{:.1} 键/秒", snapshot.kps)
    } else {
        "同步就绪".to_string()
    };

    div()
        .w(px(width_px))
        .p(px(pad))
        .rounded(px(if width_px >= 230.0 { 11.0 } else { 9.0 }))
        .bg(rgb(CASE_BG))
        .border_1()
        .border_color(rgb(CASE_BORDER))
        .shadow_sm()
        .flex()
        .flex_col()
        .gap(px(if width_px >= 230.0 { 3.5 } else { 2.5 }))
        // 5 行标准 60% 键帽区
        .child(
            div()
                .w_full()
                .p(px(2.0))
                .rounded(px(6.0))
                .bg(rgb(PLATE_BG))
                .flex()
                .flex_col()
                .gap(px(gap))
                .children(KEYBOARD_ROWS.into_iter().map(|row| {
                    let key_count = row.len();
                    let usable_w = (inner_w - 4.0 - gap * (key_count.saturating_sub(1) as f32))
                        .max(80.0);
                    let unit_px = usable_w / 15.0;

                    div()
                        .w_full()
                        .h(px(key_h))
                        .flex()
                        .items_center()
                        .gap(px(gap))
                        .children(row.iter().map(|spec| {
                            render_keycap(
                                spec,
                                unit_px,
                                key_h,
                                legend_px,
                                show_legends,
                                snapshot.active_keys.contains(&spec.id),
                                snapshot.held_keys.contains(&spec.id),
                                is_sweat,
                            )
                        }))
                })),
        )
        // 底部边框极简状态条（当前手速等级 + 实时 KPS）
        .child(
            div()
                .w_full()
                .px(px(3.0))
                .flex()
                .items_center()
                .justify_between()
                .font_family("Microsoft YaHei UI")
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded_full()
                        .bg(rgb(badge_bg))
                        .text_size(px(if width_px >= 230.0 { 10.0 } else { 9.0 }))
                        .line_height(px(if width_px >= 230.0 { 13.0 } else { 11.5 }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(badge_ink))
                        .child(snapshot.tier.badge_label()),
                )
                .child(
                    div()
                        .font_family("Consolas")
                        .text_size(px(if width_px >= 230.0 { 10.0 } else { 9.0 }))
                        .line_height(px(if width_px >= 230.0 { 13.0 } else { 11.5 }))
                        .text_color(rgb(if is_sweat { 0xB03729 } else { 0x6D5246 }))
                        .child(kps_text),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_keycap(
    spec: &KeySpec,
    unit_px: f32,
    key_h: f32,
    legend_px: f32,
    show_legends: bool,
    lit: bool,
    held: bool,
    is_sweat: bool,
) -> impl IntoElement {
    let w = (spec.width_units * unit_px).max(4.0);
    let (bg, border, text_color) = if lit {
        if is_sweat {
            (KEY_SWEAT_ACTIVE_BG, KEY_SWEAT_ACTIVE_BORDER, KEY_ACTIVE_TEXT)
        } else {
            (KEY_ACTIVE_BG, KEY_ACTIVE_BORDER, KEY_ACTIVE_TEXT)
        }
    } else if spec.is_modifier {
        (KEY_MOD_BG, KEY_BORDER, KEY_TEXT)
    } else {
        (KEY_ALPHA_BG, KEY_BORDER, KEY_TEXT)
    };

    let press_shift = if held {
        1.4
    } else if lit {
        0.9
    } else {
        0.0
    };

    // 迷你单熊键盘仅在键帽足够宽时显示单字符，避免 10px 键帽挤出乱码
    let label_opt = if show_legends {
        if spec.label.len() <= 2 || w >= 20.0 {
            Some(spec.label)
        } else {
            None
        }
    } else if !spec.is_modifier && spec.label.len() == 1 && w >= 9.0 {
        Some(spec.label)
    } else {
        None
    };

    div()
        .w(px(w))
        .h(px((key_h - press_shift).max(4.0)))
        .mt(px(press_shift))
        .rounded(px(if key_h >= 13.0 { 3.5 } else { 2.5 }))
        .bg(rgb(bg))
        .border_1()
        .border_color(rgb(border))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when_some(label_opt, |cap, label| {
            cap.font_family("Consolas")
                .text_size(px(legend_px))
                .line_height(px(legend_px + 1.0))
                .font_weight(if lit {
                    FontWeight::BOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(rgb(text_color))
                .child(label)
        })
}
