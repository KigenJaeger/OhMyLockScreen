use std::ffi::c_void;
use windows::core::PCWSTR;
use std::path::Path;
use windows::Win32::Foundation::{COLORREF, HANDLE, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;

pub fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct Bitmap {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    pub bits: *mut u8,
}

impl Bitmap {
    pub unsafe fn new(w: i32, h: i32) -> Option<Bitmap> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let dc = CreateCompatibleDC(HDC::default());
        if dc.0.is_null() {
            return None;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = 0;
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = match CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0) {
            Ok(b) => b,
            Err(_) => {
                let _ = DeleteDC(dc);
                return None;
            }
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, HGDIOBJ(bmp.0));
        Some(Bitmap {
            dc,
            bmp,
            old,
            w,
            h,
            bits: bits as *mut u8,
        })
    }


}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bmp.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

pub unsafe fn create_font(size: i32, weight: i32, face: &str) -> HFONT {
    let name = wide(face);
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        CLEARTYPE_QUALITY.0 as u32,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        PCWSTR(name.as_ptr()),
    )
}

pub unsafe fn text_size(dc: HDC, font: HFONT, s: &str) -> (i32, i32) {
    let old = SelectObject(dc, HGDIOBJ(font.0));
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(dc, &w, &mut size);
    SelectObject(dc, old);
    (size.cx, size.cy)
}

pub unsafe fn text(dc: HDC, font: HFONT, color: COLORREF, x: i32, y: i32, s: &str) {
    if s.is_empty() {
        return;
    }
    let old = SelectObject(dc, HGDIOBJ(font.0));
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT);
    let w: Vec<u16> = s.encode_utf16().collect();
    let _ = TextOutW(dc, x, y, &w);
    SelectObject(dc, old);
}

pub unsafe fn fill_rect(dc: HDC, rect: RECT, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    FillRect(dc, &rect, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
}

/// 画向右箭头：4 倍超采样 + 圆头圆角笔帽 + HALFTONE 缩小，得到抗锯齿、圆润的线条，
/// 并在圆按钮里精确居中（不依赖字体字形的上下留白）。
pub unsafe fn draw_arrow(dc: HDC, cx: i32, cy: i32, len: i32, color: COLORREF, width: i32) {
    const SS: i32 = 4;
    let len = len.max(8);
    let width = width.max(1);
    let dest_w = len + 12;
    let side = dest_w * SS;
    let Some(mut tmp) = Bitmap::new(side, side) else {
        return;
    };
    std::ptr::write_bytes(tmp.bits, 0, (side * side * 4) as usize);

    let white = rgb(255, 255, 255);
    let lb = LOGBRUSH {
        lbStyle: BS_SOLID,
        lbColor: white,
        lbHatch: 0,
    };
    let style = PS_GEOMETRIC | PS_SOLID | PS_ENDCAP_ROUND | PS_JOIN_ROUND;
    let pen = ExtCreatePen(style, (width * SS) as u32, &lb, None);
    let old = SelectObject(tmp.dc, HGDIOBJ(pen.0));
    let c = side / 2;
    let half = (len * SS) / 2;
    let h = ((len as f32) * 0.36 * SS as f32).round().max(3.0) as i32;
    let _ = MoveToEx(tmp.dc, c - half, c, None);
    let _ = LineTo(tmp.dc, c + half, c);
    let _ = MoveToEx(tmp.dc, c + half - h, c - h, None);
    let _ = LineTo(tmp.dc, c + half, c);
    let _ = LineTo(tmp.dc, c + half - h, c + h);
    SelectObject(tmp.dc, old);
    let _ = DeleteObject(HGDIOBJ(pen.0));

    // 白底黑图 -> 预乘 alpha 的目标色（DIB 为 BGRA 顺序）。
    let r = (color.0 & 0xFF) as u32;
    let g = ((color.0 >> 8) & 0xFF) as u32;
    let b = ((color.0 >> 16) & 0xFF) as u32;
    let n = (side * side) as usize;
    for i in 0..n {
        let p = i * 4;
        let v = *tmp.bits.add(p) as u32;
        *tmp.bits.add(p) = (b * v / 255) as u8;
        *tmp.bits.add(p + 1) = (g * v / 255) as u8;
        *tmp.bits.add(p + 2) = (r * v / 255) as u8;
        *tmp.bits.add(p + 3) = v as u8;
    }

    let _ = SetStretchBltMode(dc, HALFTONE);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let x0 = cx - dest_w / 2;
    let y0 = cy - dest_w / 2;
    let _ = AlphaBlend(dc, x0, y0, dest_w, dest_w, tmp.dc, 0, 0, side, side, blend);
}

pub unsafe fn round_rect(
    dc: HDC,
    rect: RECT,
    radius: i32,
    fill: Option<COLORREF>,
    border: Option<(COLORREF, i32)>,
) {
    let brush = match fill {
        Some(c) => CreateSolidBrush(c),
        None => HBRUSH(GetStockObject(NULL_BRUSH).0),
    };
    let pen = match border {
        Some((c, width)) => CreatePen(PS_SOLID, width, c),
        None => HPEN(GetStockObject(NULL_PEN).0),
    };
    let old_brush = SelectObject(dc, HGDIOBJ(brush.0));
    let old_pen = SelectObject(dc, HGDIOBJ(pen.0));
    let _ = RoundRect(
        dc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius * 2,
        radius * 2,
    );
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    if fill.is_some() {
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
    if border.is_some() {
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

pub unsafe fn ellipse(
    dc: HDC,
    cx: i32,
    cy: i32,
    rx: i32,
    ry: i32,
    fill: Option<COLORREF>,
    border: Option<(COLORREF, i32)>,
) {
    let brush = match fill {
        Some(c) => CreateSolidBrush(c),
        None => HBRUSH(GetStockObject(NULL_BRUSH).0),
    };
    let pen = match border {
        Some((c, width)) => CreatePen(PS_SOLID, width, c),
        None => HPEN(GetStockObject(NULL_PEN).0),
    };
    let old_brush = SelectObject(dc, HGDIOBJ(brush.0));
    let old_pen = SelectObject(dc, HGDIOBJ(pen.0));
    let _ = Ellipse(dc, cx - rx, cy - ry, cx + rx, cy + ry);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    if fill.is_some() {
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
    if border.is_some() {
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

pub unsafe fn load_wallpaper(path: &Path) -> Option<Bitmap> {
    if !path.is_file() {
        return None;
    }
    let img = image::open(path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let bmp = Bitmap::new(w as i32, h as i32)?;
    let src = rgba.as_raw();
    let dst = std::slice::from_raw_parts_mut(bmp.bits, src.len());
    let n = (w * h) as usize;
    for i in 0..n {
        let s = i * 4;
        dst[s] = src[s + 2];
        dst[s + 1] = src[s + 1];
        dst[s + 2] = src[s];
        dst[s + 3] = 255;
    }
    Some(bmp)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: i32,
    pub y: i32,
    pub size: i32,
}

/// 从 src_w x src_h 的图里算出正方形裁剪区（纯函数，可单测）。
/// zoom = 1.0 取满短边；越大取的区域越小（等于放大）。
/// offset_x / offset_y 取 -1..=1：0 居中，-1 贴左/上边，1 贴右/下边。
pub fn avatar_crop(src_w: i32, src_h: i32, zoom: f32, offset_x: f32, offset_y: f32) -> CropRect {
    let src_w = src_w.max(1);
    let src_h = src_h.max(1);
    let base = src_w.min(src_h) as f32;
    let zoom = if zoom.is_finite() { zoom.max(1.0) } else { 1.0 };
    let size = (base / zoom).round().clamp(1.0, base) as i32;
    let max_x = (src_w - size).max(0);
    let max_y = (src_h - size).max(0);
    let ox = if offset_x.is_finite() { offset_x.clamp(-1.0, 1.0) } else { 0.0 };
    let oy = if offset_y.is_finite() { offset_y.clamp(-1.0, 1.0) } else { 0.0 };
    let x = (max_x as f32 * (1.0 + ox) / 2.0).round() as i32;
    let y = (max_y as f32 * (1.0 + oy) / 2.0).round() as i32;
    CropRect {
        x: x.clamp(0, max_x),
        y: y.clamp(0, max_y),
        size,
    }
}

/// 把源图按裁剪参数取正方形，再按圆形裁剪画到 (cx, cy, r)。
pub unsafe fn draw_circle_image(
    dc: HDC,
    cx: i32,
    cy: i32,
    r: i32,
    src: &Bitmap,
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
) {
    if r <= 0 || src.w <= 0 || src.h <= 0 {
        return;
    }
    let d = r * 2;
    let crop = avatar_crop(src.w, src.h, zoom, offset_x, offset_y);
    let sx = crop.x;
    let sy = crop.y;
    let side = crop.size;

    let rgn = CreateEllipticRgn(cx - r, cy - r, cx + r + 1, cy + r + 1);
    if rgn.0.is_null() {
        return;
    }
    let saved = CreateRectRgn(0, 0, 0, 0);
    let had_clip = if saved.0.is_null() { 0 } else { GetClipRgn(dc, saved) };

    let _ = SelectClipRgn(dc, rgn);
    let _ = SetStretchBltMode(dc, HALFTONE);
    let _ = SetBrushOrgEx(dc, 0, 0, None);
    let _ = StretchBlt(
        dc,
        cx - r,
        cy - r,
        d,
        d,
        src.dc,
        sx,
        sy,
        side,
        side,
        SRCCOPY,
    );

    if had_clip == 1 {
        let _ = SelectClipRgn(dc, saved);
    } else {
        let _ = SelectClipRgn(dc, HRGN::default());
    }
    if !saved.0.is_null() {
        let _ = DeleteObject(HGDIOBJ(saved.0));
    }
    let _ = DeleteObject(HGDIOBJ(rgn.0));
}

/// 用固定 alpha 把 src 左上角混合到 dst 的矩形区域（用于唤醒区淡入淡出）。
pub unsafe fn blend_rect(
    dst: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    src: &Bitmap,
    alpha: u8,
) {
    if alpha == 0 || w <= 0 || h <= 0 {
        return;
    }
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: 0,
    };
    let _ = AlphaBlend(dst, x, y, w, h, src.dc, 0, 0, w, h, blend);
}

pub unsafe fn load_avatar(path: &Path) -> Option<Bitmap> {
    load_wallpaper(path)
}
pub unsafe fn build_background(w: i32, h: i32, wall: Option<&Bitmap>) -> Option<Bitmap> {
    let bg = Bitmap::new(w, h)?;
    let mut painted_wall = false;

    if let Some(src) = wall {
        let sw = src.w as f64;
        let sh = src.h as f64;
        let dw = w as f64;
        let dh = h as f64;
        if sw > 0.0 && sh > 0.0 {
            SetStretchBltMode(bg.dc, HALFTONE);
            let _ = SetBrushOrgEx(bg.dc, 0, 0, None);
            let scale = (dw / sw).max(dh / sh);
            let crop_w = (dw / scale).min(sw);
            let crop_h = (dh / scale).min(sh);
            let sx = ((sw - crop_w) / 2.0) as i32;
            let sy = ((sh - crop_h) / 2.0) as i32;
            if StretchBlt(
                bg.dc,
                0,
                0,
                w,
                h,
                src.dc,
                sx,
                sy,
                crop_w as i32,
                crop_h as i32,
                SRCCOPY,
            ).as_bool()
            {
                painted_wall = true;
            }
        }
    }

    let px = std::slice::from_raw_parts_mut(bg.bits, (w as usize) * (h as usize) * 4);
    if painted_wall {
        // Muse 冷中性遮罩：冷近黑压暗（无暖棕），保留壁纸细节，让亮白文字与浅灰胶囊清晰可读。
        let scx = w as f32 * 0.5;
        let scy = h as f32 * 0.44;
        let srx = (w as f32 * 0.20).max(1.0);
        let sry = (h as f32 * 0.34).max(1.0);
        for y in 0..h as usize {
            let t = y as f32 / h as f32;
            let sy = (y as f32 - scy) / sry;
            let sy2 = sy * sy;
            let row = y * (w as usize) * 4;
            for x in 0..w as usize {
                let sx = (x as f32 - scx) / srx;
                let scrim = 0.24 / (1.0 + (sx * sx + sy2) * 1.6);
                let a = (0.24 + 0.40 * t + scrim).min(0.84);
                let inv = 1.0 - a;
                let i = row + x * 4;
                px[i] = (px[i] as f32 * inv + 10.0 * a) as u8;
                px[i + 1] = (px[i + 1] as f32 * inv + 11.0 * a) as u8;
                px[i + 2] = (px[i + 2] as f32 * inv + 13.0 * a) as u8;
                px[i + 3] = 255;
            }
        }
    } else {
        // 默认回退：冷近黑 (#0E0F11) 的极浅明度过渡，无暖色、无高饱和渐变、不是纯黑。
        for y in 0..h as usize {
            let t = y as f32 / h as f32;
            let row = y * (w as usize) * 4;
            for x in 0..w as usize {
                let tx = (x as f32 / w as f32 - 0.5).abs() * 2.0;
                let edge = (tx * tx * 5.0).min(5.0);
                let i = row + x * 4;
                px[i] = (17.0 + 4.0 * t - edge * 0.4).max(10.0) as u8;
                px[i + 1] = (18.0 + 4.0 * t - edge * 0.4).max(11.0) as u8;
                px[i + 2] = (20.0 + 4.0 * t - edge * 0.4).max(13.0) as u8;
                px[i + 3] = 255;
            }
        }
    }

    Some(bg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_square_center() {
        assert_eq!(
            avatar_crop(400, 400, 1.0, 0.0, 0.0),
            CropRect {
                x: 0,
                y: 0,
                size: 400
            }
        );
    }

    #[test]
    fn crop_wide_image_centers() {
        let c = avatar_crop(400, 200, 1.0, 0.0, 0.0);
        assert_eq!((c.x, c.y, c.size), (100, 0, 200));
    }

    #[test]
    fn crop_tall_image_centers() {
        let c = avatar_crop(200, 400, 1.0, 0.0, 0.0);
        assert_eq!((c.x, c.y, c.size), (0, 100, 200));
    }

    #[test]
    fn crop_offsets_hit_edges() {
        assert_eq!(avatar_crop(400, 200, 1.0, -1.0, 0.0).x, 0);
        assert_eq!(avatar_crop(400, 200, 1.0, 1.0, 0.0).x, 200);
        assert_eq!(avatar_crop(200, 400, 1.0, 0.0, -1.0).y, 0);
        assert_eq!(avatar_crop(200, 400, 1.0, 0.0, 1.0).y, 200);
    }

    #[test]
    fn crop_zoom_shrinks_and_stays_centered() {
        let c = avatar_crop(400, 400, 2.0, 0.0, 0.0);
        assert_eq!((c.x, c.y, c.size), (100, 100, 200));
    }

    #[test]
    fn crop_clamps_bad_values() {
        let c = avatar_crop(400, 400, 0.2, 9.0, -9.0);
        assert_eq!(c.size, 400);
        assert_eq!((c.x, c.y), (0, 0));

        let z = avatar_crop(400, 400, 1000.0, 0.0, 0.0);
        assert_eq!(z.size, 1);
        assert!(z.x >= 0 && z.x <= 399 && z.y >= 0 && z.y <= 399);
    }

    #[test]
    fn crop_tiny_source() {
        let c = avatar_crop(1, 1, 1.0, 0.0, 0.0);
        assert_eq!((c.x, c.y, c.size), (0, 0, 1));
        let c2 = avatar_crop(0, 0, 4.0, 0.0, 0.0);
        assert_eq!(c2.size, 1);
    }
}
