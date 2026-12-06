//! Phase 0 程序化高清占位精灵绘制器（一二白熊 & 布布棕熊）。
//!
//! 统一使用 `256×256` RGBA 画布、脚底基线 `y = 236`，带抗锯齿圆润轮廓与柔和阴影，
//! 在 Codex 生成的正式序列帧到位前即可完整验证透明浮窗、帧动画与交互效果。

use image::{Rgba, RgbaImage};
use tietie_core::BearKind;

const CANVAS: u32 = 256;

#[derive(Clone, Copy)]
struct BearPalette {
    fur: [u8; 4],
    fur_shadow: [u8; 4],
    muzzle: [u8; 4],
    ear_inner: [u8; 4],
    outline: [u8; 4],
    cheek: [u8; 4],
    eye: [u8; 4],
    nose: [u8; 4],
    accent: [u8; 4],
}

fn palette_for(kind: BearKind) -> BearPalette {
    match kind {
        BearKind::Yier => BearPalette {
            fur: [252, 250, 245, 255],
            fur_shadow: [236, 229, 219, 255],
            muzzle: [255, 255, 253, 255],
            ear_inner: [247, 203, 206, 255],
            outline: [76, 56, 48, 255],
            cheek: [255, 162, 174, 175],
            eye: [58, 42, 36, 255],
            nose: [84, 58, 48, 255],
            accent: [255, 128, 152, 255],
        },
        BearKind::Bubu => BearPalette {
            fur: [158, 108, 76, 255],
            fur_shadow: [134, 88, 59, 255],
            muzzle: [238, 215, 190, 255],
            ear_inner: [219, 176, 146, 255],
            outline: [66, 44, 34, 255],
            cheek: [236, 134, 126, 155],
            eye: [48, 33, 27, 255],
            nose: [62, 41, 32, 255],
            accent: [255, 198, 98, 255],
        },
    }
}

#[derive(Clone, Copy)]
enum Expression {
    Normal,
    Blink,
    Happy,
    Surprised,
    Angry,
    Sleep,
}

#[derive(Clone, Copy)]
struct Pose {
    body_dy: f32,
    head_dy: f32,
    left_arm_dy: f32,
    right_arm_dy: f32,
    left_arm_dx: f32,
    right_arm_dx: f32,
    left_foot_dy: f32,
    right_foot_dy: f32,
    left_foot_dx: f32,
    right_foot_dx: f32,
    expression: Expression,
    floating_hearts: Option<f32>,
    floating_zzz: Option<f32>,
    show_shadow: bool,
    show_snack: bool,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            body_dy: 0.0,
            head_dy: 0.0,
            left_arm_dy: 0.0,
            right_arm_dy: 0.0,
            left_arm_dx: 0.0,
            right_arm_dx: 0.0,
            left_foot_dy: 0.0,
            right_foot_dy: 0.0,
            left_foot_dx: 0.0,
            right_foot_dx: 0.0,
            expression: Expression::Normal,
            floating_hearts: None,
            floating_zzz: None,
            show_shadow: true,
            show_snack: false,
        }
    }
}

/// 生成单个动作的所有占位序列帧（默认面向右侧）。
pub fn generate_clip_frames(kind: BearKind, clip_key: &str) -> Vec<RgbaImage> {
    let poses: Vec<Pose> = match clip_key {
        "walk" => vec![
            Pose {
                body_dy: -4.0,
                head_dy: -5.0,
                left_arm_dy: -4.0,
                right_arm_dy: 4.0,
                left_foot_dx: -6.0,
                left_foot_dy: -7.0,
                right_foot_dx: 6.0,
                ..Default::default()
            },
            Pose {
                body_dy: 1.0,
                head_dy: 0.0,
                ..Default::default()
            },
            Pose {
                body_dy: -4.0,
                head_dy: -5.0,
                left_arm_dy: 4.0,
                right_arm_dy: -4.0,
                left_foot_dx: 6.0,
                right_foot_dx: -6.0,
                right_foot_dy: -7.0,
                ..Default::default()
            },
            Pose {
                body_dy: 1.0,
                head_dy: 0.0,
                ..Default::default()
            },
        ],
        "drag" => vec![
            Pose {
                body_dy: -10.0,
                head_dy: -12.0,
                left_arm_dy: -24.0,
                right_arm_dy: -18.0,
                left_arm_dx: -4.0,
                right_arm_dx: 6.0,
                left_foot_dx: -5.0,
                left_foot_dy: -2.0,
                right_foot_dx: 5.0,
                right_foot_dy: 4.0,
                expression: Expression::Surprised,
                show_shadow: false,
                ..Default::default()
            },
            Pose {
                body_dy: -8.0,
                head_dy: -10.0,
                left_arm_dy: -18.0,
                right_arm_dy: -24.0,
                left_arm_dx: -6.0,
                right_arm_dx: 4.0,
                left_foot_dx: 5.0,
                left_foot_dy: 4.0,
                right_foot_dx: -5.0,
                right_foot_dy: -2.0,
                expression: Expression::Surprised,
                show_shadow: false,
                ..Default::default()
            },
        ],
        "happy" => vec![
            Pose {
                body_dy: -3.0,
                head_dy: -4.0,
                left_arm_dy: -18.0,
                right_arm_dy: -18.0,
                expression: Expression::Happy,
                floating_hearts: Some(0.0),
                ..Default::default()
            },
            Pose {
                body_dy: -10.0,
                head_dy: -12.0,
                left_arm_dy: -26.0,
                right_arm_dy: -26.0,
                left_foot_dy: -4.0,
                right_foot_dy: -4.0,
                expression: Expression::Happy,
                floating_hearts: Some(0.35),
                ..Default::default()
            },
            Pose {
                body_dy: -4.0,
                head_dy: -6.0,
                left_arm_dy: -20.0,
                right_arm_dy: -20.0,
                expression: Expression::Happy,
                floating_hearts: Some(0.70),
                ..Default::default()
            },
            Pose {
                body_dy: 0.0,
                head_dy: -1.0,
                left_arm_dy: -14.0,
                right_arm_dy: -14.0,
                expression: Expression::Happy,
                floating_hearts: Some(1.0),
                ..Default::default()
            },
        ],
        "angry" => vec![
            Pose {
                body_dy: 2.0,
                head_dy: 2.0,
                left_arm_dy: -6.0,
                right_arm_dy: -6.0,
                left_arm_dx: -4.0,
                right_arm_dx: 4.0,
                expression: Expression::Angry,
                ..Default::default()
            },
            Pose {
                body_dy: -2.0,
                head_dy: -2.0,
                left_arm_dy: -12.0,
                right_arm_dy: -12.0,
                left_arm_dx: -6.0,
                right_arm_dx: 6.0,
                expression: Expression::Angry,
                ..Default::default()
            },
        ],
        "sleep" => vec![
            Pose {
                body_dy: 5.0,
                head_dy: 8.0,
                left_arm_dy: 5.0,
                right_arm_dy: 5.0,
                expression: Expression::Sleep,
                floating_zzz: Some(0.0),
                ..Default::default()
            },
            Pose {
                body_dy: 8.0,
                head_dy: 11.0,
                left_arm_dy: 7.0,
                right_arm_dy: 7.0,
                expression: Expression::Sleep,
                floating_zzz: Some(1.0),
                ..Default::default()
            },
        ],
        "eat" => vec![
            Pose {
                body_dy: 0.0,
                head_dy: 0.0,
                left_arm_dy: -10.0,
                right_arm_dy: -12.0,
                left_arm_dx: 12.0,
                right_arm_dx: -10.0,
                expression: Expression::Happy,
                show_snack: true,
                ..Default::default()
            },
            Pose {
                body_dy: -3.0,
                head_dy: -2.0,
                left_arm_dy: -15.0,
                right_arm_dy: -15.0,
                left_arm_dx: 14.0,
                right_arm_dx: -12.0,
                expression: Expression::Normal,
                show_snack: true,
                ..Default::default()
            },
        ],
        _ => vec![
            // idle: 轻呼吸 + 第 3 帧眨眼
            Pose::default(),
            Pose {
                body_dy: -3.0,
                head_dy: -4.0,
                left_arm_dy: -2.0,
                right_arm_dy: -2.0,
                ..Default::default()
            },
            Pose {
                body_dy: -2.0,
                head_dy: -3.0,
                expression: Expression::Blink,
                ..Default::default()
            },
            Pose {
                body_dy: 1.0,
                head_dy: 1.0,
                ..Default::default()
            },
        ],
    };

    let palette = palette_for(kind);
    poses
        .into_iter()
        .map(|pose| render_bear_frame(palette, pose))
        .collect()
}

/// 生成 32×32 托盘小熊图标（RGBA 字节数组，适配 Windows 托盘与 gpui-tray）。
pub fn generate_tray_icon_rgba(size: u32) -> Vec<u8> {
    let mut img = RgbaImage::from_pixel(size, size, Rgba([0, 0, 0, 0]));
    let s = size as f32 / 32.0;

    // 温暖奶油圆底徽章
    fill_ellipse(
        &mut img,
        16.0 * s,
        16.0 * s,
        14.8 * s,
        14.8 * s,
        [255, 241, 232, 255],
    );
    // 顶部可爱棕白双熊耳剪影
    fill_outlined_ellipse(
        &mut img,
        10.0 * s,
        10.0 * s,
        4.2 * s,
        4.2 * s,
        1.4 * s,
        [255, 252, 248, 255],
        [92, 62, 48, 255],
    );
    fill_outlined_ellipse(
        &mut img,
        22.0 * s,
        10.0 * s,
        4.2 * s,
        4.2 * s,
        1.4 * s,
        [164, 112, 78, 255],
        [92, 62, 48, 255],
    );
    // 中间圆脸（偏暖白）
    fill_outlined_ellipse(
        &mut img,
        16.0 * s,
        17.5 * s,
        9.4 * s,
        8.6 * s,
        1.6 * s,
        [255, 252, 248, 255],
        [92, 62, 48, 255],
    );
    // 豆豆眼 + 粉腮红 + 小爱心鼻
    fill_ellipse(&mut img, 12.6 * s, 16.5 * s, 1.4 * s, 1.5 * s, [66, 44, 35, 255]);
    fill_ellipse(&mut img, 19.4 * s, 16.5 * s, 1.4 * s, 1.5 * s, [66, 44, 35, 255]);
    fill_ellipse(&mut img, 10.6 * s, 19.2 * s, 2.0 * s, 1.3 * s, [255, 142, 162, 210]);
    fill_ellipse(&mut img, 21.4 * s, 19.2 * s, 2.0 * s, 1.3 * s, [255, 142, 162, 210]);
    fill_ellipse(&mut img, 16.0 * s, 19.4 * s, 1.7 * s, 1.2 * s, [242, 118, 140, 255]);

    img.into_raw()
}

/// 水平翻转精灵图（用于左/右朝向复用）。
pub fn flip_horizontal(src: &RgbaImage) -> RgbaImage {
    let (w, h) = src.dimensions();
    let mut dst = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            dst.put_pixel(w - 1 - x, y, *src.get_pixel(x, y));
        }
    }
    dst
}

/// 将标准 RGBA 像素转换为 GPUI `RenderImage` 所需的 BGRA 字节序。
pub fn rgba_to_bgra(mut img: RgbaImage) -> RgbaImage {
    for px in img.pixels_mut() {
        px.0.swap(0, 2);
    }
    img
}

fn render_bear_frame(p: BearPalette, pose: Pose) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(CANVAS, CANVAS, Rgba([0, 0, 0, 0]));
    let cx = 128.0;
    let stroke = 5.2;

    // 1. 脚底柔和投影（对齐基线 y = 236）
    if pose.show_shadow {
        fill_ellipse(&mut img, cx, 235.0, 56.0, 12.0, [48, 36, 30, 52]);
    }

    // 2. 双脚（基线 y = 236）
    let foot_y = 221.0 + pose.body_dy * 0.35;
    fill_outlined_ellipse(
        &mut img,
        cx - 28.0 + pose.left_foot_dx,
        foot_y + pose.left_foot_dy,
        21.0,
        16.0,
        stroke,
        p.fur,
        p.outline,
    );
    fill_outlined_ellipse(
        &mut img,
        cx + 28.0 + pose.right_foot_dx,
        foot_y + pose.right_foot_dy,
        21.0,
        16.0,
        stroke,
        p.fur,
        p.outline,
    );

    // 3. 圆滚滚的身体
    let body_y = 178.0 + pose.body_dy;
    fill_outlined_ellipse(&mut img, cx, body_y, 56.0, 52.0, stroke, p.fur, p.outline);
    // 肚皮柔和阴影/肚兜高光
    fill_ellipse(&mut img, cx + 2.0, body_y + 8.0, 34.0, 30.0, p.muzzle);
    fill_ellipse(&mut img, cx - 18.0, body_y + 24.0, 28.0, 14.0, [
        p.fur_shadow[0],
        p.fur_shadow[1],
        p.fur_shadow[2],
        95,
    ]);

    // 4. 双手（圆润小短手）
    let arm_y = 166.0 + pose.body_dy;
    fill_outlined_ellipse(
        &mut img,
        cx - 54.0 + pose.left_arm_dx,
        arm_y + pose.left_arm_dy,
        19.0,
        16.0,
        stroke,
        p.fur,
        p.outline,
    );
    fill_outlined_ellipse(
        &mut img,
        cx + 54.0 + pose.right_arm_dx,
        arm_y + pose.right_arm_dy,
        19.0,
        16.0,
        stroke,
        p.fur,
        p.outline,
    );

    // 5. 圆耳朵
    let head_y = 104.0 + pose.head_dy;
    fill_outlined_ellipse(
        &mut img,
        cx - 46.0,
        head_y - 44.0,
        21.0,
        21.0,
        stroke,
        p.fur,
        p.outline,
    );
    fill_ellipse(&mut img, cx - 46.0, head_y - 43.0, 10.5, 10.5, p.ear_inner);

    fill_outlined_ellipse(
        &mut img,
        cx + 46.0,
        head_y - 44.0,
        21.0,
        21.0,
        stroke,
        p.fur,
        p.outline,
    );
    fill_ellipse(&mut img, cx + 46.0, head_y - 43.0, 10.5, 10.5, p.ear_inner);

    // 6. 大脑袋（微微偏右朝向，呈现自然 3/4 视角）
    fill_outlined_ellipse(&mut img, cx, head_y, 68.0, 57.0, stroke, p.fur, p.outline);

    // 7. 脸部五官（略向右偏移 +5px 作为默认右朝向）
    let fx = cx + 5.0;
    // 软萌腮红
    fill_ellipse(&mut img, fx - 33.0, head_y + 12.0, 13.0, 8.0, p.cheek);
    fill_ellipse(&mut img, fx + 31.0, head_y + 12.0, 13.0, 8.0, p.cheek);
    // 吻部
    fill_ellipse(&mut img, fx, head_y + 13.0, 21.0, 15.0, p.muzzle);

    // 眼睛
    let eye_y = head_y - 2.0;
    match pose.expression {
        Expression::Normal => {
            draw_dot_eye(&mut img, fx - 22.0, eye_y, p.eye);
            draw_dot_eye(&mut img, fx + 22.0, eye_y, p.eye);
        }
        Expression::Blink | Expression::Sleep => {
            draw_thick_segment(&mut img, fx - 30.0, eye_y + 1.0, fx - 14.0, eye_y + 2.0, 2.4, p.eye);
            draw_thick_segment(&mut img, fx + 14.0, eye_y + 2.0, fx + 30.0, eye_y + 1.0, 2.4, p.eye);
        }
        Expression::Happy => {
            draw_happy_arc(&mut img, fx - 22.0, eye_y + 3.0, 9.0, p.eye);
            draw_happy_arc(&mut img, fx + 22.0, eye_y + 3.0, 9.0, p.eye);
        }
        Expression::Surprised => {
            fill_outlined_ellipse(&mut img, fx - 22.0, eye_y, 8.0, 9.0, 2.4, [255, 255, 255, 255], p.eye);
            fill_ellipse(&mut img, fx - 22.0, eye_y, 3.6, 3.6, p.eye);
            fill_outlined_ellipse(&mut img, fx + 22.0, eye_y, 8.0, 9.0, 2.4, [255, 255, 255, 255], p.eye);
            fill_ellipse(&mut img, fx + 22.0, eye_y, 3.6, 3.6, p.eye);
        }
        Expression::Angry => {
            draw_dot_eye(&mut img, fx - 22.0, eye_y + 2.0, p.eye);
            draw_dot_eye(&mut img, fx + 22.0, eye_y + 2.0, p.eye);
            // 皱眉八字眉
            draw_thick_segment(&mut img, fx - 31.0, eye_y - 11.0, fx - 13.0, eye_y - 5.0, 2.8, p.outline);
            draw_thick_segment(&mut img, fx + 31.0, eye_y - 11.0, fx + 13.0, eye_y - 5.0, 2.8, p.outline);
            // 头顶小井字怒气符号
            draw_thick_segment(&mut img, cx + 44.0, head_y - 54.0, cx + 56.0, head_y - 42.0, 2.3, [238, 86, 86, 255]);
            draw_thick_segment(&mut img, cx + 56.0, head_y - 54.0, cx + 44.0, head_y - 42.0, 2.3, [238, 86, 86, 255]);
        }
    }

    // 鼻子 & 嘴巴
    fill_ellipse(&mut img, fx, head_y + 8.0, 6.2, 4.4, p.nose);
    match pose.expression {
        Expression::Surprised => {
            fill_outlined_ellipse(&mut img, fx, head_y + 19.0, 6.0, 7.0, 2.2, [242, 130, 146, 255], p.outline);
        }
        Expression::Angry => {
            draw_thick_segment(&mut img, fx - 8.0, head_y + 20.0, fx, head_y + 16.0, 2.2, p.outline);
            draw_thick_segment(&mut img, fx, head_y + 16.0, fx + 8.0, head_y + 20.0, 2.2, p.outline);
        }
        Expression::Happy => {
            fill_outlined_ellipse(&mut img, fx, head_y + 18.0, 8.0, 6.0, 2.0, [248, 136, 154, 255], p.outline);
        }
        _ => {
            draw_thick_segment(&mut img, fx, head_y + 12.0, fx - 6.0, head_y + 18.0, 2.1, p.outline);
            draw_thick_segment(&mut img, fx, head_y + 12.0, fx + 6.0, head_y + 18.0, 2.1, p.outline);
        }
    }

    // 可选小奶茶道具（eat 状态）
    if pose.show_snack {
        fill_outlined_ellipse(&mut img, cx + 8.0, body_y + 4.0, 15.0, 18.0, 3.0, [248, 214, 168, 255], p.outline);
        draw_thick_segment(&mut img, cx + 8.0, body_y - 12.0, cx + 14.0, body_y - 28.0, 3.0, p.accent);
    }

    // 漂浮爱心（happy 状态）
    if let Some(phase) = pose.floating_hearts {
        let lift = phase * 18.0;
        draw_heart(&mut img, cx + 52.0, 56.0 - lift, 11.0, p.accent);
        draw_heart(&mut img, cx - 54.0, 68.0 - lift * 0.7, 8.0, [255, 164, 182, 240]);
    }

    // 漂浮 Zzz（sleep 状态）
    if let Some(phase) = pose.floating_zzz {
        let lift = phase * 10.0;
        draw_letter_z(&mut img, cx + 56.0, 58.0 - lift, 14.0, [118, 152, 224, 240]);
        draw_letter_z(&mut img, cx + 72.0, 40.0 - lift * 0.8, 10.0, [146, 176, 236, 210]);
    }

    img
}

fn draw_dot_eye(img: &mut RgbaImage, cx: f32, cy: f32, color: [u8; 4]) {
    fill_ellipse(img, cx, cy, 6.2, 6.8, color);
    fill_ellipse(img, cx - 2.0, cy - 2.2, 2.0, 2.0, [255, 255, 255, 245]);
}

fn draw_happy_arc(img: &mut RgbaImage, cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    let steps = 16;
    for i in 0..steps {
        let a0 = std::f32::consts::PI + (i as f32 / steps as f32) * std::f32::consts::PI;
        let a1 = std::f32::consts::PI + ((i + 1) as f32 / steps as f32) * std::f32::consts::PI;
        draw_thick_segment(
            img,
            cx + a0.cos() * radius,
            cy + a0.sin() * (radius * 0.65),
            cx + a1.cos() * radius,
            cy + a1.sin() * (radius * 0.65),
            2.4,
            color,
        );
    }
}

fn draw_heart(img: &mut RgbaImage, cx: f32, cy: f32, size: f32, color: [u8; 4]) {
    let r = size * 0.48;
    fill_ellipse(img, cx - r * 0.72, cy - r * 0.25, r, r, color);
    fill_ellipse(img, cx + r * 0.72, cy - r * 0.25, r, r, color);
    let min_x = (cx - size * 1.3).floor().max(0.0) as u32;
    let max_x = (cx + size * 1.3).ceil().min((img.width() - 1) as f32) as u32;
    let min_y = (cy - size * 0.3).floor().max(0.0) as u32;
    let max_y = (cy + size * 1.4).ceil().min((img.height() - 1) as f32) as u32;
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5 - cx;
            let py = y as f32 + 0.5 - cy;
            if py >= 0.0 && py <= size * 1.15 && px.abs() <= (1.0 - py / (size * 1.15)) * size * 1.05 {
                blend_pixel(img, x, y, color, 1.0);
            }
        }
    }
}

fn draw_letter_z(img: &mut RgbaImage, x: f32, y: f32, s: f32, color: [u8; 4]) {
    draw_thick_segment(img, x, y, x + s, y, 2.2, color);
    draw_thick_segment(img, x + s, y, x, y + s, 2.2, color);
    draw_thick_segment(img, x, y + s, x + s, y + s, 2.2, color);
}

#[allow(clippy::too_many_arguments)]
fn fill_outlined_ellipse(
    img: &mut RgbaImage,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    stroke: f32,
    fill: [u8; 4],
    outline: [u8; 4],
) {
    fill_ellipse(img, cx, cy, rx + stroke, ry + stroke, outline);
    fill_ellipse(img, cx, cy, rx, ry, fill);
}

fn fill_ellipse(img: &mut RgbaImage, cx: f32, cy: f32, rx: f32, ry: f32, color: [u8; 4]) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let min_x = (cx - rx - 2.0).floor().max(0.0) as i32;
    let max_x = (cx + rx + 2.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (cy - ry - 2.0).floor().max(0.0) as i32;
    let max_y = (cy + ry + 2.0).ceil().min((h - 1) as f32) as i32;
    let aa = 1.25 / rx.min(ry).max(1.0);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = (x as f32 + 0.5 - cx) / rx;
            let dy = (y as f32 + 0.5 - cy) / ry;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 1.0 + aa {
                let coverage = ((1.0 + aa - dist) / (2.0 * aa)).clamp(0.0, 1.0);
                blend_pixel(img, x as u32, y as u32, color, coverage);
            }
        }
    }
}

fn draw_thick_segment(
    img: &mut RgbaImage,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    color: [u8; 4],
) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let min_x = (x0.min(x1) - radius - 2.0).floor().max(0.0) as i32;
    let max_x = (x0.max(x1) + radius + 2.0).ceil().min((w - 1) as f32) as i32;
    let min_y = (y0.min(y1) - radius - 2.0).floor().max(0.0) as i32;
    let max_y = (y0.max(y1) + radius + 2.0).ceil().min((h - 1) as f32) as i32;

    let vx = x1 - x0;
    let vy = y1 - y0;
    let len_sq = (vx * vx + vy * vy).max(0.0001);

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5 - x0;
            let py = y as f32 + 0.5 - y0;
            let t = ((px * vx + py * vy) / len_sq).clamp(0.0, 1.0);
            let dist = ((px - vx * t).powi(2) + (py - vy * t).powi(2)).sqrt();
            if dist <= radius + 1.0 {
                let coverage = (radius + 1.0 - dist).clamp(0.0, 1.0);
                blend_pixel(img, x as u32, y as u32, color, coverage);
            }
        }
    }
}

fn blend_pixel(img: &mut RgbaImage, x: u32, y: u32, src: [u8; 4], coverage: f32) {
    let sa = (src[3] as f32 / 255.0) * coverage;
    if sa <= 0.001 {
        return;
    }
    let dst = img.get_pixel(x, y).0;
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0001 {
        return;
    }
    let mix = |sc: u8, dc: u8| -> u8 {
        let v = (sc as f32 * sa + dc as f32 * da * (1.0 - sa)) / out_a;
        v.round().clamp(0.0, 255.0) as u8
    };
    img.put_pixel(
        x,
        y,
        Rgba([
            mix(src[0], dst[0]),
            mix(src[1], dst[1]),
            mix(src[2], dst[2]),
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        ]),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_non_empty_placeholder_frames() {
        for kind in [BearKind::Yier, BearKind::Bubu] {
            let frames = generate_clip_frames(kind, "idle");
            assert_eq!(frames.len(), 4);
            assert_eq!(frames[0].dimensions(), (256, 256));
            let opaque_pixels = frames[0].pixels().filter(|p| p.0[3] > 200).count();
            assert!(opaque_pixels > 5000);
        }
    }

    #[test]
    fn generates_tray_icon() {
        let rgba = generate_tray_icon_rgba(32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }
}
