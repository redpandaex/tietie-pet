//! 小熊的奶油键盘。键帽和涟漪共用键槽坐标，待机时复用 GPUI 子视图。

use crate::sprites::SpriteCache;
use crate::state::AppState;
use gpui_kit::{
    App, BoxShadow, Context, Entity, FontWeight, IntoElement, ObjectFit, Rgba, Window, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba, svg,
};
use std::time::Instant;
use tietie_core::{
    KEYBOARD_ROWS, KeyId, KeySpec, KeyboardFacing, SnackKind, TypingSnapshot, TypingTier,
    key_layout_pos,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardTheme {
    Yier,
    Bubu,
    DuoShared,
}

#[derive(Default)]
pub struct KeyboardCache {
    idle: Option<Entity<IdleKeyboard>>,
}

#[derive(PartialEq)]
struct IdleKeyboard {
    width: f32,
    theme: KeyboardTheme,
    facing: KeyboardFacing,
    caps_lock_on: bool,
    sweat_progress: f32,
    focus: Option<FocusLight>,
}

#[derive(Clone, Copy, PartialEq)]
struct FocusLight {
    remaining: f32,
    running: bool,
}

impl FocusLight {
    fn from_timer(seconds: u32, minutes: u32, running: bool) -> Option<Self> {
        let total = minutes.max(1) * 60;
        if !running && seconds >= total {
            return None;
        }
        Some(Self {
            remaining: (seconds as f32 / total as f32).clamp(0.0, 1.0),
            running,
        })
    }
}

impl Render for IdleKeyboard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let snap = TypingSnapshot {
            caps_lock_on: self.caps_lock_on,
            sweat_progress: self.sweat_progress,
            ..Default::default()
        };
        render_mini_keyboard(&snap, self.width, self.facing, self.theme, self.focus, None)
    }
}

impl KeyboardCache {
    /// 呼吸、气泡和点心有自己的动画，键帽静止时交给 GPUI 保留上一帧的子视图。
    pub fn element(
        &mut self,
        snap: &TypingSnapshot,
        width: f32,
        facing: KeyboardFacing,
        theme: KeyboardTheme,
        cx: &mut App,
    ) -> gpui_kit::AnyElement {
        let app = cx.global::<AppState>();
        let focus = FocusLight::from_timer(
            app.reminders.pomodoro_remaining_secs,
            app.save.preferences.pomodoro_mins,
            app.reminders.pomodoro_running,
        );
        let music_bands = if focus.is_none() && app.save.preferences.music_groove_enabled {
            let music = app.music_env.music_snapshot();
            music.active.then_some(music.bands)
        } else {
            None
        };
        if snap.tier != TypingTier::Idle
            || !snap.key_glow.is_empty()
            || !snap.ripples.is_empty()
            || music_bands.is_some()
        {
            return render_mini_keyboard(snap, width, facing, theme, focus, music_bands)
                .into_any_element();
        }
        let idle = IdleKeyboard {
            width,
            theme,
            facing,
            caps_lock_on: snap.caps_lock_on,
            sweat_progress: snap.sweat_progress,
            focus,
        };
        if let Some(view) = &self.idle {
            if view.read(cx) != &idle {
                view.update(cx, |current, cx| {
                    *current = idle;
                    cx.notify();
                });
            }
            return view.clone().into_any_element();
        }
        let view = cx.new(|_| idle);
        self.idle = Some(view.clone());
        view.into_any_element()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct KeyboardMetrics {
    width: f32,
    pub total_height: f32,
    outer_pad_x: f32,
    outer_pad_top: f32,
    outer_pad_bottom: f32,
    plate_h: f32,
    plate_pad: f32,
    gap: f32,
    key_h: f32,
    lip_h: f32,
    status_bar_h: f32,
    status_gap: f32,
}

#[derive(Debug, Clone, Copy)]
struct KeySlot {
    x: f32,
    y: f32,
    w: f32,
}

impl KeyboardMetrics {
    /// 远端稍窄。每一行都是 15 个标准键宽，宽键占用的内部间隙也计入键帽。
    fn slot(self, facing: KeyboardFacing, row: usize, start_u: f32, width_u: f32) -> KeySlot {
        let (row, start_u) = match facing {
            KeyboardFacing::Bear => (KEYBOARD_ROWS.len() - 1 - row, 15.0 - start_u - width_u),
            KeyboardFacing::Viewer => (row, start_u),
        };
        // 机身、上盖、定位板各有一圈 1px 边框。
        let inner = self.width - 2.0 * (3.0 + self.outer_pad_x + self.plate_pad);
        let inset = inner * (1.0 - row as f32 / (KEYBOARD_ROWS.len() - 1) as f32) * 0.023;
        let pitch = (inner - 2.0 * inset + self.gap) / 15.0;
        KeySlot {
            x: self.plate_pad + inset + start_u * pitch,
            y: self.plate_pad + row as f32 * (self.key_h + self.gap),
            w: width_u * pitch - self.gap,
        }
    }
}

pub fn keyboard_metrics(width: f32) -> KeyboardMetrics {
    let outer_pad_x = width * 0.023;
    let outer_pad_top = width * 0.012;
    let outer_pad_bottom = width * 0.015;
    let plate_pad = width * 0.009;
    let gap = width * 0.008;
    let key_h = width * 0.057;
    let lip_h = width * 0.012;
    let status_bar_h = width * 0.0085;
    let status_gap = width * 0.013;
    let rows = KEYBOARD_ROWS.len() as f32;
    let plate_h = 2.0 * (1.0 + plate_pad) + key_h * rows + gap * (rows - 1.0);
    let total_height =
        4.0 + outer_pad_top + plate_h + status_gap + status_bar_h + outer_pad_bottom + lip_h;
    KeyboardMetrics {
        width,
        total_height,
        outer_pad_x,
        outer_pad_top,
        outer_pad_bottom,
        plate_h,
        plate_pad,
        gap,
        key_h,
        lip_h,
        status_bar_h,
        status_gap,
    }
}

/// 最后一次投喂的点心短暂摆在桌边，敲键时随爪子的按压脉冲轻弹。
pub fn desk_snack(
    treat: Option<(SnackKind, Instant)>,
    sprites: &SpriteCache,
    scale: f32,
    desk_top: f32,
    pulse: f32,
    opacity: f32,
) -> Option<impl IntoElement> {
    let (snack, placed_at) = treat?;
    let age = placed_at.elapsed().as_secs_f32();
    if age >= 12.0 {
        return None;
    }
    let appear = (age / 0.22).min(1.0);
    let fade = ((12.0 - age) / 0.5).min(1.0);
    let lift = (appear * std::f32::consts::PI).sin() * 5.0 + pulse.max(0.0) * 3.0;
    Some(
        div()
            .absolute()
            .right(px(15.0 * scale))
            .bottom(px(desk_top - 2.0 * scale))
            .w(px(34.0 * scale))
            .h(px(40.0 * scale))
            .opacity(opacity * appear * fade)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(px(4.0 * scale))
                    .w(px(26.0 * scale))
                    .h(px(4.0 * scale))
                    .rounded_full()
                    .bg(rgba(0x7D4B3730)),
            )
            .child(
                img(sprites.snack(snack))
                    .absolute()
                    .bottom(px(lift * scale))
                    .size(px(34.0 * scale))
                    .object_fit(ObjectFit::Contain),
            ),
    )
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

const SPACE_FACE: u32 = 0xFFE1DE;
const SPACE_SKIRT: u32 = 0xE4ACA6;
const SPACE_BAR_MARK: u32 = 0xBC665F;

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
fn render_mini_keyboard(
    snapshot: &TypingSnapshot,
    width_px: f32,
    facing: KeyboardFacing,
    theme: KeyboardTheme,
    focus: Option<FocusLight>,
    music_bands: Option<[f32; 8]>,
) -> gpui_kit::Div {
    let m = keyboard_metrics(width_px);
    let wide = width_px >= 235.0;
    let outer_radius = if wide { 14.0 } else { 10.5 };
    let plate_radius = if wide { 8.5 } else { 6.5 };
    let legend_px = (m.key_h * 0.59).clamp(5.8, 12.0);

    // 灯条放在前沿，给熊爪留出拍键的位置。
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

    // 专注时显示剩余时间；播放音乐时化作 8 段暖色律动频谱条；其余时候显示连续输入预热灯丝。
    let lamp = if let Some(focus) = focus {
        let rail_w = (m.width * 0.6).round();
        div()
            .w(px(rail_w))
            .h(px(m.status_bar_h))
            .rounded_full()
            .bg(rgb(0xE1D4C8))
            .child(
                div()
                    .h_full()
                    .w(px((rail_w * focus.remaining).max(1.0)))
                    .rounded_full()
                    .bg(rgb(if focus.running { 0xEC846E } else { 0xAC8D79 })),
            )
    } else if let Some(bands) = music_bands {
        let eq_w = (m.width * 0.68).round();
        let eq_h = (m.status_bar_h + 2.4).max(5.0);
        let palette: [u32; 8] = [
            0xFF8AA2, 0xFF9498, 0xFFA28A, 0xFFB07C, 0xF9B972, 0xF5A46C, 0xF79586, 0xFF8AA2,
        ];
        div()
            .w(px(eq_w))
            .h(px(eq_h))
            .flex()
            .items_end()
            .justify_between()
            .gap(px(2.0))
            .children(bands.into_iter().enumerate().map(|(i, level)| {
                let norm = level.clamp(0.0, 1.0);
                let h = (eq_h * (0.28 + norm * 0.72)).clamp(1.6, eq_h);
                let color = lerp_rgb(0xE5D4C6, palette[i], (0.38 + norm * 0.62).clamp(0.0, 1.0));
                div()
                    .flex_1()
                    .h(px(h))
                    .rounded_full()
                    .bg(rgb(color))
                    .when(norm > 0.35, |bar| {
                        bar.shadow(vec![
                            BoxShadow::new(px(0.0), px(0.0), rgb_with_alpha(palette[i], norm * 0.55).into())
                                .blur_radius(px(4.5)),
                        ])
                    })
            }))
    } else {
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
                        rgb_with_alpha(led_color, led_glow_alpha).into(),
                    )
                        .blur_radius(px(6.0))
                        .spread_radius(px(0.5)),
                ])
            })
    };

    // 构建按键点击柔光涟漪 & 漂浮星尘覆盖层（空格/回车增强清脆闪耀感）
    let mut fx_elements = Vec::new();
    for ripple in &snapshot.ripples {
        if let Some((row_idx, _, start_u, width_u)) = key_layout_pos(ripple.key) {
            let slot = m.slot(facing, row_idx, start_u, width_u);
            let cx = slot.x + slot.w * 0.5;
            let cy = slot.y + m.key_h * 0.5;

            let p = ripple.progress.clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - p).powi(3);
            let fade = (1.0 - p).powi(2);

            let (_, _, base_halo) = key_glow_palette(ripple.key, theme, snapshot.tier, facing);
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
                        BoxShadow::new(
                            px(0.0),
                            px(0.0),
                            rgb_with_alpha(base_halo, fade * 0.65).into(),
                        )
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
                        BoxShadow::new(
                            px(0.0),
                            px(0.0),
                            rgb_with_alpha(base_halo, fade * 0.7).into(),
                        )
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
        .bg(rgb(CHASSIS_LIP_BG))
        .border_1()
        .border_color(rgb(CHASSIS_LIP_BORDER))
        .shadow(vec![
            BoxShadow::new(px(0.0), px(5.0), rgba(0x52372824).into())
                .blur_radius(px(11.0))
                .spread_radius(px(0.0)),
            BoxShadow::new(px(0.0), px(1.5), rgba(0x52372816).into())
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
                // 内凹定位板 + 5 行 60% 3D 键帽 + 点击微光波纹覆盖层
                .child(
                    div()
                        .w_full()
                        .relative()
                        .h(px(m.plate_h))
                        .rounded(px(plate_radius))
                        .bg(rgb(PLATE_BG))
                        .border_1()
                        .border_color(rgb(PLATE_BORDER))
                        .shadow(vec![
                            BoxShadow::new(px(0.0), px(1.5), rgba(0x5B3F2E1A).into())
                                .blur_radius(px(2.5))
                                .inset(),
                        ])
                        .children(KEYBOARD_ROWS.iter().enumerate().flat_map(|(row_idx, row)| {
                            let mut start_u = 0.0;
                            row.iter().enumerate().map(move |(col_idx, spec)| {
                                let slot = m.slot(facing, row_idx, start_u, spec.width_units);
                                start_u += spec.width_units;
                                let glow_at = |i: usize| {
                                    row.get(i)
                                        .and_then(|key| snapshot.key_glow.get(&key.id))
                                        .copied()
                                        .unwrap_or(0.0)
                                };
                                let left = col_idx.checked_sub(1).map(glow_at).unwrap_or(0.0);
                                let bleed = left.max(glow_at(col_idx + 1)) * 0.18;
                                render_keycap(
                                    spec,
                                    slot,
                                    m.key_h,
                                    legend_px,
                                    facing,
                                    snapshot,
                                    glow_at(col_idx),
                                    bleed,
                                    theme,
                                )
                            })
                        }))
                        .children(fx_elements),
                )
                .child(lamp),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_keycap(
    spec: &KeySpec,
    slot: KeySlot,
    key_h: f32,
    legend_px: f32,
    facing: KeyboardFacing,
    snapshot: &TypingSnapshot,
    glow: f32,
    ambient_bleed: f32,
    theme: KeyboardTheme,
) -> impl IntoElement {
    let w = slot.w;
    let held = snapshot.held_keys.contains(&spec.id);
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

    let (glow_face, glow_skirt, glow_halo) =
        key_glow_palette(spec.id, theme, snapshot.tier, facing);

    // 随余晖与邻键漫反射平滑插值键帽顶盖与侧裙色，松手柔和渐隐无生硬跳闪
    let face_hex = lerp_rgb(rest_face, glow_face, surface_tint);
    let skirt_hex = lerp_rgb(rest_skirt, glow_skirt, surface_tint);
    let pressed_ink = if spec.is_modifier { 0xFFFFFF } else { 0x502E26 };
    let ink_hex = lerp_rgb(rest_ink, pressed_ink, glow_clamped);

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
        facing,
        ink_hex,
        glow_clamped,
        snapshot.caps_lock_on,
    );

    // 固定高度键位槽：底层露出圆润 3D 键帽侧裙，上层亮面顶盖随按键真实下压
    div()
        .absolute()
        .left(px(slot.x))
        .top(px(slot.y))
        .w(px(w))
        .h(px(key_h))
        .rounded(px(radius))
        .bg(rgb(skirt_hex))
        .when(glow_clamped > 0.06, |slot| {
            slot.shadow(vec![
                BoxShadow::new(
                    px(0.0),
                    px(0.0),
                    rgb_with_alpha(glow_halo, glow_clamped * 0.58).into(),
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
                .child(cap_mark),
        )
}

#[allow(clippy::too_many_arguments)]
fn build_keycap_mark(
    spec: &KeySpec,
    w: f32,
    key_h: f32,
    legend_px: f32,
    facing: KeyboardFacing,
    ink_hex: u32,
    glow: f32,
    caps_lock_on: bool,
) -> gpui_kit::AnyElement {
    let bear_facing = facing == KeyboardFacing::Bear;
    let bar_h = if key_h >= 14.0 { 1.8 } else { 1.4 };
    let bar = |width: f32| {
        div()
            .w(px(width))
            .h(px(bar_h))
            .rounded_full()
            .bg(rgb(ink_hex))
    };

    match spec.id {
        KeyId::Space => svg()
            .data(include_bytes!("../../../assets/icons/heart.svg").as_slice())
            .size(px((key_h * 0.76).clamp(6.0, 14.0)))
            .text_color(rgb(ink_hex))
            .into_any_element(),
        KeyId::Esc => {
            let dot = if key_h >= 14.0 { 3.6 } else { 2.6 };
            div()
                .size(px(dot))
                .rounded_full()
                .bg(rgb(ink_hex))
                .into_any_element()
        }
        KeyId::Enter => {
            let total_w = (w * 0.30).clamp(6.5, 11.0);
            let stem_h = if key_h >= 14.0 { 4.8 } else { 3.6 };
            div()
                .w(px(total_w))
                .h(px(stem_h))
                .relative()
                .child(
                    div()
                        .absolute()
                        .when(bear_facing, |d| d.left_0())
                        .when(!bear_facing, |d| d.right_0())
                        .top_0()
                        .w(px(bar_h))
                        .h(px(stem_h))
                        .rounded_full()
                        .bg(rgb(ink_hex)),
                )
                .child(
                    bar(total_w)
                        .absolute()
                        .left_0()
                        .when(bear_facing, |d| d.top_0())
                        .when(!bear_facing, |d| d.bottom_0()),
                )
                .into_any_element()
        }
        KeyId::Backspace => {
            let dot = if key_h >= 14.0 { 2.4 } else { 1.8 };
            div()
                .flex()
                .items_center()
                .gap(px(1.5))
                .when(bear_facing, |d| d.flex_row_reverse())
                .child(div().size(px(dot)).rounded_full().bg(rgb(ink_hex)))
                .child(bar((w * 0.24).clamp(4.5, 8.5)))
                .into_any_element()
        }
        KeyId::CapsLock => {
            let led_size = if key_h >= 14.0 { 3.0 } else { 2.3 };
            let led_hex = if caps_lock_on {
                if glow > 0.35 { 0xFFFFFF } else { 0xF06884 }
            } else {
                0xCBB9AA
            };
            div()
                .flex()
                .items_center()
                .gap(px(2.5))
                .when(bear_facing, |d| d.flex_row_reverse())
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
                                    rgb_with_alpha(0xFF7B98, 0.85).into(),
                                )
                                    .blur_radius(px(4.0)),
                            ])
                        }),
                )
                .child(bar((w * 0.24).clamp(4.0, 8.0)))
                .into_any_element()
        }
        _ if spec.is_modifier => bar((w * 0.32).clamp(4.5, 11.0)).into_any_element(),
        // 键位随键盘转向，字母、数字和标点始终面向屏幕。
        _ => div()
            .font_family("Segoe UI")
            .text_size(px(legend_px))
            .line_height(px(legend_px))
            .font_weight(if glow > 0.35 {
                FontWeight::BOLD
            } else {
                FontWeight::SEMIBOLD
            })
            .text_color(rgb(ink_hex))
            .child(spec.label)
            .into_any_element(),
    }
}

fn key_glow_palette(
    key: KeyId,
    theme: KeyboardTheme,
    tier: TypingTier,
    facing: KeyboardFacing,
) -> (u32, u32, u32) {
    let (mut face, mut skirt, mut halo) = match theme {
        KeyboardTheme::Yier => (YIER_GLOW_FACE, YIER_GLOW_SKIRT, YIER_GLOW_HALO),
        KeyboardTheme::Bubu => (BUBU_GLOW_FACE, BUBU_GLOW_SKIRT, BUBU_GLOW_HALO),
        KeyboardTheme::DuoShared => {
            if key == KeyId::Space {
                (SPACE_GLOW_FACE, SPACE_GLOW_SKIRT, SPACE_GLOW_HALO)
            } else if key.is_left_side() == (facing == KeyboardFacing::Viewer) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_is_nearest_the_bears_and_the_two_glow_colors_follow_the_keys() {
        for width in [164., 218., 227., 273., 302., 327., 378., 453.] {
            let m = keyboard_metrics(width);
            let slot = |facing, key| {
                let (row, _, x, w) = key_layout_pos(key).unwrap();
                m.slot(facing, row, x, w)
            };
            for facing in [KeyboardFacing::Bear, KeyboardFacing::Viewer] {
                let is_bear = facing == KeyboardFacing::Bear;
                assert_eq!(
                    slot(facing, KeyId::Space).y < slot(facing, KeyId::Digit1).y,
                    is_bear
                );
                let (left, right) = if is_bear {
                    (KeyId::L, KeyId::A)
                } else {
                    (KeyId::A, KeyId::L)
                };
                assert!(slot(facing, left).x < slot(facing, right).x);
                let color = |key| {
                    key_glow_palette(key, KeyboardTheme::DuoShared, TypingTier::Normal, facing).0
                };
                assert_eq!(color(left), YIER_GLOW_FACE);
                assert_eq!(color(right), BUBU_GLOW_FACE);
                for key in KEYBOARD_ROWS.iter().flat_map(|row| row.iter()) {
                    let bounds = slot(facing, key.id);
                    assert!(bounds.x >= 0.0 && bounds.w > 0.0);
                    assert!(bounds.x + bounds.w <= width - 2.0 * (m.outer_pad_x + 3.0));
                    assert!(bounds.y + m.key_h <= m.plate_h - 2.0);
                }
            }
        }
    }

    #[test]
    fn focus_light_freezes_at_the_remaining_fraction_and_clears_on_reset() {
        assert_eq!(
            FocusLight::from_timer(1500, 25, true).unwrap().remaining,
            1.0
        );
        let paused = FocusLight::from_timer(375, 25, false).unwrap();
        assert!(!paused.running);
        assert_eq!(paused.remaining, 0.25);
        assert!(FocusLight::from_timer(1500, 25, false).is_none());
    }
}
