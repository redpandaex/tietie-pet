//! Phase 2 可选扩展模块：双人格 Agent 抽象接口与离线降级实现。
//!
//! 当用户未配置任何 LLM 后端（或未启用 `agent` feature）时，主程序完全离线运行。

use serde::{Deserialize, Serialize};
use tietie_core::{BearKind, PersonalityKind};

/// 双熊人格分工。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaRole {
    /// 一二：情绪、治愈与灵感担当。
    YierEmotion,
    /// 布布：行动、专注与提醒担当。
    BubuAction,
}

impl From<BearKind> for PersonaRole {
    fn from(kind: BearKind) -> Self {
        match kind {
            BearKind::Yier => Self::YierEmotion,
            BearKind::Bubu => Self::BubuAction,
        }
    }
}

/// Phase 2 预留：支持的模型后端类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmProviderConfig {
    Disabled,
    OpenAiCompatible { base_url: String, model: String },
    Gemini { model: String },
    Ollama { endpoint: String, model: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPrompt {
    pub speaker: PersonaRole,
    pub dominant_personality: PersonalityKind,
    pub user_message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub speaker: PersonaRole,
    pub text: String,
    pub is_offline_fallback: bool,
}

/// 统一 Agent 调度接口。
pub trait AgentBackend: Send + Sync {
    fn is_online(&self) -> bool;
    fn reply(&self, prompt: &AgentPrompt) -> AgentReply;
}

/// 默认零网络依赖的离线降级实现。
#[derive(Debug, Default)]
pub struct OfflineFallbackAgent;

impl AgentBackend for OfflineFallbackAgent {
    fn is_online(&self) -> bool {
        false
    }

    fn reply(&self, prompt: &AgentPrompt) -> AgentReply {
        let text = match prompt.speaker {
            PersonaRole::YierEmotion => "一二正在离线陪伴中，摸摸头就能充能哦~",
            PersonaRole::BubuAction => "布布已就位，先把眼前这一小步做完吧。",
        };
        AgentReply {
            speaker: prompt.speaker,
            text: text.to_string(),
            is_offline_fallback: true,
        }
    }
}
