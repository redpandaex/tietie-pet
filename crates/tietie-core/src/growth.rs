use serde::{Deserialize, Serialize};

use crate::{BearKind, DuoSceneKind, PackId, SnackKind};

/// 四维日常状态（0 ~ 100）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VitalStats {
    /// 饱食度
    pub fullness: f32,
    /// 精力值
    pub energy: f32,
    /// 心情值
    pub mood: f32,
    /// 陪伴专注度
    pub focus: f32,
}

impl Default for VitalStats {
    fn default() -> Self {
        Self {
            fullness: 82.0,
            energy: 86.0,
            mood: 90.0,
            focus: 75.0,
        }
    }
}

impl VitalStats {
    pub fn clamp_all(&mut self) {
        self.fullness = self.fullness.clamp(0.0, 100.0);
        self.energy = self.energy.clamp(0.0, 100.0);
        self.mood = self.mood.clamp(0.0, 100.0);
        self.focus = self.focus.clamp(0.0, 100.0);
    }

    pub fn on_pat(&mut self) {
        self.mood += 3.5;
        self.clamp_all();
    }

    pub fn on_snack(&mut self) {
        self.on_snack_kind(SnackKind::MilkTea);
    }

    pub fn on_snack_kind(&mut self, snack: SnackKind) {
        match snack {
            SnackKind::MilkTea => {
                self.fullness += 16.0;
                self.mood += 6.0;
            }
            SnackKind::StrawberryCake => {
                self.fullness += 18.0;
                self.mood += 12.0;
            }
            SnackKind::Watermelon => {
                self.fullness += 12.0;
                self.energy += 10.0;
                self.mood += 8.0;
            }
        }
        self.clamp_all();
    }

    pub fn on_duo_scene(&mut self, scene: DuoSceneKind) {
        match scene {
            DuoSceneKind::Hug => {
                self.mood += 10.0;
                self.energy += 4.0;
            }
            DuoSceneKind::SnackShare => {
                self.fullness += 18.0;
                self.mood += 14.0;
            }
            DuoSceneKind::Dance => {
                self.mood += 12.0;
                self.energy += 3.0;
            }
        }
        self.clamp_all();
    }
}

/// 羁绊等级（Lv.1 ~ Lv.4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BondLevel {
    #[default]
    Lv1,
    Lv2,
    Lv3,
    Lv4,
}

impl BondLevel {
    pub fn from_exp(exp: u64) -> Self {
        match exp {
            0..=99 => Self::Lv1,
            100..=299 => Self::Lv2,
            300..=699 => Self::Lv3,
            _ => Self::Lv4,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Lv1 => "Lv.1 初次贴贴",
            Self::Lv2 => "Lv.2 默契同桌",
            Self::Lv3 => "Lv.3 甜蜜搭子",
            Self::Lv4 => "Lv.4 灵魂贴贴",
        }
    }

    pub const fn next_threshold(self) -> Option<u64> {
        match self {
            Self::Lv1 => Some(100),
            Self::Lv2 => Some(300),
            Self::Lv3 => Some(700),
            Self::Lv4 => None,
        }
    }
}

/// 性格倾向（4 种，根据日常互动习惯缓慢演化）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonalityKind {
    Focused,
    Foodie,
    Chatty,
    #[default]
    Clingy,
}

impl PersonalityKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Focused => "专注型",
            Self::Foodie => "吃货型",
            Self::Chatty => "话痨型",
            Self::Clingy => "粘人型",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PersonalityWeights {
    pub focused: f32,
    pub foodie: f32,
    pub chatty: f32,
    pub clingy: f32,
}

impl Default for PersonalityWeights {
    fn default() -> Self {
        Self {
            focused: 25.0,
            foodie: 25.0,
            chatty: 20.0,
            clingy: 30.0,
        }
    }
}

impl PersonalityWeights {
    pub fn dominant(&self) -> PersonalityKind {
        let candidates = [
            (PersonalityKind::Focused, self.focused),
            (PersonalityKind::Foodie, self.foodie),
            (PersonalityKind::Chatty, self.chatty),
            (PersonalityKind::Clingy, self.clingy),
        ];
        candidates
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(kind, _)| kind)
            .unwrap_or(PersonalityKind::Clingy)
    }
}

/// 离线成长档案底座。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrowthProfile {
    pub stats: VitalStats,
    pub bond_exp: u64,
    pub total_pats: u64,
    pub total_snacks: u64,
    pub companion_minutes: u64,
    pub personality: PersonalityWeights,
}

impl Default for GrowthProfile {
    fn default() -> Self {
        Self {
            stats: VitalStats::default(),
            bond_exp: 12,
            total_pats: 0,
            total_snacks: 0,
            companion_minutes: 0,
            personality: PersonalityWeights::default(),
        }
    }
}

impl GrowthProfile {
    pub fn bond_level(&self) -> BondLevel {
        BondLevel::from_exp(self.bond_exp)
    }

    pub fn record_pat(&mut self) {
        self.total_pats += 1;
        self.bond_exp += 2;
        self.stats.on_pat();
        self.personality.clingy += 0.4;
    }

    pub fn record_snack(&mut self) {
        self.record_snack_kind(SnackKind::MilkTea);
    }

    pub fn record_snack_kind(&mut self, snack: SnackKind) {
        self.total_snacks += 1;
        self.bond_exp += match snack {
            SnackKind::MilkTea => 5,
            SnackKind::StrawberryCake => 8,
            SnackKind::Watermelon => 6,
        };
        self.stats.on_snack_kind(snack);
        self.personality.foodie += 0.9;
    }

    pub fn record_duo_scene(&mut self, scene: DuoSceneKind) {
        self.bond_exp += match scene {
            DuoSceneKind::Hug => 6,
            DuoSceneKind::SnackShare => 9,
            DuoSceneKind::Dance => 7,
        };
        self.stats.on_duo_scene(scene);
        self.personality.clingy += 0.8;
        self.personality.chatty += 0.35;
    }

    pub fn record_pomodoro_complete(&mut self, minutes: u32) {
        self.companion_minutes += minutes as u64;
        self.bond_exp += 15;
        self.stats.focus += 14.0;
        self.stats.mood += 6.0;
        self.stats.energy -= 4.0;
        self.stats.clamp_all();
        self.personality.focused += 2.5;
    }

    /// 每分钟调用一次的自然离线状态演化（不联网、温和不焦虑）。
    pub fn tick_one_minute(&mut self, sleeping: bool, focus_running: bool) {
        self.companion_minutes += 1;
        self.bond_exp += 1;
        self.stats.fullness -= 0.45;
        if sleeping {
            self.stats.energy += 2.4;
        } else {
            self.stats.energy -= 0.30;
        }
        if focus_running {
            self.stats.focus += 0.9;
            self.personality.focused += 0.25;
        } else {
            self.stats.focus -= 0.15;
        }
        if self.stats.fullness < 25.0 || self.stats.energy < 20.0 {
            self.stats.mood -= 0.4;
        } else {
            self.stats.mood -= 0.08;
        }
        self.stats.clamp_all();
    }
}

/// 羁绊等级解锁条目（Phase 1 成长可视化）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BondUnlock {
    pub required: BondLevel,
    pub title: &'static str,
    pub detail: &'static str,
}

impl BondUnlock {
    pub const ALL: [Self; 4] = [
        Self {
            required: BondLevel::Lv1,
            title: "日常奶茶投喂与摸头互动",
            detail: "解锁珍珠奶茶、西瓜与 Q 弹着陆",
        },
        Self {
            required: BondLevel::Lv2,
            title: "双熊贴贴抱抱合体演出",
            detail: "两只靠近或拖拽到一起自动贴脸抱抱",
        },
        Self {
            required: BondLevel::Lv3,
            title: "草莓蛋糕双人野餐演出",
            detail: "双熊同屏投喂草莓蛋糕触发分蛋糕动画",
        },
        Self {
            required: BondLevel::Lv4,
            title: "离线番茄钟 & 喝水轻提醒",
            detail: "专注陪伴计时与定时暖心护眼喝水提醒",
        },
    ];
}

/// 按角色与主导性格生成的本地离线随机气泡台词。
pub fn ambient_line(
    kind: BearKind,
    personality: PersonalityKind,
    mood: f32,
    seed: usize,
) -> &'static str {
    if mood < 35.0 {
        return match kind {
            BearKind::Yier => "有点想被摸摸头…",
            BearKind::Bubu => "要不要一起歇一会呀",
        };
    }
    let pool: [&'static str; 3] = match (kind, personality) {
        (BearKind::Yier, PersonalityKind::Foodie) => [
            "今天能喝珍珠奶茶吗~",
            "闻到了草莓蛋糕的香味！",
            "肚子咕噜噜叫啦",
        ],
        (BearKind::Yier, PersonalityKind::Focused) => [
            "一二安静陪你一起专注~",
            "加油加油，做完去吃好吃的！",
            "我在旁边乖乖看着你哦",
        ],
        (BearKind::Yier, PersonalityKind::Chatty) => [
            "刚才路过任务栏风好舒服~",
            "布布你看，今天桌面好干净！",
            "戳戳我有惊喜哦~",
        ],
        (BearKind::Yier, PersonalityKind::Clingy) => [
            "想和布布贴贴~",
            "别只看屏幕啦，看看一二嘛",
            "拉住衣角不松手~",
        ],
        (BearKind::Bubu, PersonalityKind::Foodie) => [
            "把最甜的草莓留给一二",
            "下午茶时间到了吗？",
            "冰镇西瓜已经冰好啦",
        ],
        (BearKind::Bubu, PersonalityKind::Focused) => [
            "一步一步来，布布陪你推进",
            "保持节奏，记得偶尔抬头眨眼",
            "专注状态很稳！",
        ],
        (BearKind::Bubu, PersonalityKind::Chatty) => [
            "一二又跑去哪边玩啦？",
            "今天天气不错，心情也要放晴",
            "有事随时右键叫我",
        ],
        (BearKind::Bubu, PersonalityKind::Clingy) => [
            "一直都在桌面角落陪着你",
            "一二，过来贴贴~",
            "累了就靠过来歇一会",
        ],
    };
    pool[seed % pool.len()]
}

/// 按当前角色包、槽位与主导性格生成本地离线随机气泡台词。
pub fn ambient_line_for_pack(
    pack: PackId,
    kind: BearKind,
    personality: PersonalityKind,
    mood: f32,
    seed: usize,
) -> &'static str {
    if pack == PackId::YierBubu {
        return ambient_line(kind, personality, mood, seed);
    }
    if mood < 35.0 {
        return match (pack, kind) {
            (PackId::LuluLumei, BearKind::Yier) => "橘子快歪了，摸摸噜噜扶正吧…",
            (PackId::LuluLumei, BearKind::Bubu) => "噜妹有点委屈，想贴贴…",
            (PackId::Nailong, _) => "奶龙肚子咕咕叫，想被哄哄…",
            (PackId::Maltese, BearKind::Yier) => "小白耷拉耳朵了，摸摸头嘛…",
            (PackId::Maltese, BearKind::Bubu) => "小金毛靠过来陪你歇一会吧",
            (PackId::YierBubu, _) => unreachable!(),
        };
    }
    let pool: [&'static str; 3] = match (pack, kind) {
        (PackId::LuluLumei, BearKind::Yier) => [
            "天塌下来有顶橘子撑着，淡定~",
            "噜噜正在桌面保持绝对松弛感",
            "工作累了就发呆三秒吧~",
        ],
        (PackId::LuluLumei, BearKind::Bubu) => [
            "噜妹今天穿了最喜欢的草莓裙~",
            "噜噜你看，主人在认真忙呢！",
            "戳戳噜妹就会笑起来哦~",
        ],
        (PackId::Nailong, _) => [
            "我是奶龙！今天也要大口干饭！",
            "嘿嘿，桌面巡逻一圈没发现零食~",
            "加油加油，奶龙用圆肚皮为你打气！",
        ],
        (PackId::Maltese, BearKind::Yier) => [
            "小白想和你和小金毛一起贴贴~",
            "甩甩耳朵，今天桌面好舒服汪！",
            "别只盯屏幕啦，看看小白嘛~",
        ],
        (PackId::Maltese, BearKind::Bubu) => [
            "小金毛稳稳守在桌面角落陪你~",
            "小白慢点跑，别摔着啦",
            "一步一步来，有好朋友陪你呢！",
        ],
        (PackId::YierBubu, _) => unreachable!(),
    };
    pool[seed % pool.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snack_kinds_and_duo_scenes_evolve_stats_and_personality() {
        let mut profile = GrowthProfile::default();
        let initial_exp = profile.bond_exp;
        profile.record_snack_kind(SnackKind::StrawberryCake);
        profile.record_duo_scene(DuoSceneKind::Hug);
        assert!(profile.bond_exp > initial_exp);
        assert_eq!(profile.total_snacks, 1);
        assert!(profile.stats.fullness <= 100.0);
        assert!(profile.stats.mood <= 100.0);
    }

    #[test]
    fn pomodoro_and_minute_tick_keep_vitals_in_bounds() {
        let mut profile = GrowthProfile::default();
        profile.record_pomodoro_complete(25);
        assert_eq!(profile.companion_minutes, 25);
        assert_eq!(profile.personality.dominant(), PersonalityKind::Clingy);

        for _ in 0..120 {
            profile.tick_one_minute(true, true);
        }
        assert!((0.0..=100.0).contains(&profile.stats.fullness));
        assert!((0.0..=100.0).contains(&profile.stats.energy));
        assert!((0.0..=100.0).contains(&profile.stats.mood));
        assert!((0.0..=100.0).contains(&profile.stats.focus));
        assert_eq!(profile.personality.dominant(), PersonalityKind::Focused);
        assert_eq!(BondUnlock::ALL.len(), 4);
        assert!(!ambient_line(BearKind::Yier, PersonalityKind::Focused, 90.0, 0).is_empty());
    }
}
