use serde::{Deserialize, Serialize};

use crate::TypingMode;

/// 角色身份槽位：主宠槽位（默认一二）或搭档槽位（默认布布）。
///
/// 内部保留 `Yier` / `Bubu` 两个稳定槽位键以兼容既有物理、双人键盘与存档；
/// 实际显示名称、立绘、配色与台词由当前激活的 [`PackId`] 角色包决定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearKind {
    /// 槽位 A：默认一二（或当前角色包主宠 / 单宠主角）。
    Yier,
    /// 槽位 B：默认布布（双宠角色包搭档；单宠包不启用）。
    Bubu,
}

/// 可切换的桌宠形象角色包（支持双宠组合包与单宠独立包）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackId {
    /// 默认经典双熊：一二 & 布布
    #[default]
    YierBubu,
    /// 水豚情侣搭档：噜噜 & 噜妹
    LuluLumei,
    /// 单宠独立形象：奶龙
    Nailong,
    /// 极简手绘双犬：线条小狗（小白 & 小金毛）
    Maltese,
}

impl PackId {
    pub const ALL: [Self; 4] = [
        Self::YierBubu,
        Self::LuluLumei,
        Self::Nailong,
        Self::Maltese,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::YierBubu => "yier_bubu",
            Self::LuluLumei => "lulu_lumei",
            Self::Nailong => "nailong",
            Self::Maltese => "maltese",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::YierBubu => "一二 & 布布",
            Self::LuluLumei => "噜噜 & 噜妹",
            Self::Nailong => "奶龙",
            Self::Maltese => "线条小狗",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::YierBubu => "一二布布",
            Self::LuluLumei => "噜噜噜妹",
            Self::Nailong => "奶龙",
            Self::Maltese => "线条小狗",
        }
    }

    /// 是否为单宠包（单宠包自动隐藏双宠合体、双人共用键盘与捉迷藏搭档）。
    pub const fn is_solo(self) -> bool {
        matches!(self, Self::Nailong)
    }

    pub const fn slot_id(self, slot: BearKind) -> &'static str {
        match (self, slot) {
            (Self::YierBubu, BearKind::Yier) => "yier",
            (Self::YierBubu, BearKind::Bubu) => "bubu",
            (Self::LuluLumei, BearKind::Yier) => "lulu",
            (Self::LuluLumei, BearKind::Bubu) => "lumei",
            (Self::Nailong, _) => "nailong",
            (Self::Maltese, BearKind::Yier) => "xiaobai",
            (Self::Maltese, BearKind::Bubu) => "jinmao",
        }
    }

    pub const fn slot_name(self, slot: BearKind) -> &'static str {
        match (self, slot) {
            (Self::YierBubu, BearKind::Yier) => "一二",
            (Self::YierBubu, BearKind::Bubu) => "布布",
            (Self::LuluLumei, BearKind::Yier) => "噜噜",
            (Self::LuluLumei, BearKind::Bubu) => "噜妹",
            (Self::Nailong, _) => "奶龙",
            (Self::Maltese, BearKind::Yier) => "小白",
            (Self::Maltese, BearKind::Bubu) => "小金毛",
        }
    }

    pub const fn display_mode_title(self, mode: DisplayMode) -> &'static str {
        if self.is_solo() {
            return self.title();
        }
        match (self, mode) {
            (Self::YierBubu, DisplayMode::Dual) => "一二和布布",
            (Self::LuluLumei, DisplayMode::Dual) => "噜噜和噜妹",
            (Self::Maltese, DisplayMode::Dual) => "小白和小金毛",
            (_, DisplayMode::YierOnly) => self.slot_name(BearKind::Yier),
            (_, DisplayMode::BubuOnly) => self.slot_name(BearKind::Bubu),
            (Self::Nailong, DisplayMode::Dual) => "奶龙",
        }
    }

    pub const fn mode_label(self, mode: DisplayMode) -> &'static str {
        match (self, mode) {
            (Self::Nailong, _) => "单宠陪伴",
            (Self::YierBubu, DisplayMode::Dual) => "双熊同屏",
            (Self::LuluLumei, DisplayMode::Dual) => "噜噜噜妹同屏",
            (Self::Maltese, DisplayMode::Dual) => "双犬同屏",
            (Self::YierBubu, DisplayMode::YierOnly) => "只要一二",
            (Self::YierBubu, DisplayMode::BubuOnly) => "只要布布",
            (Self::LuluLumei, DisplayMode::YierOnly) => "只要噜噜",
            (Self::LuluLumei, DisplayMode::BubuOnly) => "只要噜妹",
            (Self::Maltese, DisplayMode::YierOnly) => "只要小白",
            (Self::Maltese, DisplayMode::BubuOnly) => "只要小金毛",
        }
    }

    pub const fn mode_short_label(self, mode: DisplayMode) -> &'static str {
        match mode {
            DisplayMode::Dual => "双宠",
            DisplayMode::YierOnly => self.slot_name(BearKind::Yier),
            DisplayMode::BubuOnly => self.slot_name(BearKind::Bubu),
        }
    }

    pub const fn effective_display_mode(self, requested: DisplayMode) -> DisplayMode {
        if self.is_solo() {
            DisplayMode::YierOnly
        } else {
            requested
        }
    }

    pub const fn effective_typing_mode(self, requested: TypingMode) -> TypingMode {
        if self.is_solo() && matches!(requested, TypingMode::DuoShared) {
            TypingMode::Solo
        } else {
            requested
        }
    }

    pub const fn shows(self, mode: DisplayMode, slot: BearKind) -> bool {
        self.effective_display_mode(mode).shows(slot)
    }

    /// 是否带有角色专属的「偷看手机」烘焙插画；非默认角色包走通用动画，避免错画成一二布布。
    pub const fn has_custom_phone_art(self) -> bool {
        matches!(self, Self::YierBubu)
    }

    /// 气泡配色 `(paper_bg, paper_bg_frost, paper_border, music_note_color)`。
    pub const fn bubble_palette(self, slot: BearKind) -> (u32, u32, u32, u32) {
        match (self, slot) {
            (Self::YierBubu, BearKind::Yier) => (0xFFF5E9, 0xFFF5E9F2, 0xD5AF96, 0xE66D8A),
            (Self::YierBubu, BearKind::Bubu) => (0xF4E6D6, 0xF4E6D6F2, 0xCBAE93, 0xD98245),
            (Self::LuluLumei, BearKind::Yier) => (0xFFF4E0, 0xFFF4E0F2, 0xE3A957, 0xE8822A),
            (Self::LuluLumei, BearKind::Bubu) => (0xFFEEF2, 0xFFEEF2F2, 0xE2A4B6, 0xE0638C),
            (Self::Nailong, _) => (0xFFF9DD, 0xFFF9DDF2, 0xDFBF58, 0xE5961B),
            (Self::Maltese, BearKind::Yier) => (0xFFFFFF, 0xFFFFFFF2, 0xC6BEB6, 0x5E636B),
            (Self::Maltese, BearKind::Bubu) => (0xFAF0E2, 0xFAF0E2F2, 0xCFAF86, 0xD48A45),
        }
    }

    pub const fn avatar_tile_bg(self, slot: BearKind) -> u32 {
        match (self, slot) {
            (Self::YierBubu, BearKind::Yier) => 0xF9DED3,
            (Self::YierBubu, BearKind::Bubu) => 0xEEDACA,
            (Self::LuluLumei, BearKind::Yier) => 0xFDE7C4,
            (Self::LuluLumei, BearKind::Bubu) => 0xFCE0E8,
            (Self::Nailong, _) => 0xFDF0BE,
            (Self::Maltese, BearKind::Yier) => 0xF5F2EE,
            (Self::Maltese, BearKind::Bubu) => 0xF4E5CE,
        }
    }

    pub const fn duo_bubble_text(self, scene: DuoSceneKind) -> &'static str {
        match (self, scene) {
            (Self::YierBubu, DuoSceneKind::Hug) => "一二布布贴贴抱抱~",
            (Self::YierBubu, DuoSceneKind::SnackShare) => "草莓蛋糕一人一半~",
            (Self::YierBubu, DuoSceneKind::Dance) => "♪ 跟着节拍一起摇摆！",
            (Self::LuluLumei, DuoSceneKind::Hug) => "噜噜噜妹贴贴抱抱~",
            (Self::LuluLumei, DuoSceneKind::SnackShare) => "和小草莓蛋糕一起佛系干饭~",
            (Self::LuluLumei, DuoSceneKind::Dance) => "♪ 橘子不掉！一起摇摆~",
            (Self::Maltese, DuoSceneKind::Hug) => "小白小金毛贴贴蹭蹭~",
            (Self::Maltese, DuoSceneKind::SnackShare) => "好朋友分着吃更香汪~",
            (Self::Maltese, DuoSceneKind::Dance) => "♪ 摇尾巴踩点蹦迪！",
            (Self::Nailong, DuoSceneKind::Hug) => "奶龙开心贴贴~",
            (Self::Nailong, DuoSceneKind::SnackShare) => "草莓蛋糕全是我的哈哈！",
            (Self::Nailong, DuoSceneKind::Dance) => "♪ 我是奶龙，跟着节拍抖起来！",
        }
    }

    pub const fn snack_reaction_line(self, snack: SnackKind, slot: BearKind) -> &'static str {
        match (self, snack, slot) {
            (Self::YierBubu, _, _) => snack.reaction_line(slot),
            (Self::LuluLumei, SnackKind::MilkTea, BearKind::Yier) => "吨吨吨，情绪稳定喝奶茶~",
            (Self::LuluLumei, SnackKind::MilkTea, BearKind::Bubu) => "噜妹也想喝一口珍珠~",
            (Self::LuluLumei, SnackKind::StrawberryCake, BearKind::Yier) => "草莓蛋糕分噜妹大块！",
            (Self::LuluLumei, SnackKind::StrawberryCake, BearKind::Bubu) => "草莓裙配草莓蛋糕最搭啦~",
            (Self::LuluLumei, SnackKind::Watermelon, BearKind::Yier) => "头顶橘子嘴吃西瓜，真惬意~",
            (Self::LuluLumei, SnackKind::Watermelon, BearKind::Bubu) => "冰冰甜甜好清爽呀~",
            (Self::Nailong, SnackKind::MilkTea, _) => "我是奶龙！再来一大杯奶茶！",
            (Self::Nailong, SnackKind::StrawberryCake, _) => "哇塞草莓蛋糕，肚皮鼓起来啦！",
            (Self::Nailong, SnackKind::Watermelon, _) => "咔嚓咔嚓吃西瓜，我超精神！",
            (Self::Maltese, SnackKind::MilkTea, BearKind::Yier) => "小白舔一口甜甜奶茶~",
            (Self::Maltese, SnackKind::MilkTea, BearKind::Bubu) => "小金毛陪你慢慢喝~",
            (Self::Maltese, SnackKind::StrawberryCake, BearKind::Yier) => "汪！草莓蛋糕分一半给小金毛！",
            (Self::Maltese, SnackKind::StrawberryCake, BearKind::Bubu) => "留最甜的那口给小白~",
            (Self::Maltese, SnackKind::Watermelon, BearKind::Yier) => "冰西瓜清清爽爽汪~",
            (Self::Maltese, SnackKind::Watermelon, BearKind::Bubu) => "吃完西瓜继续陪你干活！",
        }
    }

    pub const fn pat_line(self, slot: BearKind, seed: usize) -> &'static str {
        match (self, slot) {
            (Self::YierBubu, BearKind::Yier) => {
                ["贴贴~", "最喜欢摸摸头啦", "一二元气满满！"][seed % 3]
            }
            (Self::YierBubu, BearKind::Bubu) => {
                ["布布一直陪着你", "辛苦啦，休息一下", "稳稳贴贴~"][seed % 3]
            }
            (Self::LuluLumei, BearKind::Yier) => {
                ["别把头顶橘子摸掉啦~", "佛系贴贴，一切随缘~", "噜噜很淡定但很开心"][seed % 3]
            }
            (Self::LuluLumei, BearKind::Bubu) => {
                ["噜妹要抱抱贴贴~", "摸摸头小草莓发芽啦！", "嘿嘿，今天也超甜~"][seed % 3]
            }
            (Self::Nailong, _) => {
                ["我是奶龙，拍拍圆肚皮！", "哈哈好痒呀~", "奶龙给你加满快乐值！"][seed % 3]
            }
            (Self::Maltese, BearKind::Yier) => {
                ["贴贴汪！再摸一下~", "小白摇尾巴转圈圈！", "软乎乎黏住你~"][seed % 3]
            }
            (Self::Maltese, BearKind::Bubu) => {
                ["小金毛乖乖坐好等你摸~", "有我在别怕累哦", "贴贴！今天也很棒！"][seed % 3]
            }
        }
    }
}

impl BearKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Yier => "yier",
            Self::Bubu => "bubu",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Yier => "一二",
            Self::Bubu => "布布",
        }
    }

    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::Yier => "白熊 · 软萌治愈",
            Self::Bubu => "棕熊 · 温柔靠谱",
        }
    }
}

/// 桌面显示模式：支持双熊同屏或单熊陪伴。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    /// 双熊同屏：一二与布布一起待在桌面上。
    #[default]
    Dual,
    /// 只要一二。
    YierOnly,
    /// 只要布布。
    BubuOnly,
}

impl DisplayMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dual => "双熊同屏",
            Self::YierOnly => "只要一二",
            Self::BubuOnly => "只要布布",
        }
    }

    pub const fn shows(self, kind: BearKind) -> bool {
        matches!(
            (self, kind),
            (Self::Dual, _) | (Self::YierOnly, BearKind::Yier) | (Self::BubuOnly, BearKind::Bubu)
        )
    }
}

/// 角色水平朝向。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    Left,
    #[default]
    Right,
}

/// 可投喂零食种类（Phase 1 投喂背包）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnackKind {
    /// 珍珠奶茶：经典日常投喂，饱食 +16，心情 +6。
    MilkTea,
    /// 草莓蛋糕：双熊同屏时触发专属「一起分草莓蛋糕」合体演出！
    StrawberryCake,
    /// 冰镇西瓜：清爽回精力，饱食 +12，精力 +10，心情 +8。
    Watermelon,
}

impl SnackKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::MilkTea => "珍珠奶茶",
            Self::StrawberryCake => "草莓蛋糕",
            Self::Watermelon => "冰镇西瓜",
        }
    }

    pub const fn reaction_line(self, kind: BearKind) -> &'static str {
        match (self, kind) {
            (Self::MilkTea, BearKind::Yier) => "珍珠奶茶太好喝啦~",
            (Self::MilkTea, BearKind::Bubu) => "半糖少冰刚刚好~",
            (Self::StrawberryCake, BearKind::Yier) => "草莓蛋糕一人一半！",
            (Self::StrawberryCake, BearKind::Bubu) => "最甜的草莓留给一二",
            (Self::Watermelon, BearKind::Yier) => "冰西瓜咔嚓咔嚓好清爽",
            (Self::Watermelon, BearKind::Bubu) => "解暑提神，干劲满满！",
        }
    }
}

/// 双熊贴贴合体演出类型（对应 `assets/sprites/duo/`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuoSceneKind {
    /// 双熊抱抱贴脸蹭蹭（`duo/hug`）。
    Hug,
    /// 双熊一起分草莓蛋糕（`duo/snack`）。
    SnackShare,
    /// 双熊并排听歌蹦迪摇摆（`duo/dance`）。
    Dance,
}

impl DuoSceneKind {
    pub const fn clip_key(self) -> &'static str {
        match self {
            Self::Hug => "hug",
            Self::SnackShare => "snack",
            Self::Dance => "dance",
        }
    }

    pub const fn bubble_text(self) -> &'static str {
        match self {
            Self::Hug => "一二布布贴贴抱抱~",
            Self::SnackShare => "草莓蛋糕一人一半~",
            Self::Dance => "♪ 跟着节拍一起摇摆！",
        }
    }
}

/// 桌宠核心状态机动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PetAction {
    #[default]
    Idle,
    Walk,
    Drag,
    Fall,
    LandBounce,
    Happy,
    Angry,
    Sleep,
    Eat,
    Hug,
    SnackShare,
}

impl PetAction {
    pub const fn clip_key(self) -> &'static str {
        match self {
            Self::Idle | Self::LandBounce => "idle",
            Self::Walk => "walk",
            Self::Drag | Self::Fall => "drag",
            Self::Happy => "happy",
            Self::Angry => "angry",
            Self::Sleep => "sleep",
            Self::Eat => "eat",
            Self::Hug => "hug",
            Self::SnackShare => "snack",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Idle => "发呆呼吸",
            Self::Walk => "桌面漫步",
            Self::Drag => "被拎起挣扎",
            Self::Fall => "自由落体",
            Self::LandBounce => "Q弹落地",
            Self::Happy => "开心冒爱心",
            Self::Angry => "鼓嘴生气",
            Self::Sleep => "犯困打盹",
            Self::Eat => "吃零食",
            Self::Hug => "贴贴抱抱",
            Self::SnackShare => "一起分零食",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_pack_locks_display_and_typing_modes_cleanly() {
        assert!(PackId::Nailong.is_solo());
        assert!(!PackId::LuluLumei.is_solo());
        assert!(!PackId::Maltese.is_solo());
        assert_eq!(
            PackId::Nailong.effective_display_mode(DisplayMode::Dual),
            DisplayMode::YierOnly
        );
        assert_eq!(
            PackId::Nailong.effective_typing_mode(TypingMode::DuoShared),
            TypingMode::Solo
        );
        assert!(PackId::Nailong.shows(DisplayMode::Dual, BearKind::Yier));
        assert!(!PackId::Nailong.shows(DisplayMode::Dual, BearKind::Bubu));
        assert!(PackId::YierBubu.has_custom_phone_art());
        assert!(!PackId::Nailong.has_custom_phone_art());
    }
}
