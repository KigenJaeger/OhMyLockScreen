use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::config::{key_to_vk, Hotkey};

pub const WM_APP_EMERGENCY: u32 = WM_APP + 11;
pub const WM_APP_WAKE: u32 = WM_APP + 12;

/// 两次唤醒消息之间至少隔这么久，按住按键时不会刷爆消息队列。
pub const WAKE_GAP_MS: u64 = 50;
static LAST_WAKE: AtomicU64 = AtomicU64::new(0);

/// 节流：同一个 50ms 窗口里只发一次唤醒；now 用 GetTickCount64。
pub fn should_send_wake(now: u64, last: &AtomicU64) -> bool {
    let prev = last.load(Ordering::Relaxed);
    if prev != 0 && now.saturating_sub(prev) < WAKE_GAP_MS {
        return false;
    }
    last.store(now, Ordering::Relaxed);
    true
}

unsafe fn post_wake(hwnd: HWND, vk: u32) {
    // 把虚拟键一起带过去：主线程据此认出“唤醒的那一下按键”，
    // 不让它自己产生的字符进密码框（空格键唤醒不会被填成一个空格）。
    let _ = PostMessageW(hwnd, WM_APP_WAKE, WPARAM(vk as usize), LPARAM(0));
}

static HWND_TARGET: AtomicIsize = AtomicIsize::new(0);
static mut HOOK: HHOOK = HHOOK(std::ptr::null_mut());

// 自定义紧急快捷键（来自配置）
static CUSTOM_CTRL: AtomicBool = AtomicBool::new(false);
static CUSTOM_ALT: AtomicBool = AtomicBool::new(false);
static CUSTOM_SHIFT: AtomicBool = AtomicBool::new(false);
static CUSTOM_VK: AtomicU32 = AtomicU32::new(0);

/// 一次按键只触发一次；松开按键后重新武装。
/// （旧实现在 swap(true) 之后永不复位，导致第二次按键无效。）
pub struct EmergencyGate {
    sent: AtomicBool,
}

impl EmergencyGate {
    pub const fn new() -> Self {
        EmergencyGate {
            sent: AtomicBool::new(false),
        }
    }

    pub fn trigger(&self) -> bool {
        !self.sent.swap(true, Ordering::SeqCst)
    }

    pub fn release(&self) {
        self.sent.store(false, Ordering::SeqCst);
    }
}

static GATE: EmergencyGate = EmergencyGate::new();

/// 测试/演示用的静默模式：挂钩子但不拦任何键、不发唤醒消息。
static PASSIVE: AtomicBool = AtomicBool::new(false);

pub unsafe fn install(hwnd: HWND, hotkey: &Hotkey) -> bool {
    install_with(hwnd, hotkey, false)
}

pub unsafe fn install_with(hwnd: HWND, hotkey: &Hotkey, passive: bool) -> bool {
    PASSIVE.store(passive, Ordering::SeqCst);
    HWND_TARGET.store(hwnd.0 as isize, Ordering::SeqCst);
    CUSTOM_CTRL.store(hotkey.ctrl, Ordering::SeqCst);
    CUSTOM_ALT.store(hotkey.alt, Ordering::SeqCst);
    CUSTOM_SHIFT.store(hotkey.shift, Ordering::SeqCst);
    CUSTOM_VK.store(key_to_vk(&hotkey.key).unwrap_or(0), Ordering::SeqCst);
    GATE.release();

    let hmod = match GetModuleHandleW(None) {
        Ok(h) => h,
        Err(_) => return false,
    };
    match SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_proc), HINSTANCE(hmod.0), 0) {
        Ok(h) => {
            HOOK = h;
            true
        }
        Err(_) => false,
    }
}

pub unsafe fn uninstall() {
    if !HOOK.0.is_null() {
        let _ = UnhookWindowsHookEx(HOOK);
        HOOK = HHOOK(std::ptr::null_mut());
    }
}

#[inline]
pub fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}



fn is_emergency(vk: i32) -> bool {
    let ctrl = down(VK_CONTROL);
    let alt = down(VK_MENU);
    let shift = down(VK_SHIFT);

    // 写死的最终逃生门，永远有效
    if vk == VK_Q.0 as i32 && ctrl && alt && shift {
        return true;
    }

    // 配置里的自定义紧急快捷键
    let custom_vk = CUSTOM_VK.load(Ordering::SeqCst) as i32;
    if custom_vk != 0
        && vk == custom_vk
        && ctrl == CUSTOM_CTRL.load(Ordering::SeqCst)
        && alt == CUSTOM_ALT.load(Ordering::SeqCst)
        && shift == CUSTOM_SHIFT.load(Ordering::SeqCst)
    {
        return true;
    }

    false
}

fn is_emergency_key(vk: i32) -> bool {
    vk == VK_Q.0 as i32 || vk == CUSTOM_VK.load(Ordering::SeqCst) as i32
}

fn is_blocked(vk: i32) -> bool {
    let alt = down(VK_MENU);
    let ctrl = down(VK_CONTROL);
    let shift = down(VK_SHIFT);

    if vk == VK_LWIN.0 as i32 || vk == VK_RWIN.0 as i32 {
        return true;
    }
    if alt
        && (vk == VK_TAB.0 as i32
            || vk == VK_ESCAPE.0 as i32
            || vk == VK_F4.0 as i32
            || vk == VK_SPACE.0 as i32)
    {
        return true;
    }
    if ctrl && vk == VK_ESCAPE.0 as i32 {
        return true;
    }
    if ctrl && shift && vk == VK_ESCAPE.0 as i32 {
        return true;
    }
    false
}

unsafe extern "system" fn kb_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if PASSIVE.load(Ordering::SeqCst) {
        // 静默验证模式：不拦键、不唤醒，完全不打扰正在用电脑的人
        return CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam);
    }
    if code == 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as i32;
        let is_up = wparam.0 == WM_KEYUP as usize || wparam.0 == WM_SYSKEYUP as usize;

        if is_up && is_emergency_key(vk) {
            // 松开后重新武装，允许下一次按键再次触发（第二次可强制退出）
            GATE.release();
            return LRESULT(1);
        }

        if !is_up && is_emergency(vk) {
            if GATE.trigger() {
                let hwnd = HWND(HWND_TARGET.load(Ordering::SeqCst) as *mut core::ffi::c_void);
                let _ = PostMessageW(hwnd, WM_APP_EMERGENCY, WPARAM(0), LPARAM(0));
            }
            return LRESULT(1);
        }

        // 钩子级别的唤醒：不依赖窗口焦点，任何物理按键（包括被拦截的 Win/Alt+Tab）都算“有操作”。
        if !is_up && should_send_wake(GetTickCount64(), &LAST_WAKE) {
            post_wake(
                HWND(HWND_TARGET.load(Ordering::SeqCst) as *mut core::ffi::c_void),
                vk as u32,
            );
        }

        if is_blocked(vk) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(HHOOK(std::ptr::null_mut()), code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_gate_throttles_repeats() {
        let last = AtomicU64::new(0);
        assert!(should_send_wake(1_000, &last), "first press wakes");
        assert!(!should_send_wake(1_010, &last), "10ms later is throttled");
        assert!(!should_send_wake(1_049, &last), "49ms later is throttled");
        assert!(should_send_wake(1_050, &last), "50ms later wakes again");
        assert!(should_send_wake(5_000, &last), "long pause wakes");
    }

    #[test]
    fn gate_rearms_after_release() {
        let gate = EmergencyGate::new();
        assert!(gate.trigger(), "first press fires");
        assert!(!gate.trigger(), "holding the key must not spam");
        gate.release();
        assert!(gate.trigger(), "after key up the next press fires again");
    }
}
