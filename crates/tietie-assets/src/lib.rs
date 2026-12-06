pub mod manifest;
pub mod placeholder;
pub mod player;

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use image::RgbaImage;
use tietie_core::BearKind;

pub use manifest::{CharacterManifest, ClipSpec, DuoManifest, SpriteManifest};
pub use placeholder::{flip_horizontal, generate_tray_icon_rgba, rgba_to_bgra};
pub use player::FramePlayer;

/// 优先从 `assets/icon.png` 加载并高质量缩放为托盘尺寸 RGBA；缺失时回退到程序化图标。
pub fn load_tray_icon_rgba(assets_root: &Path, size: u32) -> Vec<u8> {
    let icon_path = assets_root.join("icon.png");
    if let Ok(img) = image::open(&icon_path) {
        let resized = img
            .to_rgba8();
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

/// 一段可直接播放的精灵帧序列（已统一成 RGBA，方便转换为 GPUI BGRA RenderImage）。
#[derive(Debug, Clone)]
pub struct LoadedClip {
    pub fps: f32,
    pub looping: bool,
    pub frames_right: Vec<RgbaImage>,
    pub frames_left: Vec<RgbaImage>,
    pub from_disk: bool,
}

/// 单个角色的完整动作帧集合。
#[derive(Debug, Clone)]
pub struct CharacterSpriteBank {
    pub kind: BearKind,
    pub clips: HashMap<String, LoadedClip>,
}

impl CharacterSpriteBank {
    /// 优先从 `assets_root` 读取 `sprites.toml` 指定的 PNG 帧；缺失时自动回退到程序化占位精灵。
    pub fn load_or_placeholder(
        kind: BearKind,
        manifest: &SpriteManifest,
        assets_root: &Path,
    ) -> Result<Self> {
        let mut clips = HashMap::new();
        let char_spec = manifest.characters.get(kind.id());

        let clip_keys = ["idle", "walk", "drag", "happy", "angry", "sleep", "eat"];
        for key in clip_keys {
            let spec = char_spec.and_then(|c| c.clips.get(key));
            let fps = spec.map(|s| s.fps).unwrap_or(5.0);
            let looping = spec.map(|s| s.looping).unwrap_or(true);

            let disk_frames = spec.and_then(|s| try_load_clip_from_disk(assets_root, &s.frames));
            let (frames_right, from_disk) = match disk_frames {
                Some(frames) => (frames, true),
                None => (placeholder::generate_clip_frames(kind, key), false),
            };

            let frames_left = frames_right.iter().map(flip_horizontal).collect();
            clips.insert(
                key.to_string(),
                LoadedClip {
                    fps,
                    looping,
                    frames_right,
                    frames_left,
                    from_disk,
                },
            );
        }

        // 加载 manifest 中额外的扩展动作帧（如打字模式 type_normal / type_fast / type_sweat）
        if let Some(cs) = char_spec {
            for (key, spec) in &cs.clips {
                if clips.contains_key(key) {
                    continue;
                }
                if let Some(frames_right) = try_load_clip_from_disk(assets_root, &spec.frames) {
                    let frames_left = frames_right.iter().map(flip_horizontal).collect();
                    clips.insert(
                        key.clone(),
                        LoadedClip {
                            fps: spec.fps,
                            looping: spec.looping,
                            frames_right,
                            frames_left,
                            from_disk: true,
                        },
                    );
                }
            }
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

/// 双熊合体贴贴动作帧集合（`duo/hug` 与 `duo/snack`）。
#[derive(Debug, Clone, Default)]
pub struct DuoSpriteBank {
    pub clips: HashMap<String, LoadedClip>,
}

impl DuoSpriteBank {
    pub fn load(manifest: &SpriteManifest, assets_root: &Path) -> Self {
        let mut clips = HashMap::new();
        if let Some(duo) = &manifest.duo {
            for (key, spec) in &duo.clips {
                if let Some(frames_right) = try_load_clip_from_disk(assets_root, &spec.frames) {
                    let frames_left = frames_right.iter().map(flip_horizontal).collect();
                    clips.insert(
                        key.clone(),
                        LoadedClip {
                            fps: spec.fps,
                            looping: spec.looping,
                            frames_right,
                            frames_left,
                            from_disk: true,
                        },
                    );
                }
            }
        }
        Self { clips }
    }
}

fn try_load_clip_from_disk(assets_root: &Path, paths: &[String]) -> Option<Vec<RgbaImage>> {
    if paths.is_empty() {
        return None;
    }
    let mut loaded = Vec::with_capacity(paths.len());
    for rel in paths {
        let full_path = assets_root.join(rel);
        if !full_path.exists() {
            return None;
        }
        let img = image::open(&full_path).ok()?.to_rgba8();
        loaded.push(img);
    }
    Some(loaded)
}
