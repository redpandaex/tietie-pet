/// 基于时间的轻量精灵帧动画播放器。
#[derive(Debug, Clone)]
pub struct FramePlayer {
    current_clip: String,
    elapsed: f32,
    frame_index: usize,
}

impl Default for FramePlayer {
    fn default() -> Self {
        Self::new("idle")
    }
}

impl FramePlayer {
    pub fn new(initial_clip: impl Into<String>) -> Self {
        Self {
            current_clip: initial_clip.into(),
            elapsed: 0.0,
            frame_index: 0,
        }
    }

    pub fn current_clip(&self) -> &str {
        &self.current_clip
    }

    pub fn frame_index(&self) -> usize {
        self.frame_index
    }

    /// 切换动作片段；若与当前相同则不重置进度。
    pub fn set_clip(&mut self, clip: &str) -> bool {
        if self.current_clip == clip {
            return false;
        }
        self.current_clip.clear();
        self.current_clip.push_str(clip);
        self.elapsed = 0.0;
        self.frame_index = 0;
        true
    }

    /// 推进帧动画，返回本帧是否发生切帧。循环播放自动回绕计时，避免长时运行浮点精度衰减。
    pub fn advance(&mut self, dt: f32, fps: f32, frame_count: usize, looping: bool) -> bool {
        if frame_count <= 1 || fps <= 0.0 {
            self.frame_index = 0;
            return false;
        }
        self.elapsed += dt.max(0.0);
        let frame_duration = 1.0 / fps;
        if looping {
            let cycle = frame_duration * frame_count as f32;
            if self.elapsed >= cycle {
                self.elapsed %= cycle;
            }
        }
        let step = (self.elapsed / frame_duration).floor() as usize;
        let next_index = if looping {
            step % frame_count
        } else {
            step.min(frame_count - 1)
        };
        let changed = next_index != self.frame_index;
        self.frame_index = next_index;
        changed
    }

    /// 按逐帧真实时长（秒）推进动画，完整保留 GIF 原始节奏（如短暂眨眼与长停顿）。
    pub fn advance_durations(&mut self, dt: f32, durations: &[f32], looping: bool) -> bool {
        let count = durations.len();
        if count <= 1 {
            self.frame_index = 0;
            return false;
        }
        let total: f32 = durations.iter().map(|d| d.max(0.02)).sum();
        if total <= 0.0 {
            self.frame_index = 0;
            return false;
        }
        self.elapsed += dt.max(0.0);
        if looping {
            if self.elapsed >= total {
                self.elapsed %= total;
            }
        } else if self.elapsed >= total {
            let next_index = count - 1;
            let changed = next_index != self.frame_index;
            self.frame_index = next_index;
            return changed;
        }
        let mut accum = 0.0f32;
        let mut next_index = count - 1;
        for (i, d) in durations.iter().enumerate() {
            accum += d.max(0.02);
            if self.elapsed < accum {
                next_index = i;
                break;
            }
        }
        let changed = next_index != self.frame_index;
        self.frame_index = next_index;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_frames_at_expected_fps() {
        let mut player = FramePlayer::new("idle");
        assert_eq!(player.frame_index(), 0);
        assert!(!player.advance(0.1, 4.0, 4, true));
        assert!(player.advance(0.16, 4.0, 4, true));
        assert_eq!(player.frame_index(), 1);
        player.advance(0.75, 4.0, 4, true);
        assert_eq!(player.frame_index(), 0);
    }

    #[test]
    fn variable_frame_durations_preserve_short_blinks_and_long_holds() {
        let mut player = FramePlayer::new("idle");
        let durations = [0.6, 0.1, 0.3];
        assert!(!player.advance_durations(0.55, &durations, true));
        assert_eq!(player.frame_index(), 0);
        assert!(player.advance_durations(0.08, &durations, true));
        assert_eq!(player.frame_index(), 1);
        assert!(player.advance_durations(0.10, &durations, true));
        assert_eq!(player.frame_index(), 2);
        assert!(player.advance_durations(0.30, &durations, true));
        assert_eq!(player.frame_index(), 0);
    }
}
