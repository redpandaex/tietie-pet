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
use tietie_core::{BearKind, BreakPose, DuoSceneKind, Facing, SnackKind};

#[derive(Clone)]
pub struct CachedClip {
    pub fps: f32,
    pub looping: bool,
    pub frames_right: Vec<Arc<RenderImage>>,
    pub frames_left: Vec<Arc<RenderImage>>,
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
    portraits: HashMap<BearKind, Arc<RenderImage>>,
    snacks: [Arc<RenderImage>; 3],
    pub play: Arc<PlayArt>,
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

        // 菜单、陪伴面板和键盘边的点心共用三格透明图集。
        let sheet = image::load_from_memory(include_bytes!("../../../assets/icons/snacks.png"))?;
        let tile = sheet.width() / 3;
        let snacks = std::array::from_fn(|i| {
            rgba_image_to_render(
                sheet
                    .crop_imm(i as u32 * tile, 0, tile, sheet.height())
                    .into_rgba8(),
            )
        });
        let app_icon = image::open(assets_root.join("icon.png"))
            .ok()
            .map(|img| rgba_image_to_render(img.to_rgba8()));

        Ok(Self {
            banks,
            duo_clips,
            portraits,
            snacks,
            play: Arc::new(PlayArt::load()?),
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

    pub fn portrait(&self, kind: BearKind) -> Arc<RenderImage> {
        self.portraits
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| self.clip(kind, "idle").frame(0, Facing::Right))
    }

    pub fn app_icon(&self) -> Option<Arc<RenderImage>> {
        self.app_icon.clone()
    }

    pub fn snack(&self, snack: SnackKind) -> Arc<RenderImage> {
        let index = match snack {
            SnackKind::MilkTea => 0,
            SnackKind::StrawberryCake => 1,
            SnackKind::Watermelon => 2,
        };
        self.snacks[index].clone()
    }
}

pub struct PlayArt {
    yier: [Arc<RenderImage>; 4],
    bubu: [Arc<RenderImage>; 4],
    pub phone_together: Arc<RenderImage>,
    pub peek: Arc<RenderImage>,
    pub point_left: Arc<RenderImage>,
    pub point_right: Arc<RenderImage>,
}

impl PlayArt {
    fn load() -> Result<Self> {
        let duo = image::load_from_memory(include_bytes!("../../../assets/sprites/duo/play.png"))?;
        let pointing = duo.crop_imm(75, 358, 192, 238).into_rgba8();
        Ok(Self {
            yier: Self::poses(include_bytes!("../../../assets/sprites/yier/breaks.png"))?,
            bubu: Self::poses(include_bytes!("../../../assets/sprites/bubu/breaks.png"))?,
            phone_together: rgba_image_to_render(duo.crop_imm(120, 30, 384, 234).into_rgba8()),
            peek: rgba_image_to_render(duo.crop_imm(350, 392, 207, 184).into_rgba8()),
            point_left: rgba_image_to_render(tietie_assets::flip_horizontal(&pointing)),
            point_right: rgba_image_to_render(pointing),
        })
    }

    fn poses(bytes: &[u8]) -> Result<[Arc<RenderImage>; 4]> {
        let sheet = image::load_from_memory(bytes)?;
        // 两张 2×2 图集的姿势和基线一致，按各自轮廓保留纸团和枕头的下沿。
        Ok([
            (31, 31, 195, 198),
            (275, 31, 190, 198),
            (30, 275, 195, 218),
            (275, 275, 190, 216),
        ]
        .map(|(x, y, w, h)| rgba_image_to_render(sheet.crop_imm(x, y, w, h).into_rgba8())))
    }

    pub fn pose(&self, kind: BearKind, pose: BreakPose) -> Arc<RenderImage> {
        let frames = match kind {
            BearKind::Yier => &self.yier,
            BearKind::Bubu => &self.bubu,
        };
        let index = match pose {
            BreakPose::Phone => 0,
            BreakPose::Caught => 1,
            BreakPose::Paper => 2,
            BreakPose::Yawn => 3,
        };
        frames[index].clone()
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
    }
}

fn rgba_image_to_render(img: image::RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(smallvec![Frame::new(rgba_to_bgra(img))]))
}
