use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Registry::*;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "OhMyLockScreen";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn open(sam: REG_SAM_FLAGS) -> Option<HKEY> {
    let sub = wide(RUN_KEY);
    let mut hkey = HKEY::default();
    let err = RegOpenKeyExW(
        HKEY_CURRENT_USER,
        PCWSTR(sub.as_ptr()),
        0,
        sam,
        &mut hkey,
    );
    if err == WIN32_ERROR(0) {
        Some(hkey)
    } else {
        None
    }
}

pub fn current_command() -> Option<String> {
    unsafe {
        let hkey = open(KEY_READ)?;
        let name = wide(VALUE_NAME);
        let mut buf = [0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let mut ty = REG_VALUE_TYPE::default();
        let err = RegGetValueW(
            hkey,
            PCWSTR::null(),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            Some(&mut ty),
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        );
        let _ = RegCloseKey(hkey);
        if err != WIN32_ERROR(0) || len < 2 {
            return None;
        }
        let chars = ((len as usize) / 2).saturating_sub(1).min(buf.len());
        Some(String::from_utf16_lossy(&buf[..chars]))
    }
}

pub fn enabled(exe: &Path) -> bool {
    match current_command() {
        Some(cmd) => {
            let exe = exe.to_string_lossy().to_lowercase();
            cmd.to_lowercase().contains(&exe)
        }
        None => false,
    }
}

pub fn enable(exe: &Path) -> Result<(), String> {
    let cmd = format!("\"{}\" --lock", exe.display());
    let data: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes =
        unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2) };
    unsafe {
        let hkey = open(KEY_READ | KEY_WRITE).ok_or_else(|| "无法打开 HKCU Run 注册表项".to_string())?;
        let name = wide(VALUE_NAME);
        let err = RegSetValueExW(hkey, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes));
        let _ = RegCloseKey(hkey);
        if err == WIN32_ERROR(0) {
            Ok(())
        } else {
            Err(format!("写入注册表失败（错误码 {}）", err.0))
        }
    }
}

pub fn disable() -> Result<(), String> {
    unsafe {
        let hkey = open(KEY_READ | KEY_WRITE).ok_or_else(|| "无法打开 HKCU Run 注册表项".to_string())?;
        let name = wide(VALUE_NAME);
        let err = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
        let _ = RegCloseKey(hkey);
        // 2 = ERROR_FILE_NOT_FOUND：本来就没有，视为成功
        if err == WIN32_ERROR(0) || err == WIN32_ERROR(2) {
            Ok(())
        } else {
            Err(format!("删除注册表值失败（错误码 {}）", err.0))
        }
    }
}
