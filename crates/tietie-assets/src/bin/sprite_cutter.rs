//! 纯 Rust 精灵图后处理与 2×2 WebP/PNG 切帧导入工具（零 Python 依赖）：
//! - `icon <input> <output_png>`：从绿幕方形图自动洪泛抠图去绿边，输出 `256×256` 透明底 PNG。
//! - `inspect <dir>`：检测目录下所有图片尺寸与四角 Alpha/颜色，确认是否自带透明通道。
//! - `import_zip_dir <extracted_dir> <assets_dir>`：
//!   将 8 张 2×2 序列帧 WebP/PNG 精准拆分成 32 帧（单熊 256×256、双熊 384×256，脚底基线 y=236）
//!   及 2 张伴生面板高清头像（192×192），自动兼容透明底、绿幕或纯白底闭合轮廓安全去底。

use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::png::{CompressionType, FilterType as PngFilterType, PngEncoder};
use image::imageops::FilterType;
use image::{ColorType, ImageEncoder, Rgba, RgbaImage};

const OUT_SIZE: u32 = 256;
const BASELINE_Y: u32 = 236;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        bail!(
            "Usage:\n  sprite_cutter icon <input> <output_png>\n  sprite_cutter inspect <dir>\n  sprite_cutter import_zip_dir <dir> <assets_dir>"
        );
    }

    match args[1].as_str() {
        "icon" => {
            if args.len() < 4 {
                bail!("Usage: sprite_cutter icon <input> <output_png>");
            }
            process_icon(Path::new(&args[2]), Path::new(&args[3]))
        }
        "inspect" => {
            if args.len() < 3 {
                bail!("Usage: sprite_cutter inspect <dir>");
            }
            inspect_dir(Path::new(&args[2]))
        }
        "import_zip_dir" => {
            if args.len() < 4 {
                bail!("Usage: sprite_cutter import_zip_dir <dir> <assets_dir>");
            }
            import_codex_webp_pack(Path::new(&args[2]), Path::new(&args[3]))
        }
        "import_typing_upgrade" => {
            if args.len() < 4 {
                bail!("Usage: sprite_cutter import_typing_upgrade <sheets_dir> <assets_dir>");
            }
            import_typing_upgrade_pack(Path::new(&args[2]), Path::new(&args[3]))
        }
        "import_typing_bongo" => {
            if args.len() < 4 {
                bail!("Usage: sprite_cutter import_typing_bongo <sheets_dir> <assets_dir>");
            }
            import_typing_bongo_pack(Path::new(&args[2]), Path::new(&args[3]))
        }
        "clean_png" => {
            if args.len() < 3 {
                bail!("Usage: sprite_cutter clean_png <file.png>...");
            }
            for p in &args[2..] {
                clean_png_file(Path::new(p))?;
            }
            Ok(())
        }
        other => bail!("unknown subcommand: {other}"),
    }
}

fn inspect_dir(dir: &Path) -> Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    entries.sort();

    for path in entries {
        let img = image::open(&path)
            .with_context(|| format!("failed to open {}", path.display()))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let tl = img.get_pixel(0, 0).0;
        let tr = img.get_pixel(w - 1, 0).0;
        let bl = img.get_pixel(0, h - 1).0;
        let br = img.get_pixel(w - 1, h - 1).0;
        let transparent_px = img.pixels().filter(|p| p.0[3] < 20).count();
        println!(
            "{}: {}x{} | corners={:?},{:?},{:?},{:?} | transparent_px={}",
            path.file_name().unwrap_or_default().to_string_lossy(),
            w,
            h,
            tl,
            tr,
            bl,
            br,
            transparent_px
        );
    }
    Ok(())
}

fn import_codex_webp_pack(src_dir: &Path, assets_dir: &Path) -> Result<()> {
    let load_2x2 = |name: &str| -> Result<[RgbaImage; 4]> {
        let path = src_dir.join(name);
        let src = image::open(&path)
            .with_context(|| format!("failed to open {}", path.display()))?
            .to_rgba8();
        let (w, h) = src.dimensions();
        let hw = w / 2;
        let hh = h / 2;
        Ok([
            image::imageops::crop_imm(&src, 0, 0, hw, hh).to_image(),
            image::imageops::crop_imm(&src, hw, 0, w - hw, hh).to_image(),
            image::imageops::crop_imm(&src, 0, hh, hw, h - hh).to_image(),
            image::imageops::crop_imm(&src, hw, hh, w - hw, h - hh).to_image(),
        ])
    };

    // 1. 一二（yier）— 以 idle_01 本体高度锁定统一缩放比例，彻底避免带爱心/Zzz 的帧把小熊压小！
    let yier_dir = assets_dir.join("sprites").join("yier");
    let _ = fs::remove_dir_all(&yier_dir);
    let [y_idle1, y_idle2, y_walk1, y_walk2] = load_2x2("01-yier-idle-walk.webp")?;
    let [y_drag1, y_happy1, y_angry1, y_sleep1] = load_2x2("02-yier-interactions.webp")?;
    let [y_eat1, y_eat2, y_drag2, y_happy2] = load_2x2("03-yier-boba-extra.webp")?;

    let yier_scale = reference_scale_from_idle(&y_idle1);
    save_single_uniform(&y_idle1, yier_scale, false, &yier_dir.join("idle_01.png"))?;
    save_single_uniform(&y_idle2, yier_scale, false, &yier_dir.join("idle_02.png"))?;
    save_single_uniform(&y_walk1, yier_scale, false, &yier_dir.join("walk_01.png"))?;
    save_single_uniform(&y_walk2, yier_scale, false, &yier_dir.join("walk_02.png"))?;
    save_single_uniform(&y_drag1, yier_scale, true, &yier_dir.join("drag_01.png"))?;
    save_single_uniform(&y_drag2, yier_scale, true, &yier_dir.join("drag_02.png"))?;
    save_single_uniform(&y_happy1, yier_scale, false, &yier_dir.join("happy_01.png"))?;
    save_single_uniform(&y_happy2, yier_scale, false, &yier_dir.join("happy_02.png"))?;
    save_single_uniform(&y_angry1, yier_scale, false, &yier_dir.join("angry_01.png"))?;
    save_single_uniform(&y_sleep1, yier_scale, false, &yier_dir.join("sleep_01.png"))?;
    save_single_uniform(&y_eat1, yier_scale, false, &yier_dir.join("eat_01.png"))?;
    save_single_uniform(&y_eat2, yier_scale, false, &yier_dir.join("eat_02.png"))?;

    // 2. 布布（bubu）— 同样以 idle_01 本体高度锁定统一缩放比例
    let bubu_dir = assets_dir.join("sprites").join("bubu");
    let _ = fs::remove_dir_all(&bubu_dir);
    let [b_idle1, b_idle2, b_walk1, b_walk2] = load_2x2("04-bubu-idle-walk.webp")?;
    let [b_drag1, b_happy1, b_angry1, b_sleep1] = load_2x2("05-bubu-interactions.webp")?;
    let [b_eat1, b_eat2, b_drag2, b_happy2] = load_2x2("06-bubu-boba-extra.webp")?;

    let bubu_scale = reference_scale_from_idle(&b_idle1);
    save_single_uniform(&b_idle1, bubu_scale, false, &bubu_dir.join("idle_01.png"))?;
    save_single_uniform(&b_idle2, bubu_scale, false, &bubu_dir.join("idle_02.png"))?;
    save_single_uniform(&b_walk1, bubu_scale, false, &bubu_dir.join("walk_01.png"))?;
    save_single_uniform(&b_walk2, bubu_scale, false, &bubu_dir.join("walk_02.png"))?;
    save_single_uniform(&b_drag1, bubu_scale, true, &bubu_dir.join("drag_01.png"))?;
    save_single_uniform(&b_drag2, bubu_scale, true, &bubu_dir.join("drag_02.png"))?;
    save_single_uniform(&b_happy1, bubu_scale, false, &bubu_dir.join("happy_01.png"))?;
    save_single_uniform(&b_happy2, bubu_scale, false, &bubu_dir.join("happy_02.png"))?;
    save_single_uniform(&b_angry1, bubu_scale, false, &bubu_dir.join("angry_01.png"))?;
    save_single_uniform(&b_sleep1, bubu_scale, false, &bubu_dir.join("sleep_01.png"))?;
    save_single_uniform(&b_eat1, bubu_scale, false, &bubu_dir.join("eat_01.png"))?;
    save_single_uniform(&b_eat2, bubu_scale, false, &bubu_dir.join("eat_02.png"))?;

    // 3. 双熊贴贴（duo: hug + snack）
    let duo_dir = assets_dir.join("sprites").join("duo");
    let _ = fs::remove_dir_all(&duo_dir);
    let hug_frames = load_2x2("07-duo-hug.webp")?;
    for (i, f) in hug_frames.iter().enumerate() {
        save_duo(f, &duo_dir.join(format!("hug_{:02}.png", i + 1)))?;
    }
    let snack_frames = load_2x2("08-duo-strawberry-cake.webp")?;
    for (i, f) in snack_frames.iter().enumerate() {
        save_duo(f, &duo_dir.join(format!("snack_{:02}.png", i + 1)))?;
    }

    // 4. 伴生面板 192×192 精致大头贴（一二选 happy_01，布布选 idle_01）
    let portraits_dir = assets_dir.join("portraits");
    save_portrait(&y_happy1, &portraits_dir.join("yier.png"))?;
    save_portrait(&b_idle1, &portraits_dir.join("bubu.png"))?;

    println!(
        "Imported all 32 Codex WebP frames + 2 portraits into {}",
        assets_dir.display()
    );
    Ok(())
}

/// 导入 16 张 2×2 进阶流畅版 + 真实打字流汗图集（共 64 帧），保留现有 idle/angry/sleep/eat/hug/snack，
/// 使用最大连通域本体锚点锁定比例与重心，彻底杜绝飘爱心、汗珠、速度线与呼气云造成的缩放或横移抖动。
fn import_typing_upgrade_pack(sheets_dir: &Path, assets_dir: &Path) -> Result<()> {
    let load_2x2 = |name: &str| -> Result<[RgbaImage; 4]> {
        let path = sheets_dir.join(name);
        let src = image::open(&path)
            .with_context(|| format!("failed to open {}", path.display()))?
            .to_rgba8();
        let (w, h) = src.dimensions();
        let hw = w / 2;
        let hh = h / 2;
        Ok([
            image::imageops::crop_imm(&src, 0, 0, hw, hh).to_image(),
            image::imageops::crop_imm(&src, hw, 0, w - hw, hh).to_image(),
            image::imageops::crop_imm(&src, 0, hh, hw, h - hh).to_image(),
            image::imageops::crop_imm(&src, hw, hh, w - hw, h - hh).to_image(),
        ])
    };

    for bear in ["yier", "bubu"] {
        let out_dir = assets_dir.join("sprites").join(bear);
        let walk_a = load_2x2(&format!("{bear}-walk-a.png"))?;
        let walk_b = load_2x2(&format!("{bear}-walk-b.png"))?;
        let happy = load_2x2(&format!("{bear}-happy-4f.png"))?;
        let drag = load_2x2(&format!("{bear}-drag-4f.png"))?;
        let type_normal = load_2x2(&format!("{bear}-type-normal.png"))?;
        let type_fast = load_2x2(&format!("{bear}-type-fast.png"))?;
        let type_sweat = load_2x2(&format!("{bear}-type-sweat.png"))?;

        // 1. 走路 / 跳跃 / 拎起：按直立经过帧（walk_a[2]）锁死与 idle_01 一致的 166px 角色高度
        let motion_scale = body_reference_scale(&walk_a[2], 1, 166.0, 190.0);
        for (idx, cell) in walk_a.iter().chain(walk_b.iter()).enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                motion_scale,
                Some(BASELINE_Y),
                &out_dir.join(format!("walk_{:02}.png", idx + 1)),
            )?;
        }

        // 开心蹦跳：蓄力(落基线) -> 起跳(-10px) -> 最高点(-20px) -> 落地(落基线)
        let happy_baselines = [BASELINE_Y, BASELINE_Y - 10, BASELINE_Y - 20, BASELINE_Y];
        for (idx, cell) in happy.iter().enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                motion_scale,
                Some(happy_baselines[idx]),
                &out_dir.join(format!("happy_{:02}.png", idx + 1)),
            )?;
        }

        // 拎起悬空：垂直居中 + 本体水平居中
        for (idx, cell) in drag.iter().enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                motion_scale,
                None,
                &out_dir.join(format!("drag_{:02}.png", idx + 1)),
            )?;
        }

        // 2. 单熊打字 12 帧：统一以 type_normal[0] 本体高度锁定 178px，
        // 速度线/汗珠/呼气云均不参与重心计算，切帧零横移！
        let typing_scale = body_reference_scale(&type_normal[0], 1, 178.0, 198.0);
        for (idx, cell) in type_normal.iter().enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                typing_scale,
                Some(BASELINE_Y),
                &out_dir.join(format!("type_normal_{:02}.png", idx + 1)),
            )?;
        }
        for (idx, cell) in type_fast.iter().enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                typing_scale,
                Some(BASELINE_Y),
                &out_dir.join(format!("type_fast_{:02}.png", idx + 1)),
            )?;
        }
        for (idx, cell) in type_sweat.iter().enumerate() {
            save_anchored_frame(
                cell,
                OUT_SIZE,
                OUT_SIZE,
                1,
                typing_scale,
                Some(BASELINE_Y),
                &out_dir.join(format!("type_sweat_{:02}.png", idx + 1)),
            )?;
        }
    }

    // 3. 双熊共用打字 8 帧（384×256，以两只熊本体 top-2 连通域锚定比例和重心）
    let duo_dir = assets_dir.join("sprites").join("duo");
    let duo_normal = load_2x2("duo-type-normal.png")?;
    let duo_sweat = load_2x2("duo-type-sweat.png")?;
    let duo_scale = body_reference_scale(&duo_normal[0], 2, 184.0, 342.0);
    for (idx, cell) in duo_normal.iter().enumerate() {
        save_anchored_frame(
            cell,
            384,
            256,
            2,
            duo_scale,
            Some(BASELINE_Y),
            &duo_dir.join(format!("type_normal_{:02}.png", idx + 1)),
        )?;
    }
    for (idx, cell) in duo_sweat.iter().enumerate() {
        save_anchored_frame(
            cell,
            384,
            256,
            2,
            duo_scale,
            Some(BASELINE_Y),
            &duo_dir.join(format!("type_sweat_{:02}.png", idx + 1)),
        )?;
    }

    println!(
        "Imported all 64 upgraded frames (8-frame walk, 4-frame happy/drag, solo & duo typing) into {}",
        assets_dir.display()
    );
    Ok(())
}

/// 导入 4 张 Bongo Cat 上半身趴键盘四宫格原图（`yier/bubu` 各 2 张 `2×2`），
/// 通过固定参考系锁死头部与平直胸口截断线 `y=236`（拍键小爪自然向下探出至 `y≈244`），
/// 并利用零位移同源像素精确合成完整的 3 档打字帧（每只熊 13 帧：
/// `type_normal` 4 帧、`type_fast` 专注无汗 4 帧、`type_sweat` 恒定微汗 5 帧），实现零头抖、零汗珠闪烁。
fn import_typing_bongo_pack(sheets_dir: &Path, assets_dir: &Path) -> Result<()> {
    let load_2x2 = |name: &str| -> Result<[RgbaImage; 4]> {
        let path = sheets_dir.join(name);
        let src = image::open(&path)
            .with_context(|| format!("failed to open {}", path.display()))?
            .to_rgba8();
        let (w, h) = src.dimensions();
        let hw = w / 2;
        let hh = h / 2;
        Ok([
            clean_background(&image::imageops::crop_imm(&src, 0, 0, hw, hh).to_image()),
            clean_background(&image::imageops::crop_imm(&src, hw, 0, w - hw, hh).to_image()),
            clean_background(&image::imageops::crop_imm(&src, 0, hh, hw, h - hh).to_image()),
            clean_background(&image::imageops::crop_imm(&src, hw, hh, w - hw, h - hh).to_image()),
        ])
    };

    for bear in ["yier", "bubu"] {
        let out_dir = assets_dir.join("sprites").join(bear);
        let normal = load_2x2(&format!("{bear}-desk-normal.png"))?;
        let sweat = load_2x2(&format!("{bear}-desk-sweat.png"))?;

        let (min_x, min_y, max_x, _max_y) = alpha_bbox(&normal[0], 30)
            .with_context(|| format!("{bear}-desk-normal.png cell 0 is empty"))?;
        let ref_cx = (min_x + max_x) as f32 * 0.5;
        let ref_torso_y = measure_torso_cutoff_y(&normal[0], ref_cx as u32) as f32;
        let body_w = (max_x - min_x).max(1) as f32;
        let torso_h = (ref_torso_y - min_y as f32).max(1.0);

        // 统一缩放比例：平直胸口截断线锁死在 y=236，头顶留白约 40px，拍爪下探至 y≈244（安全位于 256 画布内）
        let scale = (196.0 / torso_h).min(216.0 / body_w);

        // 从同源帧差值精准提取汗珠区域与专注小斜眉区域
        let sweat_rect = find_diff_bbox(&sweat[2], &sweat[0], 120, 520, 120, 360, 60, 5);
        let brow_rect = find_diff_bbox(&sweat[0], &normal[1], 150, 480, 200, 360, 60, 4);

        // 1. type_normal (0=抬手待机, 1=右爪拍, 2=左爪拍, 3=双爪拍)
        let normal_frames = [&normal[0], &normal[1], &normal[2], &normal[3]];

        // 2. type_fast (专注无汗: 0=专注抬手, 1=专注右拍, 2=专注左拍, 3=专注双拍)
        let fast_up = if let Some(rect) = brow_rect {
            copy_rect_pixels(&normal[0], &sweat[0], rect)
        } else {
            normal[0].clone()
        };
        let fast_both = if let Some(rect) = sweat_rect {
            copy_rect_pixels(&sweat[2], &sweat[0], rect)
        } else {
            normal[3].clone()
        };
        let fast_frames = [&fast_up, &sweat[0], &sweat[1], &fast_both];

        // 3. type_sweat (60s+ 恒定微汗: 0=微汗抬手, 1=微汗右拍, 2=微汗左拍, 3=微汗双拍, 4=弯眼缓气休息)
        let sweat_up = if let Some(rect) = sweat_rect {
            copy_rect_pixels(&fast_up, &sweat[2], rect)
        } else {
            fast_up.clone()
        };
        let sweat_right = if let Some(rect) = sweat_rect {
            copy_rect_pixels(&sweat[0], &sweat[2], rect)
        } else {
            sweat[0].clone()
        };
        let sweat_left = if let Some(rect) = sweat_rect {
            copy_rect_pixels(&sweat[1], &sweat[2], rect)
        } else {
            sweat[1].clone()
        };
        let sweat_frames = [&sweat_up, &sweat_right, &sweat_left, &sweat[2], &sweat[3]];

        for (idx, frame) in normal_frames.iter().enumerate() {
            save_bongo_frame(
                frame,
                ref_cx,
                ref_torso_y,
                scale,
                &out_dir.join(format!("type_normal_{:02}.png", idx + 1)),
            )?;
        }
        for (idx, frame) in fast_frames.iter().enumerate() {
            save_bongo_frame(
                frame,
                ref_cx,
                ref_torso_y,
                scale,
                &out_dir.join(format!("type_fast_{:02}.png", idx + 1)),
            )?;
        }
        for (idx, frame) in sweat_frames.iter().enumerate() {
            save_bongo_frame(
                frame,
                ref_cx,
                ref_torso_y,
                scale,
                &out_dir.join(format!("type_sweat_{:02}.png", idx + 1)),
            )?;
        }

        println!(
            "Imported Bongo typing frames for {bear}: scale={scale:.4}, ref_cx={ref_cx:.1}, torso_y={ref_torso_y:.1}, sweat_rect={sweat_rect:?}, brow_rect={brow_rect:?}"
        );
    }

    Ok(())
}

fn alpha_bbox(img: &RgbaImage, alpha_min: u8) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] >= alpha_min {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    found.then_some((min_x, min_y, max_x + 1, max_y + 1))
}

fn measure_torso_cutoff_y(img: &RgbaImage, center_x: u32) -> u32 {
    let (w, h) = img.dimensions();
    let mut samples = Vec::new();
    let x_start = center_x.saturating_sub(14);
    let x_end = (center_x + 14).min(w.saturating_sub(1));
    for x in x_start..=x_end {
        for y in (0..h).rev() {
            if img.get_pixel(x, y).0[3] >= 30 {
                samples.push(y);
                break;
            }
        }
    }
    if samples.is_empty() {
        return h.saturating_sub(1);
    }
    samples.sort_unstable();
    samples[samples.len() / 2]
}

#[allow(clippy::too_many_arguments)]
fn find_diff_bbox(
    a: &RgbaImage,
    b: &RgbaImage,
    search_x0: u32,
    search_x1: u32,
    search_y0: u32,
    search_y1: u32,
    threshold: i32,
    pad: u32,
) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = a.dimensions();
    let x1_lim = search_x1.min(w);
    let y1_lim = search_y1.min(h);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0u32, 0u32);
    let mut found = false;
    for y in search_y0.min(h)..y1_lim {
        for x in search_x0.min(w)..x1_lim {
            let pa = a.get_pixel(x, y).0;
            let pb = b.get_pixel(x, y).0;
            let diff = (pa[0] as i32 - pb[0] as i32).abs()
                + (pa[1] as i32 - pb[1] as i32).abs()
                + (pa[2] as i32 - pb[2] as i32).abs()
                + (pa[3] as i32 - pb[3] as i32).abs();
            if diff >= threshold {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    found.then_some((
        min_x.saturating_sub(pad),
        min_y.saturating_sub(pad),
        (max_x + 1 + pad).min(w),
        (max_y + 1 + pad).min(h),
    ))
}

fn copy_rect_pixels(base: &RgbaImage, patch_src: &RgbaImage, rect: (u32, u32, u32, u32)) -> RgbaImage {
    let mut out = base.clone();
    let (x0, y0, x1, y1) = rect;
    for y in y0..y1 {
        for x in x0..x1 {
            out.put_pixel(x, y, *patch_src.get_pixel(x, y));
        }
    }
    out
}

fn save_bongo_frame(
    cell: &RgbaImage,
    ref_cx: f32,
    ref_torso_y: f32,
    scale: f32,
    out_path: &Path,
) -> Result<()> {
    let (w, h) = cell.dimensions();
    // 固定裁剪窗口（完全覆盖头耳与下探小爪），确保 13 帧重采样相位 100% 一致、绝无亚像素抖动
    let crop_x0 = (ref_cx - 260.0).round().max(0.0) as u32;
    let crop_y0 = (ref_torso_y - 475.0).round().max(0.0) as u32;
    let crop_w = 520u32.min(w.saturating_sub(crop_x0));
    let crop_h = 520u32.min(h.saturating_sub(crop_y0));
    let sub = image::imageops::crop_imm(cell, crop_x0, crop_y0, crop_w, crop_h).to_image();

    let nw = (crop_w as f32 * scale).round().max(1.0) as u32;
    let nh = (crop_h as f32 * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(&sub, nw, nh, FilterType::Lanczos3);

    let cx_in_resized = (ref_cx - crop_x0 as f32) * scale;
    let torso_y_in_resized = (ref_torso_y - crop_y0 as f32) * scale;
    let dx = (OUT_SIZE as f32 * 0.5 - cx_in_resized).round() as i64;
    let dy = (BASELINE_Y as f32 - torso_y_in_resized).round() as i64;

    let mut canvas = RgbaImage::from_pixel(OUT_SIZE, OUT_SIZE, Rgba([0, 0, 0, 0]));
    image::imageops::overlay(&mut canvas, &resized, dx, dy);
    save_png(&canvas, out_path)
}

/// 寻找前 `top_k` 个最大非透明连通域的合并包围盒，自动忽略飘浮爱心、汗珠、速度线与呼气云。
fn main_body_bbox(img: &RgbaImage, top_k: usize) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut components: Vec<(usize, u32, u32, u32, u32)> = Vec::new();
    let mut queue = VecDeque::new();

    for sy in 0..h {
        for sx in 0..w {
            let start_idx = (sy * w + sx) as usize;
            if visited[start_idx] || img.get_pixel(sx, sy).0[3] < 30 {
                continue;
            }
            visited[start_idx] = true;
            queue.push_back((sx, sy));
            let mut count = 0usize;
            let (mut min_x, mut min_y, mut max_x, mut max_y) = (sx, sy, sx, sy);

            while let Some((x, y)) = queue.pop_front() {
                count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);

                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx < w && ny < h {
                        let nidx = (ny * w + nx) as usize;
                        if !visited[nidx] && img.get_pixel(nx, ny).0[3] >= 30 {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }
            components.push((count, min_x, min_y, max_x, max_y));
        }
    }

    if components.is_empty() {
        return None;
    }
    components.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for &(_, x0, y0, x1, y1) in components.iter().take(top_k.max(1)) {
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    }
    Some((min_x, min_y, max_x + 1, max_y + 1))
}

fn body_reference_scale(cell: &RgbaImage, top_k: usize, target_h: f32, max_w: f32) -> f32 {
    let cleaned = clean_background(cell);
    if let Some((x0, y0, x1, y1)) = main_body_bbox(&cleaned, top_k) {
        let bw = (x1 - x0).max(1) as f32;
        let bh = (y1 - y0).max(1) as f32;
        (target_h / bh).min(max_w / bw)
    } else {
        reference_scale_from_idle(&cleaned)
    }
}

fn save_anchored_frame(
    cell: &RgbaImage,
    canvas_w: u32,
    canvas_h: u32,
    top_k: usize,
    uniform_scale: f32,
    baseline_y: Option<u32>,
    out_path: &Path,
) -> Result<()> {
    let cleaned = clean_background(cell);
    let (w, h) = cleaned.dimensions();

    // 全图非透明包围盒（保留爱心、汗珠、速度线与呼气云）
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if cleaned.get_pixel(x, y).0[3] >= 20 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    if !found {
        return save_png(
            &RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([0, 0, 0, 0])),
            out_path,
        );
    }

    let trim_x0 = min_x.saturating_sub(2);
    let trim_y0 = min_y.saturating_sub(2);
    let trim_x1 = (max_x + 3).min(w);
    let trim_y1 = (max_y + 3).min(h);
    let trimmed =
        image::imageops::crop_imm(&cleaned, trim_x0, trim_y0, trim_x1 - trim_x0, trim_y1 - trim_y0)
            .to_image();

    let (body_x0, _body_y0, body_x1, body_y1) =
        main_body_bbox(&cleaned, top_k).unwrap_or((min_x, min_y, max_x + 1, max_y + 1));

    let max_fit = ((canvas_w.saturating_sub(8)) as f32 / trimmed.width().max(1) as f32)
        .min((canvas_h.saturating_sub(10)) as f32 / trimmed.height().max(1) as f32);
    let scale = uniform_scale.min(max_fit);

    let nw = (trimmed.width() as f32 * scale).round().max(1.0) as u32;
    let nh = (trimmed.height() as f32 * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(&trimmed, nw, nh, FilterType::Lanczos3);

    // 将本体水平中心与本体脚底基线投影到缩放后的贴图坐标中
    let body_cx_in_resized = ((body_x0 + body_x1) as f32 * 0.5 - trim_x0 as f32) * scale;
    let body_bottom_in_resized = (body_y1.saturating_sub(trim_y0)) as f32 * scale;

    let max_dx = canvas_w.saturating_sub(nw).saturating_sub(4) as f32;
    let dx = (canvas_w as f32 * 0.5 - body_cx_in_resized)
        .round()
        .clamp(4.0, max_dx.max(4.0)) as i64;

    let max_dy = canvas_h.saturating_sub(nh).saturating_sub(4) as f32;
    let dy = match baseline_y {
        Some(base_y) => (base_y as f32 - body_bottom_in_resized)
            .round()
            .clamp(4.0, max_dy.max(4.0)) as i64,
        None => ((canvas_h.saturating_sub(nh)) / 2) as i64,
    };

    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([0, 0, 0, 0]));
    image::imageops::overlay(&mut canvas, &resized, dx, dy);
    save_png(&canvas, out_path)
}

fn clean_background(cell: &RgbaImage) -> RgbaImage {
    let mut img = cell.clone();
    let (w, h) = img.dimensions();
    let corners = [
        img.get_pixel(0, 0).0,
        img.get_pixel(w - 1, 0).0,
        img.get_pixel(0, h - 1).0,
        img.get_pixel(w - 1, h - 1).0,
    ];
    // 如果四角本身已是透明通道，无需去底！
    if corners.iter().all(|c| c[3] < 20) {
        return img;
    }
    // 绿幕背景
    if corners
        .iter()
        .all(|c| c[1] as i32 >= 110 && (c[1] as i32 - c[0] as i32) >= 40)
    {
        remove_chroma_green_background(&mut img);
        return img;
    }
    // 纯白/近白背景：从外边界洪泛清除，闭合深棕描边完整保护一二内部纯白毛发！
    if corners
        .iter()
        .all(|c| c[0] >= 235 && c[1] >= 235 && c[2] >= 235)
    {
        remove_exterior_white_background(&mut img);
    }
    img
}

fn reference_scale_from_idle(idle_cell: &RgbaImage) -> f32 {
    let cleaned = clean_background(idle_cell);
    let trimmed = crop_to_alpha_bbox(&cleaned, 2);
    // 待机帧不含漂浮爱心/Zzz，将其高度规范到 166px，为头顶漂浮爱心留出充足画布余量
    let ref_height = 166.0f32;
    let scale_h = ref_height / trimmed.height().max(1) as f32;
    let scale_w = 186.0 / trimmed.width().max(1) as f32;
    scale_h.min(scale_w)
}

fn save_single_uniform(
    cell: &RgbaImage,
    uniform_scale: f32,
    airborne: bool,
    out_path: &Path,
) -> Result<()> {
    let cleaned = clean_background(cell);
    let trimmed = crop_to_alpha_bbox(&cleaned, 2);
    // 仅在极端溢出 248px 画布时按比例微缩，否则严格保持与 idle 相同的缩放比
    let max_fit = (244.0 / trimmed.width().max(1) as f32).min(230.0 / trimmed.height().max(1) as f32);
    let scale = uniform_scale.min(max_fit);
    let nw = (trimmed.width() as f32 * scale).round().max(1.0) as u32;
    let nh = (trimmed.height() as f32 * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(&trimmed, nw, nh, FilterType::Lanczos3);

    // 按下半身（底部 55% 区域）水平重心居中，防止右上角飘爱心把小熊整体往左拉偏
    let body_center_x = lower_body_center_x(&resized);
    let dx = (128.0 - body_center_x)
        .round()
        .clamp(4.0, (OUT_SIZE.saturating_sub(nw).saturating_sub(4)) as f32) as i64;
    let dy = if airborne {
        ((OUT_SIZE.saturating_sub(nh)) / 2) as i64
    } else {
        (BASELINE_Y.saturating_sub(nh)) as i64
    };

    let mut canvas = RgbaImage::from_pixel(OUT_SIZE, OUT_SIZE, Rgba([0, 0, 0, 0]));
    image::imageops::overlay(&mut canvas, &resized, dx, dy);
    save_png(&canvas, out_path)
}

fn lower_body_center_x(img: &RgbaImage) -> f32 {
    let (w, h) = img.dimensions();
    let start_y = (h as f32 * 0.45) as u32;
    let mut min_x = w;
    let mut max_x = 0u32;
    let mut found = false;
    for y in start_y..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] >= 30 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                found = true;
            }
        }
    }
    if found {
        (min_x as f32 + max_x as f32) * 0.5
    } else {
        w as f32 * 0.5
    }
}

fn save_duo(cell: &RgbaImage, out_path: &Path) -> Result<()> {
    let cleaned = clean_background(cell);
    let trimmed = crop_to_alpha_bbox(&cleaned, 2);
    let scale_h = 186.0 / trimmed.height().max(1) as f32;
    let scale_w = 344.0 / trimmed.width().max(1) as f32;
    let scale = scale_h.min(scale_w);
    let nw = (trimmed.width() as f32 * scale).round().max(1.0) as u32;
    let nh = (trimmed.height() as f32 * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(&trimmed, nw, nh, FilterType::Lanczos3);

    let mut canvas = RgbaImage::from_pixel(384, 256, Rgba([0, 0, 0, 0]));
    let dx = (384u32.saturating_sub(nw)) / 2;
    let dy = BASELINE_Y.saturating_sub(nh);
    image::imageops::overlay(&mut canvas, &resized, dx as i64, dy as i64);
    save_png(&canvas, out_path)
}

fn save_portrait(cell: &RgbaImage, out_path: &Path) -> Result<()> {
    let cleaned = clean_background(cell);
    let trimmed = crop_to_alpha_bbox(&cleaned, 2);
    let fitted = fit_centered(&trimmed, 192, 168);
    save_png(&fitted, out_path)
}

fn process_icon(input: &Path, output: &Path) -> Result<()> {
    let src = image::open(input)
        .with_context(|| format!("failed to open {}", input.display()))?
        .to_rgba8();
    let cleaned = clean_background(&src);
    let trimmed = crop_to_alpha_bbox(&cleaned, 4);
    let fitted = fit_centered(&trimmed, OUT_SIZE, 232);
    save_png(&fitted, output)?;
    println!("saved icon -> {}", output.display());
    Ok(())
}

/// 外部白底洪泛抠图 + 轮廓抗锯齿柔和羽化（完全保护深棕闭合描边内部的一二白毛！）。
fn remove_exterior_white_background(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    let mut visited = vec![false; (w * h) as usize];
    let mut queue = VecDeque::new();

    let is_near_white = |p: [u8; 4]| -> bool {
        let min_c = p[0].min(p[1]).min(p[2]);
        let max_c = p[0].max(p[1]).max(p[2]);
        min_c >= 232 && (max_c - min_c) <= 18
    };

    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let idx = (y * w + x) as usize;
            if !visited[idx] && is_near_white(img.get_pixel(x, y).0) {
                visited[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            let idx = (y * w + x) as usize;
            if !visited[idx] && is_near_white(img.get_pixel(x, y).0) {
                visited[idx] = true;
                queue.push_back((x, y));
            }
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h {
                let nidx = (ny * w + nx) as usize;
                if !visited[nidx] && is_near_white(img.get_pixel(nx, ny).0) {
                    visited[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    // 紧邻透明背景的 1px 抗锯齿浅灰/浅白边缘反混合，消除深色壁纸上的白毛边
    let snapshot = img.clone();
    for y in 0..h {
        for x in 0..w {
            let px = snapshot.get_pixel(x, y).0;
            if px[3] == 0 {
                continue;
            }
            let mut touches_bg = false;
            'nbr: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0
                        && nx < w as i32
                        && ny >= 0
                        && ny < h as i32
                        && snapshot.get_pixel(nx as u32, ny as u32).0[3] == 0
                    {
                        touches_bg = true;
                        break 'nbr;
                    }
                }
            }
            if !touches_bg {
                continue;
            }
            let luma = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
            if luma > 0.72 {
                let alpha = ((1.0 - luma) / 0.28).clamp(0.0, 1.0);
                let new_a = (alpha * 255.0).round() as u8;
                if new_a < 18 {
                    img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                } else {
                    // 还原深棕描边色，避免白边发灰
                    img.put_pixel(x, y, Rgba([82, 54, 42, new_a]));
                }
            }
        }
    }
}

fn remove_chroma_green_background(img: &mut RgbaImage) {
    let (w, h) = img.dimensions();
    let mut visited = vec![false; (w * h) as usize];
    let mut queue = VecDeque::new();

    let is_green_bg = |p: [u8; 4]| -> bool {
        let r = p[0] as i32;
        let g = p[1] as i32;
        let b = p[2] as i32;
        g >= 110 && (g - r) >= 40 && (g - b) >= 40
    };

    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            let idx = (y * w + x) as usize;
            if !visited[idx] && is_green_bg(img.get_pixel(x, y).0) {
                visited[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            let idx = (y * w + x) as usize;
            if !visited[idx] && is_green_bg(img.get_pixel(x, y).0) {
                visited[idx] = true;
                queue.push_back((x, y));
            }
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx < w && ny < h {
                let nidx = (ny * w + nx) as usize;
                if !visited[nidx] {
                    let px = img.get_pixel(nx, ny).0;
                    let r = px[0] as i32;
                    let g = px[1] as i32;
                    let b = px[2] as i32;
                    if g >= 95 && (g - r) >= 28 && (g - b) >= 28 {
                        visited[nidx] = true;
                        queue.push_back((nx, ny));
                    }
                }
            }
        }
    }

    for _pass in 0..2 {
        let snapshot = img.clone();
        for y in 0..h {
            for x in 0..w {
                let px = snapshot.get_pixel(x, y).0;
                if px[3] == 0 {
                    continue;
                }
                let mut touches_transparent = false;
                'nbr: for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0
                            && nx < w as i32
                            && ny >= 0
                            && ny < h as i32
                            && snapshot.get_pixel(nx as u32, ny as u32).0[3] < 30
                        {
                            touches_transparent = true;
                            break 'nbr;
                        }
                    }
                }
                if !touches_transparent {
                    continue;
                }
                let r = px[0] as f32;
                let g = px[1] as f32;
                let b = px[2] as f32;
                let rb_max = r.max(b);
                let green_excess = (g - rb_max).max(0.0);
                if green_excess > 12.0 {
                    let spill_ratio = (green_excess / 120.0).clamp(0.0, 1.0);
                    let new_a = ((px[3] as f32) * (1.0 - spill_ratio * 0.92)).round() as u8;
                    if new_a < 18 {
                        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    } else {
                        img.put_pixel(x, y, Rgba([px[0], rb_max.round() as u8, px[2], new_a]));
                    }
                }
            }
        }
    }
}

fn crop_to_alpha_bbox(img: &RgbaImage, pad: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..h {
        for x in 0..w {
            if img.get_pixel(x, y).0[3] >= 20 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    if !found {
        return RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
    }
    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + 1 + pad).min(w);
    let y1 = (max_y + 1 + pad).min(h);
    image::imageops::crop_imm(img, x0, y0, x1 - x0, y1 - y0).to_image()
}

fn fit_centered(trimmed: &RgbaImage, canvas_size: u32, inner_max: u32) -> RgbaImage {
    let scale = inner_max as f32 / trimmed.width().max(trimmed.height()).max(1) as f32;
    let nw = (trimmed.width() as f32 * scale).round().max(1.0) as u32;
    let nh = (trimmed.height() as f32 * scale).round().max(1.0) as u32;
    let resized = image::imageops::resize(trimmed, nw, nh, FilterType::Lanczos3);

    let mut canvas = RgbaImage::from_pixel(canvas_size, canvas_size, Rgba([0, 0, 0, 0]));
    let dx = (canvas_size.saturating_sub(nw)) / 2;
    let dy = (canvas_size.saturating_sub(nh)) / 2;
    image::imageops::overlay(&mut canvas, &resized, dx as i64, dy as i64);
    canvas
}

fn clean_png_file(path: &Path) -> Result<()> {
    let before = fs::metadata(path)?.len();
    let mut img = image::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?
        .to_rgba8();
    let mut cleaned_px = 0usize;
    for px in img.pixels_mut() {
        if px.0[3] == 0 && (px.0[0] != 0 || px.0[1] != 0 || px.0[2] != 0) {
            px.0 = [0, 0, 0, 0];
            cleaned_px += 1;
        }
    }
    save_png(&img, path)?;
    let after = fs::metadata(path)?.len();
    println!(
        "{}: {:.1} KB -> {:.1} KB (saved {:.1} KB, zeroed {} transparent px)",
        path.display(),
        before as f64 / 1024.0,
        after as f64 / 1024.0,
        (before as i64 - after as i64) as f64 / 1024.0,
        cleaned_px
    );
    Ok(())
}

fn save_png(img: &RgbaImage, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = fs::File::create(path)
        .with_context(|| format!("failed to create {}", path.display()))?;
    let encoder = PngEncoder::new_with_quality(
        std::io::BufWriter::new(file),
        CompressionType::Best,
        PngFilterType::Adaptive,
    );
    encoder
        .write_image(img.as_raw(), img.width(), img.height(), ColorType::Rgba8.into())
        .with_context(|| format!("failed to encode {}", path.display()))?;
    Ok(())
}
