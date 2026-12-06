use serde::{Deserialize, Serialize};

/// 角色身份：一二（白熊）或布布（棕熊）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearKind {
    /// 一二：圆滚滚的软萌白熊（情绪与灵感担当）。
    Yier,
    /// 布布：温柔靠谱的棕熊（行动与专注担当）。
    Bubu,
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
            Self::Dual => "双熊同屏（一二 + 布布）",
            Self::YierOnly => "只要一二（白熊）",
            Self::BubuOnly => "只要布布（棕熊）",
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
            (Self::MilkTea, BearKind::Yier) => "珍珠奶茶太好喝啦♡",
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
}

impl DuoSceneKind {
    pub const fn clip_key(self) -> &'static str {
        match self {
            Self::Hug => "hug",
            Self::SnackShare => "snack",
        }
    }

    pub const fn bubble_text(self) -> &'static str {
        match self {
            Self::Hug => "一二布布贴贴抱抱♡",
            Self::SnackShare => "草莓蛋糕一人一半♡",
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
