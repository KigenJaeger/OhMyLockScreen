use crate::config::Config;

pub type ExitFn = Box<dyn FnMut(i32)>;

pub const FAST_FADE_MS: u64 = 200;
pub const SHAKE_MS: u64 = 470;
/// 唤醒淡入 280ms（进入 220–350ms）。
pub const AWAKE_FADE_MS: u64 = 280;
/// 回到静默淡出 180ms（退出 150–220ms，退出比进入快）。
pub const AWAKE_FADE_OUT_MS: u64 = 180;

/// Muse 标准缓动 `cubic-bezier(0.2, 0, 0, 1)` 的精确数值近似。
/// 进入/退出都不用过冲回弹的弹簧，统一用这条减速曲线：起步快、尾段柔和收束。
/// p <= 0 返回 0，p >= 1 收束到 1；单调不回弹。
pub fn muse_ease(p: f32) -> f32 {
    if !p.is_finite() || p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    // x(u) = 3(1-u)^2 u * 0.2 + u^3，y(u) = 3(1-u)u^2 + u^3
    let x_at = |u: f32| {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * 0.2 + u * u * u
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..24 {
        let mid = (lo + hi) * 0.5;
        if x_at(mid) < p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let u = (lo + hi) * 0.5;
    let inv = 1.0 - u;
    let y = 3.0 * inv * u * u + u * u * u;
    y.clamp(0.0, 1.0)
}

/// 开关/指示器专用弹簧阶跃（阻尼比 0.85，允许极轻微过冲），这段时间函数只用于开关。
pub fn toggle_spring(p: f32) -> f32 {
    if !p.is_finite() || p <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    let zeta = 0.85_f32;
    let wd = (1.0 - zeta * zeta).sqrt();
    let wt = 7.0 * p;
    let raw = 1.0
        - (-zeta * wt).exp() * ((wd * wt).cos() + (zeta / wd) * (wd * wt).sin());
    raw.clamp(0.0, 1.04)
}

/// 唤醒锁屏的那一下按键只负责唤醒，不写进密码（和 Windows 锁屏一致）。
/// 同一个按键产生的 WM_CHAR 紧跟着唤醒消息到达，所以这个窗口不用长；
/// 留 250ms 是给系统卡顿的余量，真实输入会立刻把防区消费掉。
pub const CHAR_SWALLOW_MS: u64 = 250;

/// 这个虚拟键按下后是否会产生一个可见字符（即会跟一条 WM_CHAR）。
/// 只有这类键才需要在唤醒时吞掉它自己产生的字符；
/// Shift/Ctrl/方向键/F 键不产生字符，不设防，免得更快输入的字符被误吞。
pub fn key_types_char(vk: u32) -> bool {
    matches!(
        vk,
        0x20        // 空格
        | 0x09 | 0x0D // Tab / Enter
        | 0x30..=0x39 // 0-9
        | 0x41..=0x5A // A-Z
        | 0x60..=0x6F // 小键盘
        | 0xBA..=0xC0 // 标点
        | 0xDB..=0xDE // 标点
    )
}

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
    /// 到这一刻为止，吞掉唤醒按键自己产生的那个字符（0 = 不设防）
    swallow_char_until: u64,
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
            swallow_char_until: 0,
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
        // 空格在锁屏里只负责唤醒，永远不占密码位（不画圆点）。
        if ch == 0x20 {
            return false;
        }
        // 唤醒锁屏的那一下按键（比如字母）只负责唤醒，不进密码。
        if self.swallow_char_until != 0 {
            let until = self.swallow_char_until;
            self.swallow_char_until = 0;
            if now <= until && self.pwd.is_empty() {
                return false;
            }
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
                // 解锁淡出也用标准曲线：开始快、尾段平稳落底；未到时长前至少留 1 防止提前硬切。
                let p = e as f32 / f.dur as f32;
                let a = (255.0 * (1.0 - muse_ease(p))).round() as u8;
                a.max(1)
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
                    // 弹簧式余振：衰减振荡，尾段自然停住而不是突然归零。
                    let f = e as f32 / SHAKE_MS as f32;
                    let decay = (-4.6 * f).exp();
                    let wave = (f * std::f32::consts::TAU * 2.4).sin();
                    let amp = 13.0 * scale.max(1.0);
                    (wave * decay * amp) as i32
                }
            }
            None => 0,
        }
    }

    pub fn update_awake(&mut self, now: u64) {
        let target = if self.awake { 1.0 } else { 0.0 };
        let dur = if self.awake {
            AWAKE_FADE_MS
        } else {
            AWAKE_FADE_OUT_MS
        };
        let p = (now.saturating_sub(self.awake_fade_start) as f32 / dur as f32).clamp(0.0, 1.0);
        // 进入慢 (280ms)、退出快 (180ms)，统一 cubic-bezier(0.2,0,0,1)，无过冲回弹。
        let k = muse_ease(p);
        self.awake_alpha = (self.awake_fade_from + (target - self.awake_fade_from) * k)
            .clamp(0.0, 1.0);
    }

    /// 键盘唤醒：按键既算“有操作”，又不该把唤醒它的那个字符写进密码。
    pub fn wake_from_key(&mut self, now: u64, vk: u32) -> bool {
        let woke = self.wake(now);
        // 空格本来就不进密码，不用设防；否则防区会误吞唤醒后真正输入的第一个字。
        if woke && vk != 0x20 && key_types_char(vk) {
            self.swallow_char_until = now.saturating_add(CHAR_SWALLOW_MS);
        }
        woke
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
        self.swallow_char_until = 0;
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
            || self.awake_alpha != alpha_before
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
    fn waking_key_does_not_enter_password() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        // 用户习惯：敲空格唤醒，然后开始输密码
        assert!(s.wake_from_key(1_000, 0x20), "VK_SPACE wakes");
        assert!(
            !s.input(0x20, 1_002),
            "the space that woke the screen must not become a password char"
        );
        assert!(s.pwd.is_empty(), "no leftover space in the password");
        assert!(s.input('1' as u32, 1_120), "typing right after wake works");
        assert_eq!(s.pwd.len(), 1);
    }

    #[test]
    fn mouse_wake_never_swallows_typing() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(1_000);
        assert!(s.input('a' as u32, 1_002), "mouse wake must not eat the first char");
        assert_eq!(s.pwd.len(), 1);
    }

    #[test]
    fn space_is_never_a_password_char() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.wake(1_000);
        assert!(s.input('a' as u32, 1_100));
        assert!(!s.input(0x20, 1_150), "space must never take a slot");
        assert_eq!(s.pwd, vec!['a']);
        assert!(!s.input(0x20, 1_900), "still ignored long after waking");
        assert_eq!(s.pwd, vec!['a']);
    }

    #[test]
    fn non_typing_key_wake_does_not_eat_next_char() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        // VK_SHIFT 不会产生字符，不该设防
        assert!(s.wake_from_key(1_000, 0x10));
        assert!(s.input('a' as u32, 1_050));
        assert_eq!(s.pwd.len(), 1);
    }

    #[test]
    fn only_char_producing_keys_are_guarded() {
        for vk in [0x20u32, 0x41, 0x31, 0x0D, 0x09, 0xBB] {
            assert!(key_types_char(vk), "vk 0x{vk:X} should be guarded");
        }
        for vk in [0x10u32, 0x11, 0x12, 0x1B, 0x25, 0x26, 0x27, 0x28, 0x70, 0x0D + 100] {
            assert!(!key_types_char(vk), "vk 0x{vk:X} should not be guarded");
        }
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
        // 标准减速曲线：前 100ms 已经淡掉一大半，中点明显快于线性。
        let early = s.fade_alpha(1_100).unwrap();
        assert!(early < 170, "early fade should be fast, got {early}");
        let mid = s.fade_alpha(1_200).unwrap();
        assert!(mid < 70, "mid fade should be well below linear 128, got {mid}");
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
    fn muse_ease_matches_standard_curve_without_overshoot() {
        assert_eq!(muse_ease(0.0), 0.0);
        assert_eq!(muse_ease(1.0), 1.0);
        assert_eq!(muse_ease(-1.0), 0.0);
        assert_eq!(muse_ease(2.0), 1.0);
        assert_eq!(muse_ease(f32::NAN), 0.0);
        // cubic-bezier(0.2,0,0,1)：起步快、尾段收束，中点远高于线性，但永不超过 1。
        let mid = muse_ease(0.5);
        assert!(mid > 0.85 && mid < 1.0, "mid = {mid}");
        let mut prev = 0.0_f32;
        for i in 1..=100 {
            let v = muse_ease(i as f32 / 100.0);
            assert!((0.0..=1.0).contains(&v), "out of range at {i}: {v}");
            assert!(v + 1e-4 >= prev, "not monotonic at {i}: {prev} -> {v}");
            prev = v;
        }
        // 开关弹簧：允许极轻微过冲（阻尼比 0.85），但幅度很小。
        let peak = (0..=100)
            .map(|i| toggle_spring(i as f32 / 100.0))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak <= 1.04, "toggle spring peak = {peak}");
        assert_eq!(toggle_spring(1.0), 1.0);
    }

    #[test]
    fn shake_is_damped_spring_and_settles() {
        let (_log, exit) = recorder();
        let mut s = LockState::new(cfg(), exit);
        s.shake_start = Some(1_000);
        let early = s.shake_offset(1_040, 1.0);
        let mid = s.shake_offset(1_200, 1.0).abs();
        assert!(early.abs() > 0, "shake should move right after wrong password");
        assert!(mid < 13, "amplitude should decay ({mid})");
        assert_eq!(s.shake_offset(1_000 + SHAKE_MS, 1.0), 0);
        assert_eq!(s.shake_offset(2_000, 1.0), 0);
    }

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

        s.tick(1_080);
        assert!(
            s.awake_alpha > 0.2 && s.awake_alpha < 0.8,
            "alpha mid fade = {}",
            s.awake_alpha
        );

        s.tick(1_279);
        assert!(s.awake_alpha < 1.0, "enter fade lasts 280ms");
        s.tick(1_280);
        assert_eq!(s.awake_alpha, 1.0);
        s.tick(1_900);
        assert_eq!(s.awake_alpha, 1.0, "must stay at 1.0");

        // 退出更快：180ms 就结束（打开慢、关闭快）。
        s.sleep(3_000);
        s.tick(3_100);
        assert!(s.awake_alpha > 0.0 && s.awake_alpha < 1.0, "mid exit = {}", s.awake_alpha);
        s.tick(3_180);
        assert_eq!(s.awake_alpha, 0.0, "exit fade lasts 180ms");
        assert_eq!(AWAKE_FADE_MS, 280);
        assert_eq!(AWAKE_FADE_OUT_MS, 180);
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
