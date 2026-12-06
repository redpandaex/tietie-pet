//! 将 `tietie-assets` 的 RGBA 序列帧与伴生面板大头贴预转换为 GPUI `Arc<RenderImage>` 缓存。
//!
//! 帧纹理在启动时一次性转换（RGBA -> BGRA）并驻留，60fps 播放与切帧零拷贝、零重新上传。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use gpui::RenderImage;
use image::Frame;
use smallvec::smallvec;
use tietie_assets::{CharacterSpriteBank, DuoSpriteBank, SpriteManifest, rgba_to_bgra};
use tietie_core::{BearKind, DuoSceneKind, Facing};

#[derive(Clone)]
pub struct CachedClip {
    pub fps: f32,
    pub looping: bool,
    pub frames_right: Vec<Arc<RenderImage>>,
    pub frames_left: Vec<Arc<RenderImage>>,
    pub from_disk: bool,
}

impl CachedClip {
    pub fn frame(&self, index: usize, facing: Facing) -> Arc<RenderImage> {
        let frames = match facing {
            Facing::Right => &self.frames_right,
            Facing::Left => &self.frames_left,
        };
        let safe_idx = index % frames.len().max(1);
        frames[safe_idx].clone()
    }

    pub fn len(&self) -> usize {
        self.frames_right.len()
    }
}

#[derive(Clone)]
pub struct SpriteCache {
    banks: HashMap<BearKind, HashMap<String, CachedClip>>,
    duo_clips: HashMap<DuoSceneKind, CachedClip>,
    duo_typing_clips: HashMap<String, CachedClip>,
    portraits: HashMap<BearKind, Arc<RenderImage>>,
    app_icon: Option<Arc<RenderImage>>,
}

impl SpriteCache {
    pub fn load(assets_root: &Path) -> Result<Self> {
        let manifest = SpriteManifest::load_or_default(assets_root);
        let mut banks = HashMap::new();
        let mut portraits = HashMap::new();

        for kind in [BearKind::Yier, BearKind::Bubu] {
            let raw_bank = CharacterSpriteBank::load_or_placeholder(kind, &manifest, assets_root)?;
            let mut clips = HashMap::new();
            for (key, loaded) in raw_bank.clips {
                clips.insert(key, convert_loaded_clip(loaded));
            }

            let portrait_path = assets_root
                .join("portraits")
                .join(format!("{}.png", kind.id()));
            let portrait_img = image::open(&portrait_path)
                .ok()
                .map(|img| rgba_image_to_render(img.to_rgba8()))
                .unwrap_or_else(|| {
                    clips
                        .get("idle")
                        .expect("idle clip always exists")
                        .frame(0, Facing::Right)
                });
            portraits.insert(kind, portrait_img);
            banks.insert(kind, clips);
        }

        let raw_duo = DuoSpriteBank::load(&manifest, assets_root);
        let mut duo_clips = HashMap::new();
        for scene in [DuoSceneKind::Hug, DuoSceneKind::SnackShare] {
            if let Some(loaded) = raw_duo.clips.get(scene.clip_key()).cloned() {
                duo_clips.insert(scene, convert_loaded_clip(loaded));
            }
        }
        let mut duo_typing_clips = HashMap::new();
        for key in ["type_normal", "type_sweat"] {
            if let Some(loaded) = raw_duo.clips.get(key).cloned() {
                duo_typing_clips.insert(key.to_string(), convert_loaded_clip(loaded));
            }
        }

        let app_icon = image::open(assets_root.join("icon.png"))
            .ok()
            .map(|img| rgba_image_to_render(img.to_rgba8()));

        Ok(Self {
            banks,
            duo_clips,
            duo_typing_clips,
            portraits,
            app_icon,
        })
    }

    pub fn clip(&self, kind: BearKind, clip_key: &str) -> &CachedClip {
        let bank = self.banks.get(&kind).expect("bear sprite bank initialized");
        bank.get(clip_key)
            .or_else(|| bank.get("idle"))
            .expect("idle clip always exists")
    }

    pub fn duo_clip(&self, scene: DuoSceneKind) -> Option<&CachedClip> {
        self.duo_clips.get(&scene)
    }

    pub fn duo_typing_clip(&self, key: &str) -> Option<&CachedClip> {
        self.duo_typing_clips
            .get(key)
            .or_else(|| self.duo_typing_clips.get("type_normal"))
    }

    pub fn portrait(&self, kind: BearKind) -> Arc<RenderImage> {
        self.portraits
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| self.clip(kind, "idle").frame(0, Facing::Right))
    }

    pub fn app_icon(&self) -> Option<Arc<RenderImage>> {
        self.app_icon.clone()
    }

    pub fn using_disk_sprites(&self, kind: BearKind) -> bool {
        self.clip(kind, "idle").from_disk
    }
}

fn convert_loaded_clip(loaded: tietie_assets::LoadedClip) -> CachedClip {
    let frames_right = loaded
        .frames_right
        .into_iter()
        .map(rgba_image_to_render)
        .collect();
    let frames_left = loaded
        .frames_left
        .into_iter()
        .map(rgba_image_to_render)
        .collect();
    CachedClip {
        fps: loaded.fps,
        looping: loaded.looping,
        frames_right,
        frames_left,
        from_disk: loaded.from_disk,
    }
}

fn rgba_image_to_render(img: image::RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba_to_bgra(img))]))
}
