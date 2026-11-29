use crate::config::Config;

pub type ExitFn = Box<dyn FnMut(i32)>;

pub const FAST_FADE_MS: u64 = 260;
pub const SHAKE_MS: u64 = 470;
pub const AWAKE_FADE_MS: u64 = 320;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnlockResult {
    Correct,
    Wrong,
    Ignored,
}

pub struct Fade {
    pub start: u64,
    pub dur: u64,
}

pub struct Tick {
    pub dirty: bool,
    pub finished: bool,
}

pub struct LockState {
    pub cfg: Config,
    pub pwd: Vec<char>,
    pub status: String,
    pub status_bad: bool,
    pub attempts: u32,
    pub shake_start: Option<u64>,
    pub fade: Option<Fade>,
    pub exiting: bool,
    pub cooldown_until: u64,
    pub in_cooldown: bool,
    pub cooldown_shown: u64,
    pub emergency_hits: u32,
    pub awake: bool,
    pub awake_alpha: f32,
    awake_fade_from: f32,
    awake_fade_start: u64,
    pub last_activity: u64,
    exit: ExitFn,
}

impl LockState {
    pub fn new(cfg: Config, exit: ExitFn) -> LockState {
        LockState {
            cfg,
            pwd: Vec::new(),
            status: String::new(),
            status_bad: false,
            attempts: 0,
            shake_start: None,
            fade: None,
            exiting: false,
            cooldown_until: 0,
            in_cooldown: false,
            cooldown_shown: 0,
            emergency_hits: 0,
            awake: false,
            awake_alpha: 0.0,
            awake_fade_from: 0.0,
            awake_fade_start: 0,
            last_activity: 0,
            exit,
        }
    }

    pub fn cooldown_left(&self, now: u64) -> u64 {
        if self.cooldown_until > now {
            (self.cooldown_until - now + 999) / 1000
        } else {
            0
        }
    }

    pub fn is_locked_out(&self, now: u64) -> bool {
        self.cooldown_until > now
    }

    pub fn input(&mut self, ch: u32, now: u64) -> bool {
        if self.exiting || !self.awake || self.is_locked_out(now) {
            return false;
        }
        match ch {
            8 => self.pwd.pop().is_some(),
            13 | 10 => {
                self.try_unlock(now);
                true
            }
            c if c >= 32 && c != 127 => {
                if self.pwd.len() < 128 {
                    if let Some(ch) = char::from_u32(c) {
                        if !ch.is_control() {
                            self.pwd.push(ch);
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    pub fn try_unlock(&mut self, now: u64) -> UnlockResult {
        if self.exiting {
            return UnlockResult::Ignored;
        }
        if !self.awake {
            return UnlockResult::Ignored;
        }
        if self.is_locked_out(now) {
            return UnlockResult::Ignored;
        }
        let entered: String = self.pwd.iter().collect();
        if self.cfg.verify_password(&entered) {
            self.status.clear();
            self.status_bad = false;
            self.begin_exit(now, false);
            UnlockResult::Correct
        } else {
            self.attempts += 1;
            self.pwd.clear();
            self.shake_start = Some(now);
            self.status = format!("密码不正确，请重试（第 {} 次）", self.attempts);
            self.status_bad = true;
            if self.cfg.max_attempts > 0 && self.attempts % self.cfg.max_attempts == 0 {
                self.in_cooldown = true;
                self.cooldown_until = now + self.cfg.cooldown_seconds as u64 * 1000;
                self.cooldown_shown = self.cfg.cooldown_seconds as u64;
                self.status = format!("尝试次数过多，请等待 {} 秒", self.cooldown_shown);
            }
            UnlockResult::Wrong
        }
    }

    pub fn begin_exit(&mut self, now: u64, fast: bool) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        let dur = if fast {
            FAST_FADE_MS
        } else {
            self.cfg.fade_ms as u64
        };
        self.fade = Some(Fade {
            start: now,
            dur: dur.max(1),
        });
        self.status.clear();
        self.status_bad = false;
    }

    pub fn emergency(&mut self, now: u64) {
        self.emergency_hits += 1;
        if self.emergency_hits >= 2 {
            (self.exit)(0);
            return;
        }
        self.begin_exit(now, true);
    }

    pub fn fade_alpha(&self, now: u64) -> Option<u8> {
        self.fade.as_ref().map(|f| {
            let e = now.saturating_sub(f.start);
            if e >= f.dur {
                0
            } else {
                255 - ((255 * e) / f.dur.max(1)) as u8
            }
        })
    }

    pub fn shake_offset(&self, now: u64, scale: f32) -> i32 {
        match self.shake_start {
            Some(t0) => {
                let e = now.saturating_sub(t0);
                if e >= SHAKE_MS {
                    0
                } else {
                    let f = 1.0 - (e as f32 / SHAKE_MS as f32);
                    let amp = 15.0 * f * scale.max(1.0);
                    ((e as f32 * 0.06).sin() * amp) as i32
                }
            }
            None => 0,
        }
    }

    pub fn update_awake(&mut self, now: u64) {
        let target = if self.awake { 1.0 } else { 0.0 };
        let p = (now.saturating_sub(self.awake_fade_start) as f32 / AWAKE_FADE_MS as f32)
            .clamp(0.0, 1.0);
        self.awake_alpha = (self.awake_fade_from + (target - self.awake_fade_from) * p)
            .clamp(0.0, 1.0);
    }

    pub fn wake(&mut self, now: u64) -> bool {
        if self.exiting {
            return false;
        }
        self.update_awake(now);
        self.last_activity = now;
        if !self.awake {
            self.awake = true;
            self.awake_fade_from = self.awake_alpha;
            self.awake_fade_start = now;
            return true;
        }
        false
    }

    pub fn sleep(&mut self, now: u64) {
        if !self.awake {
            return;
        }
        self.update_awake(now);
        self.awake = false;
        self.awake_fade_from = self.awake_alpha;
        self.awake_fade_start = now;
        // 防窥：回到静默时清掉半截密码和错误提示，
        // 否则下一个人一碰鼠标就能看到上一个人输了几位、甚至按回车替他试。
        self.pwd.clear();
        self.status.clear();
        self.status_bad = false;
        self.shake_start = None;
    }

    pub fn tick(&mut self, now: u64) -> Tick {
        let mut dirty = false;
        let mut finished = false;

        let alpha_before = self.awake_alpha;
        self.update_awake(now);
        if self.awake && self.cfg.awake_timeout_seconds > 0 {
            let timeout_ms = self.cfg.awake_timeout_seconds as u64 * 1000;
            if now.saturating_sub(self.last_activity) >= timeout_ms {
                self.sleep(now);
                dirty = true;
            }
        }

        if self.in_cooldown {
            if now >= self.cooldown_until {
                self.in_cooldown = false;
                self.cooldown_until = 0;
                self.status.clear();
                self.status_bad = false;
                self.attempts = 0;
                dirty = true;
            } else {
                let secs = self.cooldown_left(now);
                if secs != self.cooldown_shown {
                    self.cooldown_shown = secs;
                    self.status = format!("尝试次数过多，请等待 {} 秒", secs);
                    self.status_bad = true;
                    dirty = true;
                }
            }
        }

        if let Some(t0) = self.shake_start {
            if now.saturating_sub(t0) > SHAKE_MS {
                self.shake_start = None;
                dirty = true;
            } else {
                dirty = true;
            }
        }

        if let Some(f) = &self.fade {
            if now.saturating_sub(f.start) >= f.dur {
                finished = true;
            }
        }

        // 唤醒区还在淡入/淡出时持续重绘；最后一步（正好到达 1.0 / 0.0）也要重绘，
        // 否则画面会永远停在上一步的 ~90% 透明度上。
        let target = if self.awake { 1.0 } else { 0.0 };
        if (self.awake_alpha - target).abs() > 0.002
            || (self.awake_alpha - alpha_before).abs() > 0.0005
        {
            dirty = true;
        }

        Tick { dirty, finished }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn cfg() -> Config {
        Config::with_password("1234")
    }

    fn recorder() -> (Rc<RefCell<Vec<i32>>>, ExitFn) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        (log, Box::new(move |code| l.borrow_mut().push(code)))
    }

    #[test]
    fn wrong_attempts_accumulate() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(0);
        for i in 1..=3u32 {
            let t = i as u64 * 1000;
            s.wake(t);
            s.pwd = "0000".chars().collect();
            let r = s.try_unlock(t);
            assert_eq!(r, UnlockResult::Wrong);
            assert_eq!(s.attempts, i);
            assert!(s.status.contains(&format!("第 {} 次", i)));
            assert!(s.pwd.is_empty());
        }
        assert!(!s.exiting);
    }

    #[test]
    fn cooldown_expires_and_resets() {
        let mut c = cfg();
        c.max_attempts = 2;
        c.cooldown_seconds = 10;
        let (_log, exit) = recorder();
        let mut s = LockState::new(c, exit);
        s.wake(0);

        for t in [0u64, 100] {
            s.wake(t);
            s.pwd = "x".chars().collect();
            assert_eq!(s.try_unlock(t), UnlockResult::Wrong);
        }
        assert!(s.in_cooldown);
        assert!(s.is_locked_out(5_000));

        assert!(!s.input('5' as u32, 5_000));
        assert!(s.pwd.is_empty());

        let tick = s.tick(10_099);
        assert!(s.in_cooldown, "cooldown must not end early");
        assert!(tick.dirty);

        let tick = s.tick(10_100);
        assert!(!s.in_cooldown);
        assert_eq!(s.attempts, 0);
        assert!(tick.dirty);

        assert!(s.input('5' as u32, 10_100));
        assert_eq!(s.pwd.len(), 1);
    }

    #[test]
    fn correct_password_starts_fade() {
        let (log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(900);
        s.pwd = "1234".chars().collect();
        assert_eq!(s.try_unlock(1_000), UnlockResult::Correct);
        assert!(s.exiting);
        assert_eq!(s.fade_alpha(1_000), Some(255));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn emergency_first_press_fades_second_forces_exit() {
        let (log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.emergency(0);
        assert!(s.exiting);
        assert_eq!(s.emergency_hits, 1);
        assert!(log.borrow().is_empty());

        s.emergency(50);
        assert_eq!(s.emergency_hits, 2);
        assert_eq!(*log.borrow(), vec![0]);
    }

    #[test]
    fn fade_progresses_and_finishes() {
        let (_log, exit) = recorder();
        let mut c = cfg();
        c.fade_ms = 400;
        let mut s = LockState::new(c, exit);
        s.begin_exit(1_000, false);
        assert_eq!(s.fade_alpha(1_000), Some(255));
        assert_eq!(s.fade_alpha(1_200), Some(128));
        assert_eq!(s.fade_alpha(1_399), Some(1));
        assert!(!s.tick(1_399).finished);
        assert!(s.tick(1_400).finished);
    }

    #[test]
    fn input_ignored_while_exiting() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(0);
        s.begin_exit(0, true);
        assert!(!s.input('1' as u32, 10));
        assert_eq!(s.try_unlock(10), UnlockResult::Ignored);
    }

    // ---- 静默 / 唤醒两态 ----

    #[test]
    fn starts_silent() {
        let (_log, exit) = recorder();
        let s = LockState::new(cfg(), exit);
        assert!(!s.awake);
        assert_eq!(s.awake_alpha, 0.0_f32);
    }

    #[test]
    fn wake_fades_in_and_caps_at_one() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        assert!(s.wake(1_000));
        assert!(s.awake);

        s.tick(1_160);
        assert!(
            s.awake_alpha > 0.2 && s.awake_alpha < 0.8,
            "alpha mid fade = {}",
            s.awake_alpha
        );

        s.tick(1_400);
        assert_eq!(s.awake_alpha, 1.0);
        s.tick(1_900);
        assert_eq!(s.awake_alpha, 1.0, "must stay at 1.0");
    }

    #[test]
    fn timeout_fades_back_to_silent() {
        let mut c = cfg();
        c.awake_timeout_seconds = 15;
        let (_log, exit) = recorder();
        let mut s = LockState::new(c, exit);

        s.wake(0);
        s.tick(1_000);
        assert!(s.awake);
        assert_eq!(s.awake_alpha, 1.0);

        s.tick(14_000);
        assert!(s.awake, "still inside the 15s window");

        s.tick(15_000);
        assert!(!s.awake, "timeout at 15s");
        assert!(s.awake_alpha > 0.5, "just started fading out");

        s.tick(15_160);
        assert!(s.awake_alpha > 0.0 && s.awake_alpha < 1.0);

        s.tick(15_400);
        assert_eq!(s.awake_alpha, 0.0, "faded back to silent");
    }

    #[test]
    fn zero_timeout_never_sleeps() {
        let mut c = cfg();
        c.awake_timeout_seconds = 0;
        let (_log, exit) = recorder();
        let mut s = LockState::new(c, exit);
        s.wake(0);
        s.tick(600_000);
        assert!(s.awake);
    }

    #[test]
    fn silent_state_rejects_password_input() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);

        assert!(!s.input('1' as u32, 100));
        assert!(s.pwd.is_empty());

        // 即使内部有完整密码，静默态也不能直接解锁
        s.pwd = "1234".chars().collect();
        assert_eq!(s.try_unlock(200), UnlockResult::Ignored);
        assert!(!s.exiting);

        // 唤醒之后才接受输入
        s.pwd.clear();
        s.wake(300);
        s.tick(400);
        assert!(s.input('9' as u32, 500));
        assert_eq!(s.pwd.len(), 1);
    }

    #[test]
    fn final_fade_in_step_still_repaints() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(0);
        let t = s.tick(AWAKE_FADE_MS - 1);
        assert!(t.dirty, "still fading must repaint");
        let t = s.tick(AWAKE_FADE_MS);
        assert_eq!(s.awake_alpha, 1.0);
        assert!(t.dirty, "the exact 1.0 frame must be rendered too");
        let t = s.tick(AWAKE_FADE_MS + 100);
        assert!(!t.dirty, "settled state should not repaint");
    }

    #[test]
    fn sleep_clears_password_buffer_and_status() {
        let mut c = cfg();
        c.awake_timeout_seconds = 15;
        let (_log, exit) = recorder();
        let mut s = LockState::new(c, exit);

        s.wake(0);
        s.tick(400);
        assert!(s.input('1' as u32, 500));
        assert!(s.input('2' as u32, 501));
        assert!(s.input('3' as u32, 502));
        s.status = "密码不正确".to_string();
        s.status_bad = true;

        s.sleep(600);
        assert!(s.pwd.is_empty(), "half typed password must be cleared");
        assert!(s.status.is_empty());
        assert!(!s.status_bad);

        // 再次唤醒也看不到残留
        s.wake(700);
        s.tick(800);
        assert!(s.pwd.is_empty());
    }
}
