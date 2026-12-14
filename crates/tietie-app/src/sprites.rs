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
use tietie_core::{BearKind, DuoSceneKind, Facing, SnackKind};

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

        let mut raw_duo = DuoSpriteBank::load(&manifest, assets_root);
        let mut duo_clips = HashMap::new();
        for scene in [DuoSceneKind::Hug, DuoSceneKind::SnackShare] {
            if let Some(loaded) = raw_duo.clips.remove(scene.clip_key()) {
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

/// 手机与握住它的爪子在同一帧，避免手势切换时手机悬空。
pub struct PhoneFrames {
    pub watching: Arc<RenderImage>,
    pub laughing: Arc<RenderImage>,
    pub lowering: Option<Arc<RenderImage>>,
    pub surprised: Arc<RenderImage>,
}

pub struct PlayArt {
    pub shared_phone: PhoneFrames,
    pub yier_phone: PhoneFrames,
    pub bubu_phone: PhoneFrames,
    pub paper: Arc<RenderImage>,
    pub pillow_pink: Arc<RenderImage>,
    pub pillow_blue: Arc<RenderImage>,
    pub strawberry_bed: Bed,
    pub moon_bed: Bed,
}

pub struct Bed {
    pub headboard: Arc<RenderImage>,
    pub blanket: Arc<RenderImage>,
}

impl PlayArt {
    fn load() -> Result<Self> {
        // 以头顶和桌沿为锚点对齐图集，两列的中心间距略小于半个画布。
        let duo = image::load_from_memory(include_bytes!("../../../assets/sprites/duo/phone.png"))?;
        let watching = duo.crop_imm(31, 17, 328, 220).into_rgba8();
        // 共享第一帧的头部。下排原画的下巴相对上排高 3px，
        // 手机顶边又比两侧腮红高 10px，只在两张脸之间提前切到手部图层。
        let tucked = |x: u32, sweat: bool| {
            let mut frame = watching.clone();
            let mut layer = |left: u32, top: u32, w, h| {
                let part = duo.crop_imm(x + left, 274 + top - 3, w, h).into_rgba8();
                image::imageops::replace(&mut frame, &part, left.into(), top.into());
            };
            layer(0, 164, 328, 56);
            layer(98, 154, 129, 10);
            if sweat {
                layer(276, 64, 24, 32);
            }
            rgba_image_to_render(frame)
        };
        let solo =
            image::load_from_memory(include_bytes!("../../../assets/sprites/phone-solo.png"))?;
        let single = |y| {
            let frame = |x| rgba_image_to_render(solo.crop_imm(x, y, 208, 229).into_rgba8());
            PhoneFrames {
                watching: frame(24),
                laughing: frame(276),
                lowering: None,
                surprised: frame(528),
            }
        };
        let props =
            image::load_from_memory(include_bytes!("../../../assets/icons/play-props.png"))?;
        let sprite = |x, y, width, height| {
            rgba_image_to_render(props.crop_imm(x, y, width, height).into_rgba8())
        };
        let beds = image::load_from_memory(include_bytes!("../../../assets/icons/beds.png"))?;
        let bed = |x: u32| Bed {
            headboard: rgba_image_to_render(beds.crop_imm(x + 20, 102, 280, 166).into_rgba8()),
            blanket: rgba_image_to_render(beds.crop_imm(x + 4, 417, 312, 162).into_rgba8()),
        };
        Ok(Self {
            shared_phone: PhoneFrames {
                lowering: Some(tucked(31, false)),
                surprised: tucked(402, true),
                watching: rgba_image_to_render(watching),
                laughing: rgba_image_to_render(duo.crop_imm(402, 17, 328, 220).into_rgba8()),
            },
            yier_phone: single(12),
            bubu_phone: single(266),
            paper: sprite(216, 46, 131, 125),
            pillow_pink: sprite(25, 239, 151, 103),
            pillow_blue: sprite(202, 239, 156, 103),
            strawberry_bed: bed(0),
            moon_bed: bed(320),
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiding_the_phone_keeps_both_faces_registered() {
        let frames = PlayArt::load().unwrap().shared_phone;
        let watching = frames.watching.as_bytes(0).unwrap();
        let stride = 328 * 4;
        for pose in [frames.lowering.as_ref().unwrap(), &frames.surprised] {
            let pixels = pose.as_bytes(0).unwrap();
            // 两只熊的眼睛、嘴和脸颊与第一帧逐像素一致，布布的汗滴在这一区域上方。
            assert_eq!(
                &pixels[100 * stride..154 * stride],
                &watching[100 * stride..154 * stride]
            );
            assert_ne!(&pixels[174 * stride..], &watching[174 * stride..]);
        }
    }
}
