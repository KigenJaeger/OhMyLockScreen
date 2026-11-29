use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{BitBlt, HDC, SRCCOPY};

use crate::app::App;
use crate::gfx;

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
    let name_y = avatar_cy + avatar_r + (20.0 * s) as i32;
    let box_top = name_y + (32.0 * s) as i32 + (24.0 * s) as i32;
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
    gfx::text(
        hdc,
        app.fonts.time,
        gfx::rgb(250, 250, 252),
        left,
        base - th,
        &app.clock,
    );
    let (_, dh) = gfx::text_size(hdc, app.fonts.date, &app.date);
    gfx::text(
        hdc,
        app.fonts.date,
        gfx::rgb(232, 236, 244),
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
            draw_login(app, layer.dc, -r.left, -r.top);
            gfx::blend_rect(hdc, r.left, r.top, w, h, layer, (a * 255.0) as u8);
            return;
        }
    }
    draw_login(app, hdc, 0, 0);
}

unsafe fn draw_login(app: &App, hdc: HDC, ox: i32, oy: i32) {
    let s = app.scale;
    let l = layout(app);
    let cfg = &app.state.cfg;

    // Avatar: custom picture if available, otherwise the first letter.
    let acx = l.cx + ox;
    let acy = l.avatar_cy + oy;
    if let Some(avatar) = &app.avatar {
        gfx::draw_circle_image(hdc, acx, acy, l.avatar_r - 2, avatar, cfg.avatar_zoom, cfg.avatar_offset_x, cfg.avatar_offset_y);
        gfx::ellipse(
            hdc,
            acx,
            acy,
            l.avatar_r,
            l.avatar_r,
            None,
            Some((gfx::rgb(150, 160, 180), (1.6 * s) as i32)),
        );
    } else {
        gfx::ellipse(
            hdc,
            acx,
            acy,
            l.avatar_r,
            l.avatar_r,
            Some(gfx::rgb(58, 66, 86)),
            Some((gfx::rgb(130, 140, 160), (1.6 * s) as i32)),
        );
        let letter = app.avatar_letter();
        let (lw, lh) = gfx::text_size(hdc, app.fonts.avatar, &letter);
        gfx::text(
            hdc,
            app.fonts.avatar,
            gfx::rgb(238, 242, 250),
            acx - lw / 2,
            acy - lh / 2,
            &letter,
        );
    }

    let (nw, _nh) = gfx::text_size(hdc, app.fonts.name, &cfg.username);
    gfx::text(
        hdc,
        app.fonts.name,
        gfx::rgb(244, 246, 250),
        l.cx + ox - nw / 2,
        l.name_y + oy,
        &cfg.username,
    );

    // Password field.
    let box_rect = RECT {
        left: l.box_rect.left + ox,
        top: l.box_rect.top + oy,
        right: l.box_rect.right + ox,
        bottom: l.box_rect.bottom + oy,
    };
    let focused = !app.state.exiting;
    gfx::round_rect(
        hdc,
        box_rect,
        (8.0 * s) as i32,
        Some(gfx::rgb(22, 26, 36)),
        Some((
            if app.state.status_bad && app.state.shake_start.is_some() {
                gfx::rgb(212, 122, 122)
            } else if focused {
                gfx::rgb(150, 160, 180)
            } else {
                gfx::rgb(90, 98, 114)
            },
            (1.4 * s) as i32,
        )),
    );

    let cy = (box_rect.top + box_rect.bottom) / 2;
    let inner_left = box_rect.left + (20.0 * s) as i32;

    if app.state.pwd.is_empty() {
        let (_, ph_txt) = gfx::text_size(hdc, app.fonts.body, "密码");
        gfx::text(
            hdc,
            app.fonts.body,
            gfx::rgb(150, 156, 170),
            inner_left,
            cy - ph_txt / 2,
            "密码",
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
                Some(gfx::rgb(236, 240, 248)),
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
            gfx::rgb(245, 248, 252),
        );
    }

    // Arrow / submit glyph.
    let arrow_x = box_rect.right - (30.0 * s) as i32;
    let (aw, ah) = gfx::text_size(hdc, app.fonts.arrow, "\u{2192}");
    gfx::text(
        hdc,
        app.fonts.arrow,
        gfx::rgb(196, 202, 214),
        arrow_x - aw / 2,
        cy - ah / 2 + (1.0 * s) as i32,
        "\u{2192}",
    );

    // Status line.
    if !app.state.status.is_empty() {
        let (sw_, _) = gfx::text_size(hdc, app.fonts.small, &app.state.status);
        gfx::text(
            hdc,
            app.fonts.small,
            if app.state.status_bad {
                gfx::rgb(255, 150, 150)
            } else {
                gfx::rgb(200, 206, 218)
            },
            l.cx + ox - sw_ / 2,
            l.status_y + oy,
            &app.state.status,
        );
    }

    // Hint line.
    if !cfg.hint.trim().is_empty() {
        let (hw_, _) = gfx::text_size(hdc, app.fonts.tiny, &cfg.hint);
        gfx::text(
            hdc,
            app.fonts.tiny,
            gfx::rgb(160, 166, 180),
            l.cx + ox - hw_ / 2,
            l.hint_y + oy,
            &cfg.hint,
        );
    }
}

unsafe fn draw_notice(app: &App, hdc: HDC) {
    let s = app.scale;
    let p = app.primary;
    let pw = p.right - p.left;
    let Some(notice) = &app.notice else {
        return;
    };
    let (tw, th) = gfx::text_size(hdc, app.fonts.small, notice);
    let pad = (18.0 * s) as i32;
    let h = th + (14.0 * s) as i32;
    let w = tw + pad * 2;
    let rect = RECT {
        left: p.left + pw / 2 - w / 2,
        top: p.top + (26.0 * s) as i32,
        right: p.left + pw / 2 + w / 2,
        bottom: p.top + (26.0 * s) as i32 + h,
    };
    gfx::round_rect(
        hdc,
        rect,
        (8.0 * s) as i32,
        Some(gfx::rgb(52, 40, 20)),
        Some((gfx::rgb(168, 122, 48), 1)),
    );
    gfx::text(
        hdc,
        app.fonts.small,
        gfx::rgb(255, 205, 120),
        rect.left + pad,
        rect.top + (7.0 * s) as i32,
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
        gfx::rgb(132, 140, 154),
        p.right - (30.0 * s) as i32 - tw,
        p.bottom - (22.0 * s) as i32 - th,
        &txt,
    );
}
