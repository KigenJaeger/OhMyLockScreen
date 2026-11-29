#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod config;
mod gfx;
mod hook;
mod settings;
mod state;
mod ui;

use std::path::PathBuf;

use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use app::{ScreenArea, App, HOTKEY_ID, HOTKEY_ID_FIXED};
use config::Hotkey;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn log_event(msg: &str) {
    use std::io::Write;
    let dir = match std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        Some(d) => d,
        None => return,
    };
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}  {}\r\n",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, msg
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("runtime.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--lock") {
        unsafe {
            run_lock();
        }
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--autostart") {
        let on = matches!(
            args.get(i + 1).map(|s| s.as_str()),
            Some("on") | Some("1") | Some("true")
        );
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("OhMyLockScreen.exe"));
        let result = if on {
            autostart::enable(&exe)
        } else {
            autostart::disable()
        };
        match result {
            Ok(()) => log_event(&format!("autostart: set to {}", on)),
            Err(e) => log_event(&format!("autostart: failed: {}", e)),
        }
        return;
    }

    if let Some(i) = args.iter().position(|a| a == "--dump") {
        let out = args
            .get(i + 1)
            .cloned()
            .unwrap_or_else(|| "dump.png".to_string());
        unsafe {
            dump_frame(&out, &args);
        }
        return;
    }

    let shot = args
        .iter()
        .position(|a| a == "--shot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    if let Err(e) = settings::run(shot) {
        log_event(&format!("settings window failed: {}", e));
        unsafe {
            let text = wide(&format!(
                "设置窗口启动失败：{}\n\neframe 需要可用的 OpenGL 显卡驱动。\n仍可以用命令行直接锁屏：OhMyLockScreen.exe --lock",
                e
            ));
            let cap = wide("OhMyLockScreen");
            MessageBoxW(
                HWND::default(),
                PCWSTR(text.as_ptr()),
                PCWSTR(cap.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

unsafe fn virtual_area() -> ScreenArea {
    ScreenArea {
        x: GetSystemMetrics(SM_XVIRTUALSCREEN),
        y: GetSystemMetrics(SM_YVIRTUALSCREEN),
        w: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(GetSystemMetrics(SM_CXSCREEN)),
        h: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(GetSystemMetrics(SM_CYSCREEN)),
    }
}

unsafe fn primary_monitor_rect() -> RECT {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    if GetMonitorInfoW(mon, &mut mi).as_bool() {
        mi.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}

fn hotkey_mods(hk: &Hotkey) -> HOT_KEY_MODIFIERS {
    let mut m = HOT_KEY_MODIFIERS(0);
    if hk.ctrl {
        m |= MOD_CONTROL;
    }
    if hk.alt {
        m |= MOD_ALT;
    }
    if hk.shift {
        m |= MOD_SHIFT;
    }
    m
}

unsafe fn register_class(hinst: HINSTANCE, class_name: &[u16]) -> bool {
    let wc = WNDCLASSW {
        style: WNDCLASS_STYLES(0),
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: HICON::default(),
        hCursor: LoadCursorW(HINSTANCE::default(), IDC_ARROW).unwrap_or_default(),
        hbrBackground: HBRUSH::default(),
        lpszMenuName: PCWSTR::null(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
    };
    RegisterClassW(&wc) != 0
}

unsafe fn run_lock() {
    // --quiet：验证/演示用。窗口不显示、不抢焦点、钩子只挂不拦、不注册全局热键，
    // 完全不打扰正在使用电脑的人；其余逻辑（消息、状态、渲染）完全一致。
    let quiet = std::env::args().any(|a| a == "--quiet");
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let dir = exe_dir();
    let loaded = config::Config::load(&dir);

    let monitor = primary_monitor_rect();
    let primary_only = loaded.config.primary_only;
    let screen = if primary_only {
        ScreenArea {
            x: monitor.left,
            y: monitor.top,
            w: monitor.right - monitor.left,
            h: monitor.bottom - monitor.top,
        }
    } else {
        virtual_area()
    };

    let hinst = GetModuleHandleW(None).unwrap_or_default();
    let class_name = wide("OhMyLockScreenOverlay");
    if !register_class(HINSTANCE(hinst.0), &class_name) {
        return;
    }

    let title = wide("OhMyLockScreen");
    let window_style = WS_POPUP | WS_VISIBLE;
    // quiet 模式把窗口停在虚拟屏幕外，用户屏幕上什么都不会出现
    let win_x = if quiet { screen.x - 30000 } else { screen.x };
    let hwnd = match CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        PCWSTR(class_name.as_ptr()),
        PCWSTR(title.as_ptr()),
        window_style,
        win_x,
        screen.y,
        screen.w,
        screen.h,
        HWND::default(),
        HMENU::default(),
        HINSTANCE(hinst.0),
        None,
    ) {
        Ok(h) => h,
        Err(_) => return,
    };

    let cfg = loaded.config.clone();
    let hotkey = cfg.hotkey.clone();
    let app = match App::new(hwnd, cfg, loaded.notice.clone(), &dir, screen, monitor, quiet) {
        Some(a) => a,
        None => {
            let _ = DestroyWindow(hwnd);
            return;
        }
    };

    let mut app = Box::new(app);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *app as *mut App as isize);

    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
    let pos_flags = if quiet {
        SWP_NOACTIVATE
    } else {
        SWP_SHOWWINDOW | SWP_NOACTIVATE
    };
    let _ = SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        win_x,
        screen.y,
        screen.w,
        screen.h,
        pos_flags,
    );

    let vk = config::key_to_vk(&hotkey.key).unwrap_or(0x51);
    let mut hotkey_ok = false;
    let mut fixed_ok = false;
    if !quiet {
        hotkey_ok = RegisterHotKey(hwnd, HOTKEY_ID, hotkey_mods(&hotkey), vk).is_ok();
        // 自定义快捷键就是固定的 Ctrl+Alt+Shift+Q 时，不用重复注册
        let same_as_fixed = hotkey.ctrl && hotkey.alt && hotkey.shift && vk == VK_Q.0 as u32;
        fixed_ok = if same_as_fixed {
            true
        } else {
            RegisterHotKey(
                hwnd,
                HOTKEY_ID_FIXED,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                VK_Q.0 as u32,
            )
            .is_ok()
        };
    }
    let hook_ok = hook::install_with(hwnd, &hotkey, quiet);

    log_event(&format!(
        "start: hook={} hotkey={} fixed={} screen={}x{} primary_only={} quiet={}",
        if hook_ok {
            if quiet {
                "passive"
            } else {
                "true"
            }
        } else {
            "false"
        },
        if quiet {
            "skip"
        } else if hotkey_ok {
            "true"
        } else {
            "false"
        },
        fixed_ok,
        screen.w,
        screen.h,
        primary_only,
        quiet
    ));

    app.write_state_probe();
    let _ = SetTimer(hwnd, 1, 16, None);
    if !quiet {
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }

    let mut msg = MSG::default();
    while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    hook::uninstall();
    drop(app);
}

unsafe fn dump_frame(out: &str, args: &[String]) {
    let dir = exe_dir();
    let loaded = config::Config::load(&dir);
    let screen = virtual_area();
    let monitor = primary_monitor_rect();

    let mut app = match App::new(
        HWND::default(),
        loaded.config,
        loaded.notice,
        &dir,
        screen,
        monitor,
        false,
    ) {
        Some(a) => a,
        None => return,
    };

    if args.iter().any(|a| a == "--awake") {
        app.state.awake = true;
        app.state.awake_alpha = 1.0;
    }

    if let Some(pos) = args.iter().position(|a| a == "--pwd") {
        if let Some(p) = args.get(pos + 1) {
            app.state.pwd = p.chars().collect();
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--status") {
        if let Some(s) = args.get(pos + 1) {
            app.state.status = s.to_string();
            app.state.status_bad = true;
        }
    }
    if let Some(pos) = args.iter().position(|a| a == "--notice") {
        if let Some(n) = args.get(pos + 1) {
            app.notice = Some(n.to_string());
        }
    }

    let bmp = match gfx::Bitmap::new(app.vw, app.vh) {
        Some(b) => b,
        None => return,
    };
    app.draw(bmp.dc);

    let n = (app.vw as usize) * (app.vh as usize);
    let src = std::slice::from_raw_parts(bmp.bits, n * 4);
    let mut rgba = Vec::with_capacity(n * 4);
    for i in 0..n {
        rgba.push(src[i * 4 + 2]);
        rgba.push(src[i * 4 + 1]);
        rgba.push(src[i * 4]);
        rgba.push(255);
    }
    if let Some(img) = image::RgbaImage::from_raw(app.vw as u32, app.vh as u32, rgba) {
        let _ = img.save(out);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut App;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            // 双缓冲：帧已经在 tick 里画好，这里只做一次 BitBlt 呈现；
            // 用户只会看到完整的一帧，不会看到画到一半的中间状态。
            if let Some(frame) = &app.frame {
                let _ = BitBlt(hdc, 0, 0, app.vw, app.vh, frame.dc, 0, 0, SRCCOPY);
            } else {
                app.draw(hdc);
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER => {
            app.tick();
            LRESULT(0)
        }
        WM_CHAR => {
            app.input(wparam.0 as u32);
            LRESULT(0)
        }
        WM_SYSCHAR => LRESULT(0),
        WM_MOUSEMOVE => {
            let mut p = POINT::default();
            if GetCursorPos(&mut p).is_ok() {
                let moved = match app.last_cursor {
                    Some(c) => c.x != p.x || c.y != p.y,
                    None => true,
                };
                app.last_cursor = Some(p);
                if moved {
                    app.wake();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            app.wake();
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            app.wake();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            app.wake();
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let l = ui::layout(app);
            let arrow_left = l.box_rect.right - (60.0 * app.scale) as i32;
            if x >= arrow_left
                && x <= l.box_rect.right
                && y >= l.box_rect.top
                && y <= l.box_rect.bottom
            {
                let now = app.now();
                app.state.try_unlock(now);
                app.dirty = true;
            }
            LRESULT(0)
        }
        WM_PRINT | WM_PRINTCLIENT => {
            // 直接贴上一帧已经呈现的整帧：抓到的一定是用户看到的画面，
            // 不会因为重新绘制时的中间状态而出现帧间差异。
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            if let Some(frame) = &app.frame {
                let _ = BitBlt(hdc, 0, 0, app.vw, app.vh, frame.dc, 0, 0, SRCCOPY);
            } else {
                app.draw(hdc);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if id == HOTKEY_ID || id == HOTKEY_ID_FIXED {
                app.emergency();
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            app.begin_exit(false);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        m if m == hook::WM_APP_EMERGENCY => {
            app.emergency();
            LRESULT(0)
        }
        m if m == hook::WM_APP_WAKE => {
            app.wake();
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
