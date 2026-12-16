pub mod manifest;
pub mod placeholder;
pub mod player;

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, RgbaImage};
use tietie_core::{BearKind, PackId};

pub use manifest::{CharacterManifest, ClipSpec, DuoManifest, SpriteManifest};
pub use placeholder::{flip_horizontal, generate_tray_icon_rgba, rgba_to_bgra};
pub use player::FramePlayer;

/// 返回指定角色包对应的资源根目录：
/// - 默认 `一二 & 布布` 直接复用 `assets/` 根目录；
/// - 其余扩展角色包位于 `assets/packs/<pack_id>/`。
pub fn pack_assets_root(assets_root: &Path, pack: PackId) -> PathBuf {
    match pack {
        PackId::YierBubu => assets_root.to_path_buf(),
        other => assets_root.join("packs").join(other.id()),
    }
}

/// 优先从 `assets/icon.png` 加载并高质量缩放为托盘尺寸 RGBA；缺失时回退到程序化图标。
pub fn load_tray_icon_rgba(assets_root: &Path, size: u32) -> Vec<u8> {
    let icon_path = assets_root.join("icon.png");
    if let Ok(img) = image::open(&icon_path) {
        let resized = img.to_rgba8();
        let scaled = image::imageops::resize(
            &resized,
            size,
            size,
            image::imageops::FilterType::Lanczos3,
        );
        return scaled.into_raw();
    }
    generate_tray_icon_rgba(size)
}

/// 一段可直接播放的精灵帧序列（已统一成 RGBA，重复路径共享同一 `Arc<RgbaImage>`）。
#[derive(Debug, Clone)]
pub struct LoadedClip {
    pub fps: f32,
    pub looping: bool,
    /// 可选逐帧真实时长（秒），用于精确还原 GIF 的快眨眼/慢停顿节奏。
    pub frame_durations: Option<Vec<f32>>,
    pub frames_right: Vec<Arc<RgbaImage>>,
    /// 仅需要左右朝向翻转的动作才生成镜像帧；正面打字/睡眠/双熊合体帧省略以节省内存。
    pub frames_left: Option<Vec<Arc<RgbaImage>>>,
    pub from_disk: bool,
}

fn needs_horizontal_flip(clip_key: &str) -> bool {
    matches!(
        clip_key,
        "idle" | "walk" | "drag" | "happy" | "angry" | "eat" | "dance" | "hot" | "hold"
    )
}

fn flip_frames_dedup(frames: &[Arc<RgbaImage>]) -> Vec<Arc<RgbaImage>> {
    let mut cache: HashMap<usize, Arc<RgbaImage>> = HashMap::with_capacity(frames.len());
    frames
        .iter()
        .map(|frame| {
            let ptr = Arc::as_ptr(frame) as usize;
            cache
                .entry(ptr)
                .or_insert_with(|| Arc::new(flip_horizontal(frame)))
                .clone()
        })
        .collect()
}

/// 单个角色的完整动作帧集合。
#[derive(Debug, Clone)]
pub struct CharacterSpriteBank {
    pub kind: BearKind,
    pub clips: HashMap<String, LoadedClip>,
}

impl CharacterSpriteBank {
    /// 优先从 `assets_root` 读取默认角色包（一二 & 布布）；缺失时回退占位精灵。
    pub fn load_or_placeholder(
        kind: BearKind,
        manifest: &SpriteManifest,
        assets_root: &Path,
    ) -> Result<Self> {
        Self::load_for_pack(PackId::YierBubu, kind, manifest, assets_root)
    }

    /// 为指定角色包与槽位加载精灵帧（兼容 PNG 帧序列与透明动态 GIF 自动发现）。
    pub fn load_for_pack(
        pack: PackId,
        kind: BearKind,
        manifest: &SpriteManifest,
        pack_root: &Path,
    ) -> Result<Self> {
        let mut clips = HashMap::new();
        let mut path_cache: HashMap<String, Arc<RgbaImage>> = HashMap::new();
        let slot_id = pack.slot_id(kind);
        let char_spec = manifest.characters.get(slot_id);

        let clip_keys = ["idle", "walk", "drag", "happy", "angry", "sleep", "eat"];
        for key in clip_keys {
            let spec = char_spec.and_then(|c| c.clips.get(key));
            let looping = spec.map(|s| s.looping).unwrap_or(true);

            let disk_clip = spec
                .and_then(|s| try_load_clip_from_disk_full(pack_root, &s.frames, &mut path_cache))
                .or_else(|| {
                    try_load_gif_clip_full(&pack_root.join(format!("sprites/{slot_id}/{key}.gif")))
                })
                .or_else(|| {
                    try_discover_numbered_pngs(pack_root, slot_id, key, &mut path_cache)
                        .map(|frames| (frames, None, None))
                });

            let (frames_right, gif_fps, frame_durations, from_disk) = match disk_clip {
                Some((frames, g_fps, durations)) => (frames, g_fps, durations, true),
                None => (
                    placeholder::generate_clip_frames(kind, key)
                        .into_iter()
                        .map(Arc::new)
                        .collect(),
                    None,
                    None,
                    false,
                ),
            };

            let fps = spec
                .map(|s| s.fps)
                .filter(|f| *f > 0.0)
                .or(gif_fps)
                .unwrap_or(5.0);
            let frames_left =
                needs_horizontal_flip(key).then(|| flip_frames_dedup(&frames_right));
            clips.insert(
                key.to_string(),
                LoadedClip {
                    fps,
                    looping,
                    frame_durations,
                    frames_right,
                    frames_left,
                    from_disk,
                },
            );
        }

        // 若当前非默认角色包已有真实 idle 磁盘帧，让缺失的次要基础动作优雅回退到真实 idle，
        // 避免切换到奶龙/线条小狗/噜噜时在某个冷门动作突然闪出占位熊。
        if pack != PackId::YierBubu
            && let Some(real_idle) = clips.get("idle").filter(|c| c.from_disk).cloned()
        {
            for key in ["walk", "drag", "happy", "angry", "sleep", "eat"] {
                if clips.get(key).is_some_and(|c| !c.from_disk) {
                    let mut fallback = real_idle.clone();
                    fallback.frames_left = needs_horizontal_flip(key)
                        .then(|| flip_frames_dedup(&fallback.frames_right));
                    clips.insert(key.to_string(), fallback);
                }
            }
        }

        // 加载 manifest 中额外的扩展动作帧（如打字模式 type_normal / type_fast / type_sweat、动图 dance / hot / hold）
        if let Some(cs) = char_spec {
            for (key, spec) in &cs.clips {
                if clips.contains_key(key) {
                    continue;
                }
                if let Some((frames_right, gif_fps, frame_durations)) =
                    try_load_clip_from_disk_full(pack_root, &spec.frames, &mut path_cache)
                {
                    let frames_left =
                        needs_horizontal_flip(key).then(|| flip_frames_dedup(&frames_right));
                    clips.insert(
                        key.clone(),
                        LoadedClip {
                            fps: if spec.fps > 0.0 {
                                spec.fps
                            } else {
                                gif_fps.unwrap_or(8.0)
                            },
                            looping: spec.looping,
                            frame_durations,
                            frames_right,
                            frames_left,
                            from_disk: true,
                        },
                    );
                }
            }
        }

        // 自动发现可选的扩展 GIF / PNG 动作（dance / hot / hold / type_normal / type_fast / type_sweat）
        for extra_key in ["dance", "hot", "hold", "type_normal", "type_fast", "type_sweat"] {
            if clips.contains_key(extra_key) {
                continue;
            }
            let rel_gif = format!("sprites/{slot_id}/{extra_key}.gif");
            let loaded = try_load_gif_clip_full(&pack_root.join(&rel_gif)).or_else(|| {
                try_discover_numbered_pngs(pack_root, slot_id, extra_key, &mut path_cache)
                    .map(|frames| (frames, None, None))
            });
            if let Some((frames_right, gif_fps, frame_durations)) = loaded {
                let is_typing = extra_key.starts_with("type_");
                let frames_left =
                    needs_horizontal_flip(extra_key).then(|| flip_frames_dedup(&frames_right));
                clips.insert(
                    extra_key.to_string(),
                    LoadedClip {
                        fps: if is_typing {
                            1.0
                        } else {
                            gif_fps.unwrap_or(8.0)
                        },
                        looping: !is_typing,
                        frame_durations: if is_typing { None } else { frame_durations },
                        frames_right,
                        frames_left,
                        from_disk: true,
                    },
                );
            }
        }

        // 打字扩展回退：若新角色包提供了 type_normal，则 type_fast / type_sweat 自动复用以支持完整打字同步
        if let Some(normal) = clips.get("type_normal").cloned() {
            clips
                .entry("type_fast".to_string())
                .or_insert_with(|| normal.clone());
            clips
                .entry("type_sweat".to_string())
                .or_insert_with(|| normal);
        }

        Ok(Self { kind, clips })
    }

    pub fn clip(&self, key: &str) -> &LoadedClip {
        self.clips
            .get(key)
            .or_else(|| self.clips.get("idle"))
            .expect("idle clip always exists")
    }
}

/// 双宠合体贴贴动作帧集合（`duo/hug`、`duo/snack`、`duo/dance`）。
#[derive(Debug, Clone, Default)]
pub struct DuoSpriteBank {
    pub clips: HashMap<String, LoadedClip>,
}

impl DuoSpriteBank {
    pub fn load(manifest: &SpriteManifest, assets_root: &Path) -> Self {
        let mut clips = HashMap::new();
        let mut path_cache: HashMap<String, Arc<RgbaImage>> = HashMap::new();
        if let Some(duo) = &manifest.duo {
            for (key, spec) in &duo.clips {
                if let Some((frames_right, gif_fps, frame_durations)) =
                    try_load_clip_from_disk_full(assets_root, &spec.frames, &mut path_cache)
                {
                    clips.insert(
                        key.clone(),
                        LoadedClip {
                            fps: if spec.fps > 0.0 {
                                spec.fps
                            } else {
                                gif_fps.unwrap_or(8.0)
                            },
                            looping: spec.looping,
                            frame_durations,
                            frames_right,
                            frames_left: None,
                            from_disk: true,
                        },
                    );
                }
            }
        }
        for key in ["hug", "snack", "dance"] {
            if clips.contains_key(key) {
                continue;
            }
            let gif_path = assets_root.join(format!("sprites/duo/{key}.gif"));
            let loaded = try_load_gif_clip_full(&gif_path).or_else(|| {
                try_discover_numbered_pngs(assets_root, "duo", key, &mut path_cache)
                    .map(|frames| (frames, None, None))
            });
            if let Some((frames_right, gif_fps, frame_durations)) = loaded {
                clips.insert(
                    key.to_string(),
                    LoadedClip {
                        fps: gif_fps.unwrap_or(6.0),
                        looping: true,
                        frame_durations,
                        frames_right,
                        frames_left: None,
                        from_disk: true,
                    },
                );
            }
        }
        Self { clips }
    }
}

fn try_discover_numbered_pngs(
    assets_root: &Path,
    subdir: &str,
    clip_key: &str,
    cache: &mut HashMap<String, Arc<RgbaImage>>,
) -> Option<Vec<Arc<RgbaImage>>> {
    let mut paths = Vec::new();
    for idx in 1..=16 {
        let rel = format!("sprites/{subdir}/{clip_key}_{idx:02}.png");
        if assets_root.join(&rel).exists() {
            paths.push(rel);
        } else {
            break;
        }
    }
    if paths.is_empty() {
        return None;
    }
    try_load_clip_from_disk_full(assets_root, &paths, cache).map(|(frames, _, _)| frames)
}

type DecodedDiskClip = (Vec<Arc<RgbaImage>>, Option<f32>, Option<Vec<f32>>);

fn try_load_clip_from_disk_full(
    assets_root: &Path,
    paths: &[String],
    cache: &mut HashMap<String, Arc<RgbaImage>>,
) -> Option<DecodedDiskClip> {
    if paths.is_empty() {
        return None;
    }
    if paths.len() == 1 && paths[0].to_ascii_lowercase().ends_with(".gif") {
        return try_load_gif_clip_full(&assets_root.join(&paths[0]));
    }
    let mut loaded = Vec::with_capacity(paths.len());
    for rel in paths {
        if let Some(existing) = cache.get(rel) {
            loaded.push(existing.clone());
            continue;
        }
        let full_path = assets_root.join(rel);
        if !full_path.exists() {
            return None;
        }
        let img = Arc::new(image::open(&full_path).ok()?.to_rgba8());
        cache.insert(rel.clone(), img.clone());
        loaded.push(img);
    }
    Some((loaded, None, None))
}

/// 解码透明动画 GIF 的完整序列帧，同时保留逐帧真实延迟（秒）与平均帧率。
pub fn try_load_gif_clip_full(full_path: &Path) -> Option<DecodedDiskClip> {
    if !full_path.exists() {
        return None;
    }
    let file = File::open(full_path).ok()?;
    let decoder = GifDecoder::new(BufReader::new(file)).ok()?;
    let frames = decoder.into_frames().collect_frames().ok()?;
    if frames.is_empty() {
        return None;
    }
    let mut total_ms = 0.0f32;
    let mut durations = Vec::with_capacity(frames.len());
    let mut out = Vec::with_capacity(frames.len());
    for frame in frames {
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = if den == 0 || num == 0 {
            120.0
        } else {
            (num as f32 / den as f32).clamp(30.0, 900.0)
        };
        total_ms += delay_ms;
        durations.push(delay_ms / 1000.0);
        out.push(Arc::new(frame.into_buffer()));
    }
    let avg_ms = (total_ms / out.len() as f32).max(30.0);
    let fps = (1000.0 / avg_ms).clamp(2.0, 24.0);
    Some((out, Some(fps), Some(durations)))
}

/// 兼容旧签名：解码透明动画 GIF 并返回帧序列与平均帧率。
pub fn try_load_gif_clip(full_path: &Path) -> Option<(Vec<Arc<RgbaImage>>, Option<f32>)> {
    try_load_gif_clip_full(full_path).map(|(frames, fps, _)| (frames, fps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_idle_paths_share_decoded_frame_and_typing_skips_mirror() {
        let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets");
        let manifest = SpriteManifest::load_or_default(&assets_dir);
        let bank = CharacterSpriteBank::load_or_placeholder(BearKind::Yier, &manifest, &assets_dir)
            .expect("yier bank loads");
        let idle = bank.clip("idle");
        assert!(idle.from_disk);
        assert!(Arc::ptr_eq(&idle.frames_right[0], &idle.frames_right[1]));
        let idle_left = idle.frames_left.as_ref().expect("idle has flipped frames");
        assert!(Arc::ptr_eq(&idle_left[0], &idle_left[1]));
        assert!(bank.clip("type_normal").frames_left.is_none());
        assert!(bank.clip("sleep").frames_left.is_none());
    }

    #[test]
    fn loads_animated_gif_clips_for_yier_bubu_and_duo() {
        let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets");
        let manifest = SpriteManifest::load_or_default(&assets_dir);
        for kind in [BearKind::Yier, BearKind::Bubu] {
            let bank =
                CharacterSpriteBank::load_or_placeholder(kind, &manifest, &assets_dir).unwrap();
            for (clip_key, min_frames) in [("dance", 4usize), ("hot", 4), ("hold", 4)] {
                let clip = bank.clips.get(clip_key).expect("gif clip loaded");
                assert!(clip.from_disk);
                assert!(clip.frames_right.len() >= min_frames);
                assert_eq!(clip.frames_right[0].dimensions(), (256, 256));
                assert!(clip.frames_left.is_some());
            }
        }
        let duo = DuoSpriteBank::load(&manifest, &assets_dir);
        let duo_dance = duo.clips.get("dance").expect("duo dance gif loaded");
        assert!(duo_dance.frames_right.len() >= 4);
        assert_eq!(duo_dance.frames_right[0].dimensions(), (384, 256));
    }

    #[test]
    fn loads_all_character_packs_with_complete_sprites_and_portraits() {
        let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets");
        let required_clips = [
            "idle",
            "walk",
            "drag",
            "happy",
            "angry",
            "sleep",
            "eat",
            "dance",
            "hot",
            "hold",
            "type_normal",
            "type_fast",
            "type_sweat",
        ];
        for pack in PackId::ALL {
            let root = pack_assets_root(&assets_dir, pack);
            let manifest = SpriteManifest::load_or_default(&root);
            let slots: &[BearKind] = if pack.is_solo() {
                &[BearKind::Yier]
            } else {
                &[BearKind::Yier, BearKind::Bubu]
            };
            for &slot in slots {
                let bank =
                    CharacterSpriteBank::load_for_pack(pack, slot, &manifest, &root).unwrap();
                for key in required_clips {
                    let clip = bank
                        .clips
                        .get(key)
                        .unwrap_or_else(|| panic!("{pack:?}/{slot:?} missing clip {key}"));
                    assert!(clip.from_disk, "{pack:?}/{slot:?} clip {key} fell back to placeholder");
                    assert_eq!(clip.frames_right[0].dimensions(), (256, 256));
                }
                let portrait = root
                    .join("portraits")
                    .join(format!("{}.png", pack.slot_id(slot)));
                assert!(portrait.exists(), "missing portrait {}", portrait.display());
            }
            if !pack.is_solo() {
                let duo = DuoSpriteBank::load(&manifest, &root);
                for key in ["hug", "snack", "dance"] {
                    let clip = duo
                        .clips
                        .get(key)
                        .unwrap_or_else(|| panic!("{pack:?} missing duo clip {key}"));
                    assert_eq!(clip.frames_right[0].dimensions(), (384, 256));
                }
            }
        }
    }
}
