//! 小剧场只关心经历的时间、是否有输入和当地小时。

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakPose {
    Phone,
    Caught,
    Paper,
    Yawn,
}

#[derive(Debug, Clone, Copy)]
pub struct BreakScene {
    pub pose: BreakPose,
    pub elapsed: f32,
}

#[derive(Debug)]
pub struct BreakClock {
    current: Option<(BreakPose, Instant)>,
    manual: bool,
    next_yawn: Instant,
}

impl BreakClock {
    pub fn new(now: Instant) -> Self {
        Self {
            current: None,
            manual: false,
            next_yawn: now + Duration::from_secs(60),
        }
    }

    pub fn start_phone(&mut self, now: Instant, manual: bool) {
        self.current = Some((BreakPose::Phone, now));
        self.manual = manual;
    }

    pub fn start_caught(&mut self, now: Instant) {
        self.current = Some((BreakPose::Caught, now));
        self.manual = false;
        self.next_yawn = self.next_yawn.max(now + Duration::from_secs(60));
    }

    pub fn start_nap(&mut self, now: Instant) {
        self.current = Some((BreakPose::Yawn, now));
        self.manual = true;
        self.next_yawn = now + Duration::from_secs(12 * 60);
    }

    pub fn wake_up(&mut self) -> bool {
        if matches!(self.current, Some((BreakPose::Yawn, _))) {
            self.dismiss();
            return true;
        }
        false
    }

    pub fn is_napping(&self, now: Instant) -> bool {
        matches!(
            self.scene(now),
            Some(BreakScene {
                pose: BreakPose::Yawn,
                ..
            })
        )
    }

    pub fn dismiss(&mut self) {
        self.current = None;
    }

    /// 每秒检查一次，自动演出避开专注、捉迷藏和用户主动互动。
    pub fn check_ambient(&mut self, now: Instant, idle: Option<Duration>, hour: u16) {
        if self.scene(now).is_some() {
            return;
        }
        let Some(idle) = idle else { return };
        if idle >= Duration::from_secs(180) {
            self.start_phone(now, false);
        } else if !(6..23).contains(&hour)
            && idle < Duration::from_secs(30)
            && now >= self.next_yawn
        {
            self.start_nap(now);
            self.manual = false;
        }
    }

    pub fn watching_phone(&self) -> bool {
        matches!(self.current, Some((BreakPose::Phone, _)))
    }

    /// 手动演出略过启动它的鼠标抬起事件。自动演出则对离开后的第一次输入立即响应。
    pub fn check_return(&mut self, now: Instant, idle: Option<Duration>) {
        let Some((BreakPose::Phone, start)) = self.current else {
            return;
        };
        let age = now.saturating_duration_since(start);
        let resumed = if self.manual {
            age >= Duration::from_secs(12)
                || idle.is_some_and(|idle| idle + Duration::from_millis(350) < age)
        } else {
            idle.is_some_and(|idle| idle < Duration::from_secs(180))
        };
        if resumed {
            self.current = Some((BreakPose::Caught, now));
            self.next_yawn = self.next_yawn.max(now + Duration::from_secs(60));
        }
    }

    pub fn scene(&self, now: Instant) -> Option<BreakScene> {
        let (pose, start) = self.current?;
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let duration = match pose {
            BreakPose::Phone => f32::INFINITY,
            BreakPose::Caught => 1.1,
            BreakPose::Yawn if self.manual => 8.0,
            BreakPose::Yawn => 4.2,
            BreakPose::Paper => 1.5,
        };
        (elapsed < duration).then_some(BreakScene { pose, elapsed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_nap_can_be_woken_and_keeps_its_own_timeout() {
        let mut clock = BreakClock::new(Instant::now());
        let now = Instant::now();
        clock.start_nap(now);
        assert_eq!(
            clock.scene(now + Duration::from_secs(6)).unwrap().pose,
            BreakPose::Yawn
        );
        assert!(clock.scene(now + Duration::from_secs(8)).is_none());
        clock.start_nap(now);
        assert!(clock.is_napping(now));
        assert!(clock.wake_up());
        assert!(clock.scene(now).is_none());
        clock.start_phone(now, true);
        assert!(!clock.wake_up());
        assert!(clock.watching_phone());
    }

    #[test]
    fn idle_phone_hides_on_first_input_and_returns_to_work() {
        let start = Instant::now();
        let mut clock = BreakClock::new(start);
        clock.check_ambient(start, Some(Duration::from_secs(179)), 12);
        assert!(clock.scene(start).is_none());
        clock.check_ambient(start, Some(Duration::from_secs(180)), 12);
        assert!(clock.watching_phone());
        let back = start + Duration::from_secs(10);
        clock.check_return(back, Some(Duration::ZERO));
        assert_eq!(clock.scene(back).unwrap().pose, BreakPose::Caught);
        assert!(clock.scene(back + Duration::from_secs(2)).is_none());
    }

    #[test]
    fn late_night_yawns_have_a_cooldown_and_manual_phone_has_a_grace_period() {
        let start = Instant::now();
        let mut clock = BreakClock::new(start);
        let later = start + Duration::from_secs(65);
        clock.check_ambient(later, Some(Duration::ZERO), 6);
        assert!(clock.scene(later).is_none());
        clock.check_ambient(later, Some(Duration::ZERO), 23);
        assert_eq!(clock.scene(later).unwrap().pose, BreakPose::Yawn);
        let after = later + Duration::from_secs(10);
        clock.check_ambient(after, Some(Duration::ZERO), 1);
        assert!(clock.scene(after).is_none());
        clock.start_phone(after, true);
        clock.check_return(after + Duration::from_millis(100), Some(Duration::ZERO));
        assert!(clock.watching_phone());
        clock.check_return(after + Duration::from_secs(12), None);
        assert!(!clock.watching_phone());
    }
}
