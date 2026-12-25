use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, HWND, RECT, SYSTEMTIME};
use windows::Win32::Graphics::Gdi::{DeleteObject, InvalidateRect, HDC, HFONT, HGDIOBJ};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{UnregisterHotKey, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::Config;
use crate::state::{ExitFn, LockState};
use crate::{gfx, hook, ui};

pub const HOTKEY_ID: i32 = 0x4C51;
pub const HOTKEY_ID_FIXED: i32 = 0x4C52;

#[derive(Clone, Copy)]
pub struct ScreenArea {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

const WEEKDAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

pub struct Fonts {
    pub time: HFONT,
    pub date: HFONT,
    pub name: HFONT,
    pub body: HFONT,
    pub small: HFONT,
    pub tiny: HFONT,
    pub avatar: HFONT,
    pub arrow: HFONT,
}

impl Fonts {
    pub unsafe fn new(s: f32) -> Fonts {
        Fonts {
            time: gfx::create_font((104.0 * s) as i32, 300, "Segoe UI Light"),
            date: gfx::create_font((28.0 * s) as i32, 400, "Microsoft YaHei UI"),
            name: gfx::create_font((17.0 * s) as i32, 500, "Microsoft YaHei UI"),
            body: gfx::create_font((17.0 * s) as i32, 400, "Microsoft YaHei UI"),
            small: gfx::create_font((14.0 * s) as i32, 400, "Microsoft YaHei UI"),
            tiny: gfx::create_font((12.0 * s) as i32, 400, "Microsoft YaHei UI"),
            avatar: gfx::create_font((42.0 * s) as i32, 400, "Segoe UI Semibold"),
            arrow: gfx::create_font((22.0 * s) as i32, 400, "Segoe UI Symbol"),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in [
                self.time, self.date, self.name, self.body, self.small, self.tiny, self.avatar,
                self.arrow,
            ] {
                let _ = DeleteObject(HGDIOBJ(f.0));
            }
        }
    }
}

pub struct App {
    pub hwnd: HWND,
    pub state: LockState,
    pub notice: Option<String>,
    pub quiet: bool,
    last_state_line: String,
    pub vw: i32,
    pub vh: i32,
    pub primary: RECT,
    pub scale: f32,
    pub bg: gfx::Bitmap,
    pub avatar: Option<gfx::Bitmap>,
    pub login_layer: Option<gfx::Bitmap>,
    pub frame: Option<gfx::Bitmap>,
    pub login_rect: RECT,
    pub dirty_rect: Option<RECT>,
    pub fonts: Fonts,
    pub caret_on: bool,
    pub last_blink: u64,
    pub clock: String,
    pub date: String,
    pub last_second: u16,
    pub last_topmost: u64,
    pub last_focus: u64,
    pub panic_since: Option<u64>,
    pub dirty: bool,
    pub timer_ms: u32,
    pub start: Instant,
}

impl App {
    pub fn new(
        hwnd: HWND,
        cfg: Config,
        notice: Option<String>,
        exe_dir: &Path,
        screen: ScreenArea,
        monitor: RECT,
        quiet: bool,
    ) -> Option<App> {
        unsafe {
            if screen.w <= 0 || screen.h <= 0 {
                return None;
            }

            let mut dpi = GetDpiForWindow(hwnd);
            if dpi == 0 {
                dpi = 96;
            }
            let scale = (dpi as f32 / 96.0).clamp(1.0, 3.0);

            let primary = RECT {
                left: monitor.left - screen.x,
                top: monitor.top - screen.y,
                right: monitor.right - screen.x,
                bottom: monitor.bottom - screen.y,
            };

            let wall = cfg
                .wallpaper_path(exe_dir)
                .and_then(|p| gfx::load_wallpaper(&p));
            let bg = gfx::build_background(screen.w, screen.h, wall.as_ref())?;
            drop(wall);

            let avatar_bmp = {
                let raw = cfg.avatar.trim();
                if raw.is_empty() {
                    None
                } else {
                    let pb = PathBuf::from(raw);
                    let pb = if pb.is_absolute() { pb } else { exe_dir.join(pb) };
                    gfx::load_avatar(&pb)
                }
            };

            let (login_rect, login_layer) = {
                let s = scale;
                let pw = primary.right - primary.left;
                let ph = primary.bottom - primary.top;
                let cx = primary.left + pw / 2;
                let avatar_r = (52.0 * s) as i32;
                let avatar_cy = primary.top + (ph as f32 * 0.40) as i32;
                let top = (avatar_cy - avatar_r - (70.0 * s) as i32).max(0);
                let w = (620.0 * s) as i32;
                let h = (480.0 * s) as i32;
                let left = (cx - w / 2).max(0);
                let right = (cx + w / 2).min(screen.w);
                let bottom = (top + h).min(screen.h);
                let rect = RECT {
                    left,
                    top,
                    right,
                    bottom,
                };
                let layer = gfx::Bitmap::new(right - left, bottom - top);
                (rect, layer)
            };

            let exit: ExitFn = Box::new(|code| {
                crate::log_event("exit: forced by repeated emergency press");
                std::process::exit(code);
            });

            let state = LockState::new(cfg, exit);

            let mut app = App {
                hwnd,
                state,
                notice,
                quiet,
                last_state_line: String::new(),
                vw: screen.w,
                vh: screen.h,
                primary,
                scale,
                bg,
                avatar: avatar_bmp,
                login_layer,
                frame: gfx::Bitmap::new(screen.w, screen.h),
                login_rect,
                dirty_rect: None,
                fonts: Fonts::new(scale),
                caret_on: true,
                last_blink: 0,
                clock: String::new(),
                date: String::new(),
                last_second: 999,
                last_topmost: 0,
                last_focus: 0,
                panic_since: None,
                dirty: true,
                timer_ms: 16,
                start: Instant::now(),
            };
            app.refresh_clock(&GetLocalTime());
            // 双缓冲的初始帧：保证第一次 WM_PRINT / WM_PAINT 就有完整内容
            if let Some(frame) = &app.frame {
                app.draw(frame.dc);
            }
            app.last_topmost = app.now();
            app.last_focus = app.now();
            Some(app)
        }
    }

    pub fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// 刷新显示用字符串；返回 true 表示时钟/日期文字真的变了（需要重绘）。
    fn refresh_clock(&mut self, st: &SYSTEMTIME) -> bool {
        let clock = if self.state.cfg.clock_24h {
            format!("{:02}:{:02}", st.wHour, st.wMinute)
        } else {
            let h12 = match st.wHour % 12 {
                0 => 12,
                h => h,
            };
            format!(
                "{}:{:02} {}",
                h12,
                st.wMinute,
                if st.wHour < 12 { "AM" } else { "PM" }
            )
        };
        let wd = WEEKDAYS[(st.wDayOfWeek as usize).min(6)];
        let date = format!("{}月{}日  星期{}", st.wMonth, st.wDay, wd);
        self.last_second = st.wSecond;
        if clock == self.clock && date == self.date {
            return false;
        }
        self.clock = clock;
        self.date = date;
        true
    }

    pub fn avatar_letter(&self) -> String {
        self.state
            .cfg
            .username
            .chars()
            .find(|c| !c.is_whitespace())
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "?".to_string())
    }

    /// 空闲时不要 60Hz 空转：只有淡入淡出/抖动才用 16ms，
    /// 唤醒态（光标闪烁、冷却倒计时）用 100ms，静默态 500ms 足够。
    fn desired_timer_ms(&self) -> u32 {
        if self.state.exiting
            || self.state.shake_start.is_some()
            || (self.state.awake_alpha > 0.002 && self.state.awake_alpha < 0.998)
        {
            16
        } else if self.state.awake {
            100
        } else {
            500
        }
    }

    pub fn tick(&mut self) {
        let now = self.now();

        let want = self.desired_timer_ms();
        if want != self.timer_ms {
            self.timer_ms = want;
            unsafe {
                let _ = SetTimer(self.hwnd, 1, want, None);
            }
        }

        unsafe {
            let st = GetLocalTime();
            if st.wSecond != self.last_second && self.refresh_clock(&st) {
                // 只显示到分钟：只有文字真的变了才整屏重绘（一分钟一次）
                self.mark_all();
            }

            // 光标只在“已唤醒 + 密码框里真的有字”时才闪，而且只让密码框那一小块失效
            if !self.state.exiting
                && self.state.awake
                && !self.state.pwd.is_empty()
                && now.saturating_sub(self.last_blink) >= 500
            {
                self.last_blink = now;
                self.caret_on = !self.caret_on;
                let l = ui::layout(self);
                self.union_dirty(l.box_rect);
            }

            let tick = self.state.tick(now);
            if tick.dirty {
                self.mark_login();
            }

            if let Some(alpha) = self.state.fade_alpha(now) {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), alpha, LWA_ALPHA);
            }

            if tick.finished {
                self.finish();
                return;
            }

            if now.saturating_sub(self.last_topmost) >= 700 {
                self.last_topmost = now;
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }

            // quiet 模式窗口停在屏幕外，绝不能抢焦点：否则用户正在打的字会掉进密码框。
            if !self.quiet && !self.state.exiting && now.saturating_sub(self.last_focus) >= 500 {
                self.last_focus = now;
                if GetForegroundWindow() != self.hwnd {
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }

            // quiet 模式是后台验证/演示用的：不读取真实键盘状态，
            // 避免把用户正在按的 Ctrl+Alt+Shift 当成“紧急退出”。
            if !self.state.exiting && !self.quiet {
                if hook::down(VK_CONTROL) && hook::down(VK_MENU) && hook::down(VK_SHIFT) {
                    match self.panic_since {
                        None => self.panic_since = Some(now),
                        Some(t0) => {
                            if now.saturating_sub(t0) >= 2500 {
                                self.panic_since = None;
                                self.emergency();
                            }
                        }
                    }
                } else {
                    self.panic_since = None;
                }
            }

            self.flush_dirty();
            self.write_state_probe();
        }
    }

    /// 测试用：设置了 OHMYLS_STATE_FILE 时，把当前状态写进文件，
    /// 脚本按状态判断“是否唤醒 / 密码框里有几个字”，不再用像素猜。
    pub fn write_state_probe(&mut self) {
        let path = match std::env::var_os("OHMYLS_STATE_FILE") {
            Some(p) => p,
            None => return,
        };
        let line = format!(
            "awake={} alpha={:.3} pwd={} exiting={}",
            if self.state.awake { 1 } else { 0 },
            self.state.awake_alpha,
            self.state.pwd.len(),
            if self.state.exiting { 1 } else { 0 }
        );
        if line == self.last_state_line {
            return;
        }
        let _ = std::fs::write(&path, &line);
        self.last_state_line = line;
    }

    pub fn input(&mut self, ch: u32) {
        let now = self.now();
        if self.state.input(ch, now) {
            self.mark_login();
            self.flush_dirty();
        }
    }

    fn union_dirty(&mut self, r: RECT) {
        self.dirty = true;
        self.dirty_rect = Some(match self.dirty_rect {
            None => r,
            Some(cur) => RECT {
                left: cur.left.min(r.left),
                top: cur.top.min(r.top),
                right: cur.right.max(r.right),
                bottom: cur.bottom.max(r.bottom),
            },
        });
    }

    pub fn mark_all(&mut self) {
        self.dirty = true;
        self.dirty_rect = None;
    }

    pub fn mark_login(&mut self) {
        let r = self.login_rect;
        self.union_dirty(r);
    }

    pub fn wake(&mut self) {
        self.wake_inner(0);
    }

    /// 键盘唤醒：vk 用来识别“唤醒锁屏的那一下按键”，
    /// 它自己产生的字符不能变成密码里的空格/字母。
    pub fn wake_key(&mut self, vk: u32) {
        self.wake_inner(vk);
    }

    fn wake_inner(&mut self, vk: u32) {
        let now = self.now();
        if vk == 0 {
            self.state.wake(now);
        } else {
            self.state.wake_from_key(now, vk);
        }
        // 已经唤醒时也要重绘：持续操作会重置超时，界面上的倒计时/光标不能冻住
        if self.state.awake {
            self.mark_login();
            // 不要等下一个 500ms 空闲 tick：按下键后登录区要立刻开始淡入
            self.flush_dirty();
            self.retimer(16);
        }
    }

    pub fn emergency(&mut self) {
        crate::log_event("emergency hotkey pressed");
        let now = self.now();
        self.state.emergency(now);
        self.mark_login();
    }

    pub fn begin_exit(&mut self, fast: bool) {
        let now = self.now();
        self.state.begin_exit(now, fast);
        self.mark_login();
    }

    pub fn finish(&mut self) {
        crate::log_event("exit: window closed");
        unsafe {
            hook::uninstall();
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID);
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_ID_FIXED);
            let _ = DestroyWindow(self.hwnd);
        }
    }

    pub fn shake_offset(&self) -> i32 {
        self.state.shake_offset(self.now(), self.scale)
    }

    /// 立刻把脏帧画进双缓冲并让窗口失效（WM_PAINT 只做呈现）。
    fn flush_dirty(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let rect = self.dirty_rect.take();
        self.render_frame();
        let ptr = rect.as_ref().map(|r| r as *const RECT);
        unsafe {
            let _ = InvalidateRect(self.hwnd, ptr, false);
        }
    }

    fn retimer(&mut self, ms: u32) {
        if self.timer_ms == ms {
            return;
        }
        self.timer_ms = ms;
        unsafe {
            let _ = SetTimer(self.hwnd, 1, ms, None);
        }
    }

    pub fn render_frame(&mut self) {
        if let Some(frame) = &self.frame {
            self.draw(frame.dc);
        }
    }

    pub fn draw(&self, hdc: HDC) {
        unsafe {
            ui::draw(self, hdc);
        }
    }
}
