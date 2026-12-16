//! 音乐踩点律动 DSP 分析器与桌面环境感知数据结构（纯离线、无平台依赖、可完整单元测试）。

use std::f32::consts::TAU;

/// 前景窗口进程类别（仅依据可执行文件名分类，绝不读取窗口标题或任何文本内容）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppCategory {
    #[default]
    Normal,
    /// 代码编辑器 / IDE / 终端
    Coding,
    /// 语音会议 / 录屏推流（自动进入安静防社死模式）
    MeetingOrRecording,
}

impl AppCategory {
    pub fn classify_exe(exe_name: &str) -> Self {
        let lower = exe_name.trim().to_ascii_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        match stem {
            "code"
            | "code - insiders"
            | "cursor"
            | "windsurf"
            | "zed"
            | "rustrover64"
            | "idea64"
            | "clion64"
            | "pycharm64"
            | "webstorm64"
            | "goland64"
            | "devenv"
            | "windowsterminal"
            | "wezterm-gui"
            | "alacritty"
            | "kitty"
            | "wt"
            | "nvim-qt"
            | "neovide"
            | "sublime_text" => Self::Coding,
            "wemeetapp"
            | "tencentmeeting"
            | "zoom"
            | "teams"
            | "ms-teams"
            | "feishu"
            | "lark"
            | "dingtalk"
            | "obs64"
            | "obs32"
            | "cap"
            | "bandicam"
            | "discord" => Self::MeetingOrRecording,
            _ => Self::Normal,
        }
    }
}

/// 系统音乐实时律动快照（WASAPI Loopback 频谱/鼓点 + WinRT SMTC 曲目信息）。
#[derive(Debug, Clone, Default)]
pub struct MusicBeatSnapshot {
    /// 最近 ~0.85 秒内检测到有效音乐/音频信号
    pub active: bool,
    /// 整体归一化响度能量（0.0..=1.0）
    pub energy: f32,
    /// 低频鼓点能量（0.0..=1.0）
    pub bass: f32,
    /// 鼓点瞬态脉冲（每次命中节拍弹至 1.0，随后指数回落）
    pub beat_pulse: f32,
    /// 估算节拍速度（BPM，用于区分舒缓摇摆 vs 动感蹦迪）
    pub bpm: f32,
    /// 8 段暖色频谱柱高度（0.0..=1.0，供键盘前沿灯条实时渲染）
    pub bands: [f32; 8],
    /// 累计检测到的节拍次数
    pub beat_count: u64,
    /// 当前系统媒体播放器曲目标题（SMTC）
    pub track_title: Option<String>,
    /// 当前系统媒体播放器歌手（SMTC）
    pub track_artist: Option<String>,
    /// 系统媒体会话是否处于播放状态
    pub media_playing: bool,
}

impl MusicBeatSnapshot {
    /// 是否偏动感高燃曲目（BPM ≥ 108 或低频能量较强）。
    pub fn is_upbeat(&self) -> bool {
        self.active && (self.bpm >= 108.0 || self.bass >= 0.55)
    }

    /// 供气泡展示的精简曲目标签。
    pub fn track_label(&self) -> Option<String> {
        let title = self.track_title.as_deref()?.trim();
        if title.is_empty() {
            return None;
        }
        let short_title = truncate_chars(title, 18);
        if let Some(artist) = self
            .track_artist
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            let short_artist = truncate_chars(artist, 10);
            Some(format!("{short_title} - {short_artist}"))
        } else {
            Some(short_title)
        }
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// 桌面环境感知状态快照（电池、CPU 发热负载、前景工作场景）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DesktopEnvSnapshot {
    pub cpu_percent: f32,
    pub overheating: bool,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
    pub low_battery: bool,
    pub foreground_category: AppCategory,
}

/// 8 段目标中心频率（Hz，覆盖次低音至明亮高频）。
const BAND_FREQS_HZ: [f32; 8] = [65.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4200.0, 8200.0];

/// 轻量级零分配音频节拍 & 8 段频谱分析器（采用 8 路 Goertzel 滤波 + 自适应低频鼓点门限）。
#[derive(Debug, Clone)]
pub struct BeatAnalyzer {
    sample_rate: f32,
    block_size: usize,
    buffer: Vec<f32>,
    coeffs: [f32; 8],
    bands: [f32; 8],
    energy: f32,
    bass: f32,
    bass_avg: f32,
    beat_pulse: f32,
    bpm: f32,
    time_secs: f32,
    last_beat_secs: f32,
    last_active_secs: f32,
    beat_count: u64,
}

impl BeatAnalyzer {
    pub fn new(sample_rate: u32) -> Self {
        let sr = (sample_rate.max(8000)) as f32;
        // 约 ~23ms 一帧，兼顾低频分辨率与 60fps 响应延迟
        let block_size = ((sr * 0.023).round() as usize).clamp(256, 2048);
        let coeffs = BAND_FREQS_HZ.map(|freq| {
            let clamped = freq.min(sr * 0.45);
            let k = (0.5 + (block_size as f32 * clamped) / sr).floor().max(1.0);
            let omega = TAU * k / block_size as f32;
            2.0 * omega.cos()
        });
        Self {
            sample_rate: sr,
            block_size,
            buffer: Vec::with_capacity(block_size),
            coeffs,
            bands: [0.0; 8],
            energy: 0.0,
            bass: 0.0,
            bass_avg: 0.06,
            beat_pulse: 0.0,
            bpm: 96.0,
            time_secs: 0.0,
            last_beat_secs: -10.0,
            last_active_secs: -10.0,
            beat_count: 0,
        }
    }

    /// 推送一段单声道归一化 PCM（`-1.0..=1.0`）。
    pub fn push_mono_samples(&mut self, samples: &[f32]) {
        for &s in samples {
            self.buffer.push(s.clamp(-1.0, 1.0));
            if self.buffer.len() >= self.block_size {
                self.process_block();
                self.buffer.clear();
            }
        }
    }

    /// 无新音频数据包到来时推进衰减（静音自动归零）。
    pub fn advance_silence(&mut self, dt_secs: f32) {
        let dt = dt_secs.clamp(0.0, 0.25);
        self.time_secs += dt;
        let decay = (-dt * 7.5).exp();
        self.energy *= decay;
        self.bass *= decay;
        self.beat_pulse *= (-dt * 9.0).exp();
        for b in &mut self.bands {
            *b *= decay;
        }
        if self.energy < 0.004 {
            self.energy = 0.0;
            self.bass = 0.0;
            self.beat_pulse = 0.0;
            self.bands = [0.0; 8];
        }
    }

    fn process_block(&mut self) {
        let n = self.buffer.len() as f32;
        let block_dt = n / self.sample_rate;
        self.time_secs += block_dt;

        let mut sum_sq = 0.0f32;
        for &x in &self.buffer {
            sum_sq += x * x;
        }
        let rms = (sum_sq / n).sqrt();
        // 对数压缩映射，小音量电脑也能有柔和起伏
        let norm_energy = ((rms * 7.5).ln_1p() / 2.2).clamp(0.0, 1.0);

        let mut raw_bands = [0.0f32; 8];
        for (idx, &coeff) in self.coeffs.iter().enumerate() {
            let mut s1 = 0.0f32;
            let mut s2 = 0.0f32;
            for (i, &sample) in self.buffer.iter().enumerate() {
                // 轻窗函数减少频谱泄漏
                let w = 0.5 - 0.5 * (TAU * i as f32 / n).cos();
                let s0 = sample * w + coeff * s1 - s2;
                s2 = s1;
                s1 = s0;
            }
            let power = (s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0);
            let mag = power.sqrt() / (n * 0.32);
            // 高频略微增益补偿，视觉更均衡
            let tilt = 1.0 + idx as f32 * 0.22;
            raw_bands[idx] = ((mag * tilt * 4.5).ln_1p() / 1.9).clamp(0.0, 1.0);
        }

        let bass_now = (raw_bands[0] * 0.62 + raw_bands[1] * 0.38).clamp(0.0, 1.0);

        // 平滑包络（上升快、回落柔，鼓点间隙不抖动断档）
        let rise = 0.58;
        let fall = 0.11;
        self.energy = smooth_env(self.energy, norm_energy, rise, fall);
        self.bass = smooth_env(self.bass, bass_now, 0.65, 0.16);
        for (dst, &src) in self.bands.iter_mut().zip(raw_bands.iter()) {
            *dst = smooth_env(*dst, src, 0.62, 0.15);
        }

        if rms > 0.0045 {
            self.last_active_secs = self.time_secs;
        }

        // 自适应鼓点检测（最小间隔 0.24s ≈ 250 BPM 上限）
        let threshold = (self.bass_avg * 1.32).max(0.16);
        let since_beat = self.time_secs - self.last_beat_secs;
        if bass_now > threshold && since_beat >= 0.24 && rms > 0.008 {
            self.beat_pulse = 1.0;
            self.beat_count += 1;
            if (0.28..=1.25).contains(&since_beat) {
                let inst_bpm = (60.0 / since_beat).clamp(60.0, 190.0);
                self.bpm = self.bpm * 0.82 + inst_bpm * 0.18;
            }
            self.last_beat_secs = self.time_secs;
        } else {
            self.beat_pulse *= (-block_dt * 8.5).exp();
        }
        self.bass_avg = self.bass_avg * 0.94 + bass_now * 0.06;
    }

    pub fn fill_snapshot(&self, out: &mut MusicBeatSnapshot) {
        out.active = (self.time_secs - self.last_active_secs) <= 0.95;
        out.energy = self.energy;
        out.bass = self.bass;
        out.beat_pulse = self.beat_pulse;
        out.bpm = self.bpm;
        out.bands = self.bands;
        out.beat_count = self.beat_count;
    }
}

fn smooth_env(prev: f32, next: f32, rise: f32, fall: f32) -> f32 {
    let alpha = if next > prev { rise } else { fall };
    prev + (next - prev) * alpha
}

/// CPU 高负载发热迟滞追踪器（持续 ≥ 82% 满 10 秒进入过热，低于 66% 自动恢复）。
#[derive(Debug, Default)]
pub struct OverheatTracker {
    hot_secs: f32,
    overheating: bool,
}

impl OverheatTracker {
    pub fn update(&mut self, cpu_percent: f32, dt_secs: f32) -> bool {
        if cpu_percent >= 82.0 {
            self.hot_secs = (self.hot_secs + dt_secs).min(30.0);
            if self.hot_secs >= 10.0 {
                self.overheating = true;
            }
        } else if cpu_percent <= 66.0 {
            self.hot_secs = (self.hot_secs - dt_secs * 2.0).max(0.0);
            if self.hot_secs <= 0.1 {
                self.overheating = false;
            }
        }
        self.overheating
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beat_analyzer_detects_synthetic_120bpm_kick_and_decays_on_silence() {
        let sr = 48_000u32;
        let mut analyzer = BeatAnalyzer::new(sr);
        let mut snap = MusicBeatSnapshot::default();

        // 构造 3.05 秒 120 BPM（每 0.5s 一次 75Hz 底鼓冲击，末尾恰好命中一次鼓点）的合成波形
        let total = sr as usize * 3 + (sr as usize / 20);
        let mut samples = Vec::with_capacity(total);
        for i in 0..total {
            let t = i as f32 / sr as f32;
            let beat_phase = t % 0.5;
            let env = if beat_phase < 0.09 {
                (-beat_phase * 24.0).exp()
            } else {
                0.0
            };
            samples.push((TAU * 75.0 * t).sin() * env * 0.85);
        }

        analyzer.push_mono_samples(&samples);
        analyzer.fill_snapshot(&mut snap);
        assert!(snap.active);
        assert!(snap.beat_count >= 4, "expected beats, got {}", snap.beat_count);
        assert!(snap.bands[0] > 0.1 || snap.bands[1] > 0.1);
        assert!((90.0..=150.0).contains(&snap.bpm), "bpm={}", snap.bpm);

        for _ in 0..20 {
            analyzer.advance_silence(0.1);
        }
        analyzer.fill_snapshot(&mut snap);
        assert!(!snap.active);
        assert!(snap.energy < 0.01);
    }

    #[test]
    fn process_classifier_and_overheat_hysteresis_behave_cleanly() {
        assert_eq!(AppCategory::classify_exe("Code.exe"), AppCategory::Coding);
        assert_eq!(
            AppCategory::classify_exe("wemeetapp.exe"),
            AppCategory::MeetingOrRecording
        );
        assert_eq!(AppCategory::classify_exe("explorer.exe"), AppCategory::Normal);

        let mut tracker = OverheatTracker::default();
        for _ in 0..4 {
            assert!(!tracker.update(90.0, 2.0));
        }
        assert!(tracker.update(90.0, 2.0));
        // 中间小幅降到 74% 保持迟滞不抖动
        assert!(tracker.update(74.0, 2.0));
        for _ in 0..6 {
            tracker.update(40.0, 2.0);
        }
        assert!(!tracker.update(40.0, 2.0));
    }
}
