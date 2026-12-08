//! 现代可爱 3D 奶白客制化 60% 实体机械键盘组件（纯视觉零冗余文字）。
//!
//! 视觉与交互设计：
//! - 奶油云朵白 + 暖燕麦立体机身（圆润 Squircle 圆角、底部 3D 厚度托盘、柔和悬浮投影、微凹定位板）；
//! - 双层 3D 键帽（侧裙底座 + 亮面顶盖），草莓粉 `Esc` 与蜜桃粉 `Enter` 马卡龙点缀；
//! - 顶部极简 2.5px 柔光状态呼吸灯丝（无任何说明文字，35s+ 专注亮暖光、60s+ 微汗泛淡蓝清透微光）；
//! - 60 FPS 真实键帽下沉行程 + 320ms 平滑渐隐背光余晖 + 精确键心柔光涟漪环与漂浮星尘光点；
//! - 特殊功能键全部采用纯几何极简符号，彻底杜绝 Windows 缺字方块 `▯` 与极小字体裁切。

use gpui::{
    BoxShadow, FontWeight, IntoElement, Rgba, div, linear_color_stop, linear_gradient, prelude::*,
    px, rgb, rgba,
};
use tietie_core::{
    KEYBOARD_ROWS, KeyId, KeySpec, TypingSnapshot, TypingTier, key_layout_pos,
};

/// 键盘柔和背光主题（按角色区分暖粉 / 暖杏，双熊共用分区亮灯）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardTheme {
    /// 一二：草莓蜜桃暖粉光
    Yier,
    /// 布布：焦糖蜂蜜暖杏光
    Bubu,
    /// 双熊共用：左半区草莓粉光 + 右半区蜂蜜杏光 + 空格粉杏柔光
    DuoShared,
}

/// 键盘精确像素几何度量，供浮窗将小熊平直胸口底边严丝合缝对齐到键盘上沿。
#[derive(Debug, Clone, Copy)]
pub struct KeyboardMetrics {
    pub width: f32,
    pub total_height: f32,
    pub outer_pad_x: f32,
    pub outer_pad_top: f32,
    pub outer_pad_bottom: f32,
    pub plate_pad: f32,
    pub gap: f32,
    pub key_h: f32,
    pub lip_h: f32,
    pub status_bar_h: f32,
    pub status_gap: f32,
}

pub fn keyboard_metrics(width_px: f32) -> KeyboardMetrics {
    let wide = width_px >= 235.0;
    let outer_pad_x = if wide {
        (width_px * 0.028).clamp(7.0, 10.0)
    } else {
        (width_px * 0.025).clamp(3.8, 6.0)
    };
    let outer_pad_top = if wide { 6.5 } else { 4.5 };
    let outer_pad_bottom = if wide { 7.5 } else { 5.5 };
    let plate_pad = if wide {
        3.0
    } else {
        (width_px * 0.0095).clamp(1.5, 2.2)
    };
    let gap = if wide {
        2.4
    } else {
        (width_px * 0.0075).clamp(1.1, 1.8)
    };
    let key_h = if wide {
        (width_px * 0.058).clamp(14.5, 21.0)
    } else {
        (width_px * 0.062).clamp(10.0, 14.5)
    };
    let lip_h = if wide { 3.5 } else { 2.5 };
    let status_bar_h = if wide { 2.5 } else { 2.0 };
    let status_gap = if wide { 4.5 } else { 3.0 };

    let plate_h = plate_pad * 2.0 + key_h * 5.0 + gap * 4.0;
    let deck_h = outer_pad_top + status_bar_h + status_gap + plate_h + outer_pad_bottom + 2.0;
    let total_height = deck_h + lip_h;

    KeyboardMetrics {
        width: width_px,
        total_height,
        outer_pad_x,
        outer_pad_top,
        outer_pad_bottom,
        plate_pad,
        gap,
        key_h,
        lip_h,
        status_bar_h,
        status_gap,
    }
}

// 现代奶油甜品客制化键盘基础色板
const CHASSIS_TOP: u32 = 0xFFFEFC;
const CHASSIS_BOTTOM: u32 = 0xF6EDE4;
const CHASSIS_BORDER: u32 = 0xECDFD3;
const CHASSIS_LIP_BG: u32 = 0xDDD0C3;
const CHASSIS_LIP_BORDER: u32 = 0xCEBFB0;

const PLATE_BG: u32 = 0xEAE0D6;
const PLATE_BORDER: u32 = 0xDFD2C5;

const ALPHA_FACE: u32 = 0xFFFFFF;
const ALPHA_SKIRT: u32 = 0xE2D5C8;
const ALPHA_INK: u32 = 0x7A6459;

const MOD_FACE: u32 = 0xF5ECE3;
const MOD_SKIRT: u32 = 0xD8C7B8;
const MOD_GLYPH: u32 = 0xA89284;

const ESC_FACE: u32 = 0xFFE3E8;
const ESC_SKIRT: u32 = 0xE8B7C0;
const ESC_GLYPH: u32 = 0xC96779;

const ENTER_FACE: u32 = 0xFFE6D9;
const ENTER_SKIRT: u32 = 0xE6B8A3;
const ENTER_GLYPH: u32 = 0xBF6E52;

const SPACE_FACE: u32 = 0xFFFDF9;
const SPACE_SKIRT: u32 = 0xE1D3C6;
const SPACE_BAR_MARK: u32 = 0xD7C3B2;

// 主题柔光高亮色（按压 100% 时的顶盖 / 侧裙 / 光晕）
const YIER_GLOW_FACE: u32 = 0xFF8FA6;
const YIER_GLOW_SKIRT: u32 = 0xDF6580;
const YIER_GLOW_HALO: u32 = 0xFF8FA6;

const BUBU_GLOW_FACE: u32 = 0xF5A462;
const BUBU_GLOW_SKIRT: u32 = 0xD67F3C;
const BUBU_GLOW_HALO: u32 = 0xF5A462;

const SPACE_GLOW_FACE: u32 = 0xFFA68A;
const SPACE_GLOW_SKIRT: u32 = 0xDE7D60;
const SPACE_GLOW_HALO: u32 = 0xFFA68A;

const SWEAT_COOL_TINT: u32 = 0x8ACDF7;

/// 渲染现代可爱 3D 奶白 60% 机械键盘（含背光余晖与点击涟漪/星点特效，无任何文字条）。
pub fn render_mini_keyboard(
    snapshot: &TypingSnapshot,
    width_px: f32,
    show_legends: bool,
    theme: KeyboardTheme,
) -> impl IntoElement {
    let m = keyboard_metrics(width_px);
    let wide = width_px >= 235.0;
    let outer_radius = if wide { 14.0 } else { 10.5 };
    let plate_radius = if wide { 8.5 } else { 6.5 };
    let plate_inner_w = (m.width - m.outer_pad_x * 2.0 - 2.0 - m.plate_pad * 2.0).max(80.0);
    let legend_px = if wide {
        (m.key_h * 0.44).clamp(7.0, 9.0)
    } else {
        (m.key_h * 0.50).clamp(5.6, 7.6)
    };

    // 顶部极简 2.5px 柔光状态灯丝（随连续打字预热进度平滑伸长并渐变为清透微汗淡蓝，零文字）
    let base_warm_led = match theme {
        KeyboardTheme::Yier => 0xFF8AA2,
        KeyboardTheme::Bubu => 0xF59F58,
        KeyboardTheme::DuoShared => 0xFB987C,
    };
    let progress = snapshot.sweat_progress.clamp(0.0, 1.0);
    let (led_color, led_glow_alpha, led_w_ratio) = match snapshot.tier {
        TypingTier::Idle => (
            lerp_rgb(0xE5D7CA, base_warm_led, progress * 0.45),
            progress * 0.16,
            0.16 + progress * 0.12,
        ),
        TypingTier::Normal | TypingTier::Fast => {
            let cool_mix = ((progress - 0.55) / 0.45).clamp(0.0, 1.0) * 0.55;
            let color = lerp_rgb(base_warm_led, SWEAT_COOL_TINT, cool_mix);
            (color, 0.28 + progress * 0.30, 0.22 + progress * 0.24)
        }
        TypingTier::Sweat => (SWEAT_COOL_TINT, 0.68, 0.48),
        TypingTier::Cooldown => (0xA9DBFA, 0.36, 0.30),
    };

    // 构建按键点击柔光涟漪 & 漂浮星尘覆盖层（空格/回车增强清脆闪耀感）
    let mut fx_elements = Vec::new();
    for ripple in &snapshot.ripples {
        if let Some((row_idx, col_idx, start_u, width_u)) = key_layout_pos(ripple.key) {
            let row_len = KEYBOARD_ROWS[row_idx].len();
            let row_usable_w =
                (plate_inner_w - m.gap * (row_len.saturating_sub(1) as f32)).max(60.0);
            let unit_px = row_usable_w / 15.0;

            let cx = m.plate_pad + col_idx as f32 * m.gap + (start_u + width_u * 0.5) * unit_px;
            let cy = m.plate_pad + row_idx as f32 * (m.key_h + m.gap) + m.key_h * 0.5;

            let p = ripple.progress.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - p).powi(3);
            let fade = (1.0 - p).powi(2);

            let (_, _, base_halo) = key_glow_palette(ripple.key, theme, snapshot.tier);
            let accent_boost = if matches!(ripple.key, KeyId::Space | KeyId::Enter) {
                1.24
            } else {
                1.0
            };
            let ring_d = m.key_h * (0.72 + 1.45 * ease) * accent_boost;
            let ring_alpha = (fade * 0.72 * accent_boost).clamp(0.0, 1.0);

            // 1. 柔和扩散微光环
            fx_elements.push(
                div()
                    .absolute()
                    .left(px(cx - ring_d * 0.5))
                    .top(px(cy - ring_d * 0.5))
                    .size(px(ring_d))
                    .rounded_full()
                    .bg(rgb_with_alpha(base_halo, fade * 0.14))
                    .border_1()
                    .border_color(rgb_with_alpha(base_halo, ring_alpha))
                    .into_any_element(),
            );

            // 2. 两颗轻盈上浮微光星尘小珠
            let seed = ripple.seq;
            let dir_a = if seed.is_multiple_of(2) { -1.0 } else { 1.0 };
            let spread_a = ((seed % 5) as f32 * 0.18 + 0.35) * dir_a;
            let lift_scale = if wide { 1.0 } else { 0.78 };

            let p1_x = cx + spread_a * 11.0 * ease * lift_scale;
            let p1_y = cy - (4.0 + 15.0 * ease) * lift_scale;
            let p1_size = (if wide { 3.4 } else { 2.6 }) * (1.0 - 0.35 * p);
            fx_elements.push(
                div()
                    .absolute()
                    .left(px(p1_x - p1_size * 0.5))
                    .top(px(p1_y - p1_size * 0.5))
                    .size(px(p1_size))
                    .rounded_full()
                    .bg(rgb_with_alpha(base_halo, (fade * 0.92).clamp(0.0, 1.0)))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(0.0), rgb_with_alpha(base_halo, fade * 0.65))
                            .blur_radius(px(4.0)),
                    ])
                    .into_any_element(),
            );

            let p2_x = cx - spread_a * 8.5 * ease * lift_scale;
            let p2_y = cy - (2.0 + 10.5 * ease) * lift_scale;
            let p2_size = (if wide { 2.4 } else { 1.9 }) * (1.0 - 0.3 * p);
            fx_elements.push(
                div()
                    .absolute()
                    .left(px(p2_x - p2_size * 0.5))
                    .top(px(p2_y - p2_size * 0.5))
                    .size(px(p2_size))
                    .rounded_full()
                    .bg(rgb_with_alpha(0xFFFFFF, (fade * 0.95).clamp(0.0, 1.0)))
                    .shadow(vec![
                        BoxShadow::new(px(0.0), px(0.0), rgb_with_alpha(base_halo, fade * 0.7))
                            .blur_radius(px(3.5)),
                    ])
                    .into_any_element(),
            );
        }
    }

    // 底层 3D 机身厚托盘 + 柔美双层悬空阴影
    div()
        .w(px(m.width))
        .pb(px(m.lip_h))
        .rounded(px(outer_radius))
        .rounded_smoothing(0.6)
        .bg(rgb(CHASSIS_LIP_BG))
        .border_1()
        .border_color(rgb(CHASSIS_LIP_BORDER))
        .shadow(vec![
            BoxShadow::new(px(0.0), px(5.0), rgba(0x52372824))
                .blur_radius(px(11.0))
                .spread_radius(px(0.0)),
            BoxShadow::new(px(0.0), px(1.5), rgba(0x52372816))
                .blur_radius(px(3.0))
                .spread_radius(px(0.0)),
        ])
        // 上层奶油白亮面机身面板
        .child(
            div()
                .w_full()
                .px(px(m.outer_pad_x))
                .pt(px(m.outer_pad_top))
                .pb(px(m.outer_pad_bottom))
                .rounded(px(outer_radius - 1.0))
                .rounded_smoothing(0.6)
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(rgb(CHASSIS_TOP), 0.0),
                    linear_color_stop(rgb(CHASSIS_BOTTOM), 1.0),
                ))
                .border_1()
                .border_color(rgb(CHASSIS_BORDER))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(m.status_gap))
                // 顶部极简 2.5px 状态呼吸光丝（无任何文字）
                .child(
                    div()
                        .w(px((m.width * led_w_ratio).round()))
                        .h(px(m.status_bar_h))
                        .rounded_full()
                        .bg(rgb(led_color))
                        .when(led_glow_alpha > 0.01, |bar| {
                            bar.shadow(vec![
                                BoxShadow::new(
                                    px(0.0),
                                    px(0.0),
                                    rgb_with_alpha(led_color, led_glow_alpha),
                                )
                                .blur_radius(px(6.0))
                                .spread_radius(px(0.5)),
                            ])
                        }),
                )
                // 内凹定位板 + 5 行 60% 3D 键帽 + 点击微光波纹覆盖层
                .child(
                    div()
                        .w_full()
                        .relative()
                        .p(px(m.plate_pad))
                        .rounded(px(plate_radius))
                        .rounded_smoothing(0.5)
                        .bg(rgb(PLATE_BG))
                        .border_1()
                        .border_color(rgb(PLATE_BORDER))
                        .shadow(vec![
                            BoxShadow::new(px(0.0), px(1.5), rgba(0x5B3F2E1A))
                                .blur_radius(px(2.5))
                                .inset(),
                        ])
                        .flex()
                        .flex_col()
                        .gap(px(m.gap))
                        .children(KEYBOARD_ROWS.into_iter().map(|row| {
                            let key_count = row.len();
                            let usable_w = (plate_inner_w
                                - m.gap * (key_count.saturating_sub(1) as f32))
                                .max(60.0);
                            let unit_px = usable_w / 15.0;

                            div()
                                .w_full()
                                .h(px(m.key_h))
                                .flex()
                                .items_center()
                                .gap(px(m.gap))
                                .children(row.iter().enumerate().map(|(col_idx, spec)| {
                                    let held = snapshot.held_keys.contains(&spec.id);
                                    let glow = snapshot
                                        .key_glow
                                        .get(&spec.id)
                                        .copied()
                                        .unwrap_or(0.0);
                                    // 左右紧邻键帽产生 18% 柔和背光漫反射，还原透光奶白客制化轴体质感
                                    let left_neighbor = col_idx
                                        .checked_sub(1)
                                        .and_then(|i| snapshot.key_glow.get(&row[i].id).copied())
                                        .unwrap_or(0.0);
                                    let right_neighbor = row
                                        .get(col_idx + 1)
                                        .and_then(|s| snapshot.key_glow.get(&s.id).copied())
                                        .unwrap_or(0.0);
                                    let ambient_bleed = left_neighbor.max(right_neighbor) * 0.18;
                                    render_keycap(
                                        spec,
                                        unit_px,
                                        m.key_h,
                                        legend_px,
                                        show_legends,
                                        held,
                                        glow,
                                        ambient_bleed,
                                        snapshot.caps_lock_on,
                                        theme,
                                        snapshot.tier,
                                    )
                                }))
                        }))
                        .children(fx_elements),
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
    held: bool,
    glow: f32,
    ambient_bleed: f32,
    caps_lock_on: bool,
    theme: KeyboardTheme,
    tier: TypingTier,
) -> impl IntoElement {
    let w = (spec.width_units * unit_px).max(4.5);
    let glow_clamped = glow.clamp(0.0, 1.0);
    let surface_tint = glow_clamped.max(ambient_bleed.clamp(0.0, 0.25));
    let press_depth = if held {
        1.0
    } else {
        (glow_clamped * 1.15).clamp(0.0, 1.0) * 0.72
    };

    // 静息马卡龙色板（草莓 Esc + 蜜桃 Enter + 燕麦修饰键 + 奶白主键）
    let (rest_face, rest_skirt, rest_ink) = match spec.id {
        KeyId::Esc => (ESC_FACE, ESC_SKIRT, ESC_GLYPH),
        KeyId::Enter => (ENTER_FACE, ENTER_SKIRT, ENTER_GLYPH),
        KeyId::Space => (SPACE_FACE, SPACE_SKIRT, SPACE_BAR_MARK),
        _ if spec.is_modifier => (MOD_FACE, MOD_SKIRT, MOD_GLYPH),
        _ => (ALPHA_FACE, ALPHA_SKIRT, ALPHA_INK),
    };

    let (glow_face, glow_skirt, glow_halo) = key_glow_palette(spec.id, theme, tier);

    // 随余晖与邻键漫反射平滑插值键帽顶盖与侧裙色，松手柔和渐隐无生硬跳闪
    let face_hex = lerp_rgb(rest_face, glow_face, surface_tint);
    let skirt_hex = lerp_rgb(rest_skirt, glow_skirt, surface_tint);
    let ink_hex = lerp_rgb(rest_ink, 0xFFFFFF, (glow_clamped * 1.35).clamp(0.0, 1.0));

    let radius = if key_h >= 14.0 { 4.2 } else { 3.0 };
    let max_skirt = if key_h >= 14.0 {
        2.4
    } else if key_h >= 12.0 {
        1.8
    } else {
        1.5
    };
    let travel = max_skirt * 0.78 * press_depth;
    let face_h = (key_h - max_skirt).max(4.0);

    // 构造键帽表面标识（零乱码：主键显示清晰单字符，功能键用精致纯几何微标，CapsLock 带真实指示灯）
    let cap_mark = build_keycap_mark(
        spec,
        w,
        key_h,
        legend_px,
        show_legends,
        ink_hex,
        glow_clamped,
        caps_lock_on,
    );

    // 固定高度键位槽：底层露出圆润 3D 键帽侧裙，上层亮面顶盖随按键真实下压
    div()
        .w(px(w))
        .h(px(key_h))
        .relative()
        .rounded(px(radius))
        .rounded_smoothing(0.5)
        .bg(rgb(skirt_hex))
        .when(glow_clamped > 0.06, |slot| {
            slot.shadow(vec![
                BoxShadow::new(
                    px(0.0),
                    px(0.0),
                    rgb_with_alpha(glow_halo, glow_clamped * 0.58),
                )
                .blur_radius(px(if key_h >= 14.0 { 7.5 } else { 5.5 } * glow_clamped))
                .spread_radius(px(0.8 * glow_clamped)),
            ])
        })
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(travel))
                .h(px(face_h))
                .rounded(px(radius))
                .rounded_smoothing(0.5)
                .bg(rgb(face_hex))
                .border_t_1()
                .border_color(rgb_with_alpha(
                    0xFFFFFF,
                    if glow_clamped > 0.2 { 0.42 } else { 0.85 },
                ))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .when_some(cap_mark, |face, mark| face.child(mark)),
        )
}

#[allow(clippy::too_many_arguments)]
fn build_keycap_mark(
    spec: &KeySpec,
    w: f32,
    key_h: f32,
    legend_px: f32,
    show_legends: bool,
    ink_hex: u32,
    glow: f32,
    caps_lock_on: bool,
) -> Option<gpui::AnyElement> {
    match spec.id {
        // 空格键：居中一颗圆润客制化极简小横杠（不写笨重的 Space 字样）
        KeyId::Space => {
            let bar_w = (w * 0.24).clamp(10.0, 26.0);
            let bar_h = if key_h >= 14.0 { 2.0 } else { 1.6 };
            Some(
                div()
                    .w(px(bar_w))
                    .h(px(bar_h))
                    .rounded_full()
                    .bg(rgb(ink_hex))
                    .into_any_element(),
            )
        }
        // Esc：草莓粉键帽中央一颗精致小圆点
        KeyId::Esc => {
            let dot = if key_h >= 14.0 { 3.6 } else { 2.6 };
            Some(
                div()
                    .size(px(dot))
                    .rounded_full()
                    .bg(rgb(ink_hex))
                    .into_any_element(),
            )
        }
        // Enter：纯几何圆润 L 型回车折角符号（零缺字风险）
        KeyId::Enter => {
            let total_w = (w * 0.30).clamp(6.5, 11.0);
            let stem_h = if key_h >= 14.0 { 4.8 } else { 3.6 };
            let stroke = if key_h >= 14.0 { 1.8 } else { 1.4 };
            Some(
                div()
                    .w(px(total_w))
                    .h(px(stem_h))
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .top_0()
                            .w(px(stroke))
                            .h(px(stem_h))
                            .rounded_full()
                            .bg(rgb(ink_hex)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .bottom_0()
                            .w(px(total_w))
                            .h(px(stroke))
                            .rounded_full()
                            .bg(rgb(ink_hex)),
                    )
                    .into_any_element(),
            )
        }
        // Backspace：纯几何左指胶囊（左圆点 + 短横杠）
        KeyId::Backspace => {
            if !show_legends {
                return None;
            }
            let dot = if key_h >= 14.0 { 2.4 } else { 1.8 };
            let bar_w = (w * 0.24).clamp(4.5, 8.5);
            let bar_h = if key_h >= 14.0 { 1.8 } else { 1.4 };
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(1.5))
                    .child(div().size(px(dot)).rounded_full().bg(rgb(ink_hex)))
                    .child(
                        div()
                            .w(px(bar_w))
                            .h(px(bar_h))
                            .rounded_full()
                            .bg(rgb(ink_hex)),
                    )
                    .into_any_element(),
            )
        }
        // CapsLock：短横杠 + 真实系统大写锁定暖粉指示灯
        KeyId::CapsLock => {
            if !show_legends && !caps_lock_on {
                return None;
            }
            let led_size = if key_h >= 14.0 { 3.0 } else { 2.3 };
            let bar_w = (w * 0.24).clamp(4.0, 8.0);
            let bar_h = if key_h >= 14.0 { 1.8 } else { 1.4 };
            let led_hex = if caps_lock_on {
                if glow > 0.35 { 0xFFFFFF } else { 0xF06884 }
            } else {
                0xCBB9AA
            };
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.5))
                    .child(
                        div()
                            .size(px(led_size))
                            .rounded_full()
                            .bg(rgb(led_hex))
                            .when(caps_lock_on, |d| {
                                d.shadow(vec![
                                    BoxShadow::new(
                                        px(0.0),
                                        px(0.0),
                                        rgb_with_alpha(0xFF7B98, 0.85),
                                    )
                                    .blur_radius(px(4.0)),
                                ])
                            }),
                    )
                    .when(show_legends, |row| {
                        row.child(
                            div()
                                .w(px(bar_w))
                                .h(px(bar_h))
                                .rounded_full()
                                .bg(rgb(ink_hex)),
                        )
                    })
                    .into_any_element(),
            )
        }
        // 其余修饰键：极简圆润短横线（完全像高定无刻/符号客制化键帽，绝不裁切或乱码）
        _ if spec.is_modifier => {
            if !show_legends {
                return None;
            }
            let bar_w = (w * 0.32).clamp(4.5, 11.0);
            let bar_h = if key_h >= 14.0 { 1.8 } else { 1.4 };
            Some(
                div()
                    .w(px(bar_w))
                    .h(px(bar_h))
                    .rounded_full()
                    .bg(rgb(ink_hex))
                    .into_any_element(),
            )
        }
        // 常规主键：开启刻字时显示清晰居中单字符（紧凑单熊与宽版双熊均完整显示，0.75x 缩放下依然不丢失）
        _ => {
            if show_legends && spec.label.len() == 1 && w >= 7.5 {
                Some(
                    div()
                        .font_family("Segoe UI")
                        .text_size(px(legend_px))
                        .line_height(px(legend_px + 0.5))
                        .font_weight(if glow > 0.35 {
                            FontWeight::BOLD
                        } else {
                            FontWeight::SEMIBOLD
                        })
                        .text_color(rgb(ink_hex))
                        .child(spec.label)
                        .into_any_element(),
                )
            } else if !show_legends && matches!(spec.id, KeyId::F | KeyId::J) {
                Some(
                    div()
                        .w(px(3.2))
                        .h(px(1.4))
                        .rounded_full()
                        .bg(rgb(if glow > 0.35 { 0xFFFFFF } else { 0xCBB7A7 }))
                        .into_any_element(),
                )
            } else {
                None
            }
        }
    }
}

fn key_glow_palette(key: KeyId, theme: KeyboardTheme, tier: TypingTier) -> (u32, u32, u32) {
    let (mut face, mut skirt, mut halo) = match theme {
        KeyboardTheme::Yier => (YIER_GLOW_FACE, YIER_GLOW_SKIRT, YIER_GLOW_HALO),
        KeyboardTheme::Bubu => (BUBU_GLOW_FACE, BUBU_GLOW_SKIRT, BUBU_GLOW_HALO),
        KeyboardTheme::DuoShared => {
            if key == KeyId::Space {
                (SPACE_GLOW_FACE, SPACE_GLOW_SKIRT, SPACE_GLOW_HALO)
            } else if key.is_left_side() {
                (YIER_GLOW_FACE, YIER_GLOW_SKIRT, YIER_GLOW_HALO)
            } else {
                (BUBU_GLOW_FACE, BUBU_GLOW_SKIRT, BUBU_GLOW_HALO)
            }
        }
    };

    // 60s+ 持续输入微汗档：轻微融一点清透沁爽淡蓝柔光，高级克制绝不刺眼
    if tier == TypingTier::Sweat {
        face = lerp_rgb(face, SWEAT_COOL_TINT, 0.20);
        skirt = lerp_rgb(skirt, 0x5BA8DA, 0.20);
        halo = lerp_rgb(halo, SWEAT_COOL_TINT, 0.28);
    }

    (face, skirt, halo)
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ar = ((a >> 16) & 0xFF) as f32;
    let ag = ((a >> 8) & 0xFF) as f32;
    let ab = (a & 0xFF) as f32;
    let br = ((b >> 16) & 0xFF) as f32;
    let bg = ((b >> 8) & 0xFF) as f32;
    let bb = (b & 0xFF) as f32;

    let r = (ar + (br - ar) * t).round().clamp(0.0, 255.0) as u32;
    let g = (ag + (bg - ag) * t).round().clamp(0.0, 255.0) as u32;
    let bl = (ab + (bb - ab) * t).round().clamp(0.0, 255.0) as u32;
    (r << 16) | (g << 8) | bl
}

fn rgb_with_alpha(hex: u32, alpha: f32) -> Rgba {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba((hex << 8) | a)
}
