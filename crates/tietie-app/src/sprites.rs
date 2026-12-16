//! 将 `tietie-assets` 的 RGBA 序列帧与伴生面板大头贴预转换为 GPUI `Arc<RenderImage>` 缓存。
//!
//! 帧纹理在启动时一次性转换（RGBA -> BGRA）并驻留，60fps 播放与切帧零拷贝、零重新上传。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use gpui_kit::RenderImage;
use image::Frame;
use smallvec::smallvec;
use tietie_assets::{
    CharacterSpriteBank, DuoSpriteBank, SpriteManifest, pack_assets_root, rgba_to_bgra,
};
use tietie_core::{BearKind, DuoSceneKind, Facing, PackId, SnackKind};

#[derive(Clone)]
pub struct CachedClip {
    pub fps: f32,
    pub looping: bool,
    pub frame_durations: Option<Vec<f32>>,
    pub frames_right: Vec<Arc<RenderImage>>,
    pub frames_left: Option<Vec<Arc<RenderImage>>>,
}

impl CachedClip {
    pub fn frame(&self, index: usize, facing: Facing) -> Arc<RenderImage> {
        let frames = match facing {
            Facing::Right => &self.frames_right,
            Facing::Left => self.frames_left.as_deref().unwrap_or(&self.frames_right),
        };
        let safe_idx = index % frames.len().max(1);
        frames[safe_idx].clone()
    }

    /// 根据当前经过秒数返回对应帧（保留 GIF 逐帧真实延迟）。
    pub fn frame_at_time(&self, elapsed_secs: f32, facing: Facing) -> Arc<RenderImage> {
        let idx = self.index_at_time(elapsed_secs);
        self.frame(idx, facing)
    }

    pub fn index_at_time(&self, elapsed_secs: f32) -> usize {
        let count = self.frames_right.len();
        if count <= 1 {
            return 0;
        }
        let elapsed = elapsed_secs.max(0.0);
        if let Some(durations) = &self.frame_durations {
            let total: f32 = durations.iter().map(|d| d.max(0.02)).sum();
            if total > 0.0 {
                let t = if self.looping {
                    elapsed % total
                } else {
                    elapsed.min(total)
                };
                let mut accum = 0.0f32;
                for (i, d) in durations.iter().enumerate() {
                    accum += d.max(0.02);
                    if t < accum {
                        return i.min(count - 1);
                    }
                }
                return count - 1;
            }
        }
        let step = (elapsed * self.fps.max(0.1)).floor() as usize;
        if self.looping {
            step % count
        } else {
            step.min(count - 1)
        }
    }

    pub fn len(&self) -> usize {
        self.frames_right.len()
    }
}

#[derive(Clone)]
pub struct SpriteCache {
    pub pack: PackId,
    banks: HashMap<BearKind, HashMap<String, CachedClip>>,
    duo_clips: HashMap<DuoSceneKind, CachedClip>,
    portraits: HashMap<BearKind, Arc<RenderImage>>,
    snacks: [Arc<RenderImage>; 3],
    pub play: Arc<PlayArt>,
    app_icon: Option<Arc<RenderImage>>,
}

impl SpriteCache {
    pub fn load_for_pack(assets_root: &Path, pack: PackId) -> Result<Self> {
        let pack_root = pack_assets_root(assets_root, pack);
        let manifest = SpriteManifest::load_or_default(&pack_root);
        let mut banks = HashMap::new();
        let mut portraits = HashMap::new();

        let slots: &[BearKind] = if pack.is_solo() {
            &[BearKind::Yier]
        } else {
            &[BearKind::Yier, BearKind::Bubu]
        };

        for &kind in slots {
            let raw_bank = CharacterSpriteBank::load_for_pack(pack, kind, &manifest, &pack_root)?;
            let mut clips = HashMap::new();
            for (key, loaded) in raw_bank.clips {
                clips.insert(key, convert_loaded_clip(loaded));
            }

            let slot_id = pack.slot_id(kind);
            let portrait_path = pack_root.join("portraits").join(format!("{slot_id}.png"));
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

        let mut duo_clips = HashMap::new();
        if !pack.is_solo() {
            let mut raw_duo = DuoSpriteBank::load(&manifest, &pack_root);
            for scene in [DuoSceneKind::Hug, DuoSceneKind::SnackShare, DuoSceneKind::Dance] {
                if let Some(loaded) = raw_duo.clips.remove(scene.clip_key()) {
                    duo_clips.insert(scene, convert_loaded_clip(loaded));
                }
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
            pack,
            banks,
            duo_clips,
            portraits,
            snacks,
            play: Arc::new(PlayArt::load()?),
            app_icon,
        })
    }

    pub fn has_custom_phone_art(&self) -> bool {
        self.pack.has_custom_phone_art()
    }

    pub fn clip(&self, kind: BearKind, clip_key: &str) -> &CachedClip {
        let bank = self
            .banks
            .get(&kind)
            .or_else(|| self.banks.get(&BearKind::Yier))
            .expect("sprite bank initialized");
        bank.get(clip_key)
            .or_else(|| bank.get("idle"))
            .expect("idle clip always exists")
    }

    pub fn try_clip(&self, kind: BearKind, clip_key: &str) -> Option<&CachedClip> {
        self.banks
            .get(&kind)
            .or_else(|| self.banks.get(&BearKind::Yier))?
            .get(clip_key)
    }

    pub fn duo_clip(&self, scene: DuoSceneKind) -> Option<&CachedClip> {
        self.duo_clips.get(&scene)
    }

    pub fn portrait(&self, kind: BearKind) -> Arc<RenderImage> {
        self.portraits
            .get(&kind)
            .or_else(|| self.portraits.get(&BearKind::Yier))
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
    /// 静态木床框与床脚（不随呼吸形变）。
    pub base: Arc<RenderImage>,
    /// 柔软被面与底沿描边（随盖被与呼吸轻柔起伏）。
    pub blanket: Arc<RenderImage>,
}

impl PlayArt {
    fn load() -> Result<Self> {
        // 以头顶和桌沿为锚点对齐图集，两列的中心间距略小于半个画布。
        let duo = image::load_from_memory(include_bytes!("../../../assets/sprites/duo/phone.png"))?;
        let watching = duo.crop_imm(31, 17, 328, 220).into_rgba8();
        // 共享第一帧的头部与眼睛位置避免头抖；从下排裁贴手部、惊讶 o 嘴与汗滴。
        let tucked = |x: u32, sweat: bool| {
            let mut frame = watching.clone();
            let mut layer = |src_left: u32, src_top: u32, dst_left: u32, dst_top: u32, w, h| {
                let part = duo.crop_imm(x + src_left, 274 + src_top - 3, w, h).into_rgba8();
                image::imageops::replace(&mut frame, &part, dst_left.into(), dst_top.into());
            };
            layer(0, 164, 0, 164, 328, 56);
            layer(98, 154, 98, 154, 129, 10);
            // 还原双熊下排原画里的惊讶 o 嘴，垂直对齐到第一帧眼睛下方，避开双眼与腮红。
            layer(96, 116, 96, 122, 30, 23);
            layer(209, 117, 209, 123, 30, 23);
            if sweat {
                layer(276, 64, 276, 64, 24, 32);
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
            base: rgba_image_to_render(beds.crop_imm(x + 4, 417 + 123, 312, 39).into_rgba8()),
            blanket: rgba_image_to_render(beds.crop_imm(x + 4, 417, 312, 126).into_rgba8()),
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

fn convert_frame_list(frames: Vec<Arc<image::RgbaImage>>) -> Vec<Arc<RenderImage>> {
    let mut cache: HashMap<usize, Arc<RenderImage>> = HashMap::with_capacity(frames.len());
    frames
        .into_iter()
        .map(|frame| {
            let ptr = Arc::as_ptr(&frame) as usize;
            cache
                .entry(ptr)
                .or_insert_with(|| rgba_image_to_render((*frame).clone()))
                .clone()
        })
        .collect()
}

fn convert_loaded_clip(loaded: tietie_assets::LoadedClip) -> CachedClip {
    let frames_right = convert_frame_list(loaded.frames_right);
    let frames_left = loaded.frames_left.map(convert_frame_list);
    CachedClip {
        fps: loaded.fps,
        looping: loaded.looping,
        frame_durations: loaded.frame_durations,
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
    fn hiding_the_phone_keeps_eyes_registered_and_shows_surprised_mouths() {
        let frames = PlayArt::load().unwrap().shared_phone;
        let watching = frames.watching.as_bytes(0).unwrap();
        let stride = 328 * 4;
        for pose in [frames.lowering.as_ref().unwrap(), &frames.surprised] {
            let pixels = pose.as_bytes(0).unwrap();
            // 眼睛与额头轮廓与第一帧逐像素对齐，避免切帧头抖。
            assert_eq!(
                &pixels[100 * stride..120 * stride],
                &watching[100 * stride..120 * stride]
            );
            // 惊讶 o 嘴与手部动作均已生效。
            assert_ne!(
                &pixels[126 * stride..140 * stride],
                &watching[126 * stride..140 * stride]
            );
            assert_ne!(&pixels[174 * stride..], &watching[174 * stride..]);
        }
    }
}
