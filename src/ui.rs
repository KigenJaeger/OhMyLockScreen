use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{BitBlt, HDC, SRCCOPY};

use crate::app::App;
use crate::gfx;

// ---- Muse（2026-12-24 冷中性）锁屏配色 ----
// 白 / 浅灰 / 近黑，加一点功能性强调蓝。锁屏是深色态：冷近黑底 + 亮文字。
pub const TEXT_BRIGHT: (u8, u8, u8) = (245, 246, 247);
pub const TEXT_SOFT: (u8, u8, u8) = (170, 173, 178);
pub const TEXT_TERTIARY: (u8, u8, u8) = (154, 157, 161);
/// 唤醒态独有的强调蓝（提交箭头圆钮）：验证脚本用它判断是否已唤醒。
pub const RING: (u8, u8, u8) = ACCENT;
/// 强调蓝：只用于提交箭头、光标与聚焦描边这类小面积功能点。
pub const ACCENT: (u8, u8, u8) = (0, 99, 210);
/// 密码圆点色（输入在浅灰胶囊上）：验证脚本用它数密码位像素。
pub const DOT: (u8, u8, u8) = (19, 19, 19);
const FIELD_BG: (u8, u8, u8) = (233, 234, 236); // #E9EAEC
const FIELD_PLACEHOLDER: (u8, u8, u8) = (138, 141, 145);
const ON_ACCENT: (u8, u8, u8) = (255, 255, 255);
const CAPSULE_BG: (u8, u8, u8) = (255, 255, 255);
const CAPSULE_TEXT: (u8, u8, u8) = (19, 19, 19);
const AVATAR_RING: (u8, u8, u8) = (233, 234, 236);
const AVATAR_FALLBACK: (u8, u8, u8) = (42, 44, 48);
const DANGER_ON_DARK: (u8, u8, u8) = (255, 183, 173);
const DANGER_BORDER: (u8, u8, u8) = (196, 64, 54);

#[inline]
fn col(c: (u8, u8, u8)) -> windows::Win32::Foundation::COLORREF {
    gfx::rgb(c.0, c.1, c.2)
}

pub struct Layout {
    pub cx: i32,
    pub avatar_cy: i32,
    pub avatar_r: i32,
    pub name_y: i32,
    pub box_rect: RECT,
    pub status_y: i32,
    pub hint_y: i32,
}

pub fn layout(app: &App) -> Layout {
    let s = app.scale;
    let p = app.primary;
    let pw = p.right - p.left;
    let ph = p.bottom - p.top;
    let dx = app.shake_offset();

    let cx = p.left + pw / 2 + dx;
    let avatar_r = (52.0 * s) as i32;
    let avatar_cy = p.top + (ph as f32 * 0.40) as i32;
    let name_y = avatar_cy + avatar_r + (16.0 * s) as i32;
    let capsule_h = (32.0 * s) as i32;
    let box_top = name_y + capsule_h + (24.0 * s) as i32;
    let box_w = (344.0 * s) as i32;
    let box_h = (50.0 * s) as i32;

    Layout {
        cx,
        avatar_cy,
        avatar_r,
        name_y,
        box_rect: RECT {
            left: cx - box_w / 2,
            top: box_top,
            right: cx + box_w / 2,
            bottom: box_top + box_h,
        },
        status_y: box_top + box_h + (12.0 * s) as i32,
        hint_y: box_top + box_h + (36.0 * s) as i32,
    }
}

pub unsafe fn draw(app: &App, hdc: HDC) {
    let _ = BitBlt(hdc, 0, 0, app.vw, app.vh, app.bg.dc, 0, 0, SRCCOPY);
    draw_clock(app, hdc);
    draw_login_faded(app, hdc);
    draw_notice(app, hdc);
    draw_escape_hint(app, hdc);
}

unsafe fn draw_clock(app: &App, hdc: HDC) {
    let s = app.scale;
    let p = app.primary;

    let (_, th) = gfx::text_size(hdc, app.fonts.time, &app.clock);
    let left = p.left + (80.0 * s) as i32;
    let base = p.bottom - (80.0 * s) as i32;
    gfx::text(hdc, app.fonts.time, col(TEXT_BRIGHT), left, base - th, &app.clock);
    let (_, dh) = gfx::text_size(hdc, app.fonts.date, &app.date);
    gfx::text(
        hdc,
        app.fonts.date,
        col(TEXT_SOFT),
        left + (5.0 * s) as i32,
        base - th - (18.0 * s) as i32 - dh,
        &app.date,
    );
}

unsafe fn draw_login_faded(app: &App, hdc: HDC) {
    let a = app.state.awake_alpha.clamp(0.0, 1.0);
    if a <= 0.004 {
        return;
    }
    let s = app.scale;
    // 与透明度共用同一条 cubic-bezier(0.2,0,0,1) 缓动：登录区从下方 10px 平滑上移入场，无过冲回弹。
    let rise = ((1.0 - a) * 10.0 * s).round() as i32;
    if a >= 0.995 {
        draw_login(app, hdc, 0, 0);
        return;
    }
    if let Some(layer) = &app.login_layer {
        let r = app.login_rect;
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w > 0 && h > 0 {
            let _ = BitBlt(layer.dc, 0, 0, w, h, app.bg.dc, r.left, r.top, SRCCOPY);
            draw_login(app, layer.dc, -r.left, -r.top + rise);
            gfx::blend_rect(hdc, r.left, r.top, w, h, layer, (a * 255.0) as u8);
            return;
        }
    }
    draw_login(app, hdc, 0, rise);
}

unsafe fn draw_login(app: &App, hdc: HDC, ox: i32, oy: i32) {
    let s = app.scale;
    let l = layout(app);
    let cfg = &app.state.cfg;

    // 大头像居中：自定义图片圆形裁切，否则近黑冷灰圆 + 白色首字母；外圈是一条细亮灰环。
    let acx = l.cx + ox;
    let acy = l.avatar_cy + oy;
    let ar = l.avatar_r;
    if let Some(avatar) = &app.avatar {
        gfx::draw_circle_image(
            hdc,
            acx,
            acy,
            ar - 2,
            avatar,
            cfg.avatar_zoom,
            cfg.avatar_offset_x,
            cfg.avatar_offset_y,
        );
    } else {
        gfx::ellipse(hdc, acx, acy, ar - 2, ar - 2, Some(col(AVATAR_FALLBACK)), None);
        let letter = app.avatar_letter();
        let (lw, lh) = gfx::text_size(hdc, app.fonts.avatar, &letter);
        gfx::text(
            hdc,
            app.fonts.avatar,
            col(TEXT_BRIGHT),
            acx - lw / 2,
            acy - lh / 2,
            &letter,
        );
    }
    gfx::ellipse(
        hdc,
        acx,
        acy,
        ar,
        ar,
        None,
        Some((col(AVATAR_RING), (2.0 * s).max(1.5) as i32)),
    );

    // 名字胶囊：头像下方的小白色胶囊 + 近黑名字（Muse 标志性元素）。
    let name_cap_h = (32.0 * s) as i32;
    let name_pad = (16.0 * s) as i32;
    let (nw, nh) = gfx::text_size(hdc, app.fonts.name, &cfg.username);
    let cap_w = nw + name_pad * 2;
    let name_top = l.name_y + oy - ((name_cap_h - (32.0 * s) as i32) / 2);
    let cap_rect = RECT {
        left: l.cx + ox - cap_w / 2,
        top: name_top,
        right: l.cx + ox + cap_w / 2,
        bottom: name_top + name_cap_h,
    };
    gfx::round_rect(
        hdc,
        cap_rect,
        name_cap_h / 2,
        Some(col(CAPSULE_BG)),
        None,
    );
    gfx::text(
        hdc,
        app.fonts.name,
        col(CAPSULE_TEXT),
        l.cx + ox - nw / 2,
        name_top + (name_cap_h - nh) / 2,
        &cfg.username,
    );

    // 密码输入胶囊：#E9EAEC 全圆角，无描边；聚焦/错误时只有 1.5px 的强调蓝/错误色细描边。
    let box_rect = RECT {
        left: l.box_rect.left + ox,
        top: l.box_rect.top + oy,
        right: l.box_rect.right + ox,
        bottom: l.box_rect.bottom + oy,
    };
    let focused = !app.state.exiting;
    let radius = ((box_rect.bottom - box_rect.top) / 2).max(1);
    let bad = app.state.status_bad && app.state.shake_start.is_some();
    let border = if bad {
        Some((col(DANGER_BORDER), (1.5 * s).max(1.2) as i32))
    } else if focused {
        Some((col(ACCENT), (1.5 * s).max(1.2) as i32))
    } else {
        None
    };
    gfx::round_rect(hdc, box_rect, radius, Some(col(FIELD_BG)), border);

    let cy = (box_rect.top + box_rect.bottom) / 2;
    let inner_left = box_rect.left + (24.0 * s) as i32;

    if app.state.pwd.is_empty() {
        let (_, ph_txt) = gfx::text_size(hdc, app.fonts.body, "输入密码");
        gfx::text(
            hdc,
            app.fonts.body,
            col(FIELD_PLACEHOLDER),
            inner_left,
            cy - ph_txt / 2,
            "输入密码",
        );
    } else {
        let dot_r = (3.4 * s).max(2.0) as i32;
        let step = (14.0 * s) as i32;
        for i in 0..app.state.pwd.len() {
            gfx::ellipse(
                hdc,
                inner_left + dot_r + i as i32 * step,
                cy,
                dot_r,
                dot_r,
                Some(col(DOT)),
                None,
            );
        }
    }

    if focused && app.caret_on && !app.state.pwd.is_empty() {
        let caret_x = inner_left + app.state.pwd.len() as i32 * (14.0 * s) as i32;
        let caret_h = (22.0 * s) as i32;
        gfx::fill_rect(
            hdc,
            RECT {
                left: caret_x,
                top: cy - caret_h / 2,
                right: caret_x + (2.0 * s).max(1.0) as i32,
                bottom: cy + caret_h / 2,
            },
            col(ACCENT),
        );
    }

    // 提交按钮：强调蓝小圆钮 + 白色圆头矢量箭头（保留居中/圆润/超采样抗锯齿）。
    let ar_r = (17.0 * s) as i32;
    let arrow_cx = box_rect.right - (28.0 * s) as i32;
    gfx::ellipse(hdc, arrow_cx, cy, ar_r, ar_r, Some(col(ACCENT)), None);
    let arrow_len = (17.0 * s).max(9.0) as i32;
    let arrow_pen = ((2.2 * s).max(1.5)) as i32;
    gfx::draw_arrow(hdc, arrow_cx, cy, arrow_len, col(ON_ACCENT), arrow_pen);

    // 状态行。
    if !app.state.status.is_empty() {
        let (sw_, _) = gfx::text_size(hdc, app.fonts.small, &app.state.status);
        gfx::text(
            hdc,
            app.fonts.small,
            col(if app.state.status_bad {
                DANGER_ON_DARK
            } else {
                TEXT_SOFT
            }),
            l.cx + ox - sw_ / 2,
            l.status_y + oy,
            &app.state.status,
        );
    }

    // 提示行。
    if !cfg.hint.trim().is_empty() {
        let (hw_, _) = gfx::text_size(hdc, app.fonts.tiny, &cfg.hint);
        gfx::text(
            hdc,
            app.fonts.tiny,
            col(TEXT_TERTIARY),
            l.cx + ox - hw_ / 2,
            l.hint_y + oy,
            &cfg.hint,
        );
    }
}

/// 顶部提示（配置缺失/损坏等）：白色全圆角 Toast 胶囊 + 小蓝点，淡入上移由 App 的 notice 生命周期处理。
unsafe fn draw_notice(app: &App, hdc: HDC) {
    let s = app.scale;
    let p = app.primary;
    let pw = p.right - p.left;
    let Some(notice) = &app.notice else {
        return;
    };
    let (tw, th) = gfx::text_size(hdc, app.fonts.small, notice);
    let pad = (18.0 * s) as i32;
    let dot_space = (14.0 * s) as i32;
    let h = th + (16.0 * s) as i32;
    let w = tw + pad * 2 + dot_space;
    let rect = RECT {
        left: p.left + pw / 2 - w / 2,
        top: p.top + (24.0 * s) as i32,
        right: p.left + pw / 2 + w / 2,
        bottom: p.top + (24.0 * s) as i32 + h,
    };
    gfx::round_rect(
        hdc,
        rect,
        h / 2,
        Some(col(CAPSULE_BG)),
        None,
    );
    // 小蓝点（强调蓝只作小面积功能/状态点缀）。
    gfx::ellipse(
        hdc,
        rect.left + pad - (4.0 * s) as i32,
        rect.top + h / 2,
        (3.0 * s).max(2.0) as i32,
        (3.0 * s).max(2.0) as i32,
        Some(col(ACCENT)),
        None,
    );
    gfx::text(
        hdc,
        app.fonts.small,
        col(CAPSULE_TEXT),
        rect.left + pad + dot_space - (4.0 * s) as i32,
        rect.top + (8.0 * s) as i32,
        notice,
    );
}

unsafe fn draw_escape_hint(app: &App, hdc: HDC) {
    let cfg = &app.state.cfg;
    if !cfg.show_escape_hint {
        return;
    }
    let s = app.scale;
    let p = app.primary;
    let txt = format!("{}  紧急退出", cfg.hotkey.label());
    let (tw, th) = gfx::text_size(hdc, app.fonts.tiny, &txt);
    gfx::text(
        hdc,
        app.fonts.tiny,
        col(TEXT_TERTIARY),
        p.right - (30.0 * s) as i32 - tw,
        p.bottom - (22.0 * s) as i32 - th,
        &txt,
    );
}
