use std::path::{Path, PathBuf};

use eframe::egui;
use eframe::epaint::Shadow;
use egui::{
    Align, Align2, Color32, FontFamily, FontId, Layout, Margin, Pos2, Rect, RichText, Rounding,
    Stroke,
};

use crate::autostart;
use crate::config::{Config, Hotkey};
use crate::gfx;
use crate::state::{muse_ease, toggle_spring};

// ---- Muse（2026-12-24 冷中性）调色板 ----
// 浅灰底 + 白卡片 + 近黑文字；强调蓝 #0063D2 只做小面积功能点缀（主按钮/开关/焦点/选中）。
const BG: Color32 = Color32::from_rgb(243, 244, 246); // #F3F4F6
const SURFACE: Color32 = Color32::from_rgb(255, 255, 255); // #FFFFFF
const SURFACE_LOW: Color32 = Color32::from_rgb(233, 234, 236); // #E9EAEC 灰组件
const SURFACE_HIGH: Color32 = Color32::from_rgb(202, 229, 255); // #CAE5FF 浅蓝容器
const FIELD: Color32 = Color32::from_rgb(243, 244, 246); // #F3F4F6
const LINE: Color32 = Color32::from_rgb(229, 230, 232); // #E5E6E8
const TRACK: Color32 = Color32::from_rgb(236, 236, 236); // #ECECEC
const TEXT: Color32 = Color32::from_rgb(19, 19, 19); // #131313
const TEXT2: Color32 = Color32::from_rgb(138, 141, 145); // #8A8D91
const TERT: Color32 = Color32::from_rgb(163, 166, 170);
const PRIMARY: Color32 = Color32::from_rgb(0, 99, 210); // #0063D2
const PRIMARY_DARK: Color32 = Color32::from_rgb(0, 82, 176);
const ON_PRIMARY: Color32 = Color32::from_rgb(255, 255, 255);
const SUCCESS: Color32 = Color32::from_rgb(22, 122, 58);
const SUCCESS_SOFT: Color32 = Color32::from_rgb(231, 244, 236);
const WARN: Color32 = Color32::from_rgb(150, 96, 0);
const WARN_SOFT: Color32 = Color32::from_rgb(255, 244, 228);
const DANGER: Color32 = Color32::from_rgb(184, 42, 42);
const DANGER_SOFT: Color32 = Color32::from_rgb(253, 236, 236);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Appearance,
    Account,
    Hotkey,
    Behavior,
    About,
}

pub struct SettingsApp {
    dir: PathBuf,
    exe: PathBuf,
    cfg: Config,
    notice: Option<String>,
    page: Page,
    page_start: f64,
    pwd1: String,
    pwd2: String,
    show_pwd: bool,
    capturing: bool,
    capture_hint: String,
    status: Option<(String, bool)>,
    last_status: String,
    status_at: f64,
    thumb: Option<egui::TextureHandle>,
    avatar_src: Option<image::RgbaImage>,
    avatar_thumb: Option<egui::TextureHandle>,
    crop_x: i32,
    crop_y: i32,
    zoom_pct: i32,
    autostart_on: bool,
    autostart_msg: Option<(String, bool)>,
    shot_path: Option<PathBuf>,
    shot_frames: u32,
    shot_requested: bool,
    dirty: bool,
}

pub fn run(shot: Option<PathBuf>) -> eframe::Result<()> {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("OhMyLockScreen.exe"));
    let loaded = Config::load(&dir);

    let mut vp = egui::ViewportBuilder::default()
        .with_inner_size([1040.0, 760.0])
        .with_min_inner_size([840.0, 600.0])
        .with_title("OhMyLockScreen 设置");
    // 截图模式放到屏幕外渲染，避免在用户前台弹出窗口抢焦点。
    if shot.is_some() {
        vp = vp
            .with_inner_size([1040.0, 816.0])
            .with_position([-4000.0, -4000.0]);
    }
    let options = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };

    eframe::run_native(
        "OhMyLockScreen 设置",
        options,
        Box::new(move |cc| {
            install_style(&cc.egui_ctx);
            let mut app = SettingsApp::new(dir.clone(), exe.clone(), loaded, shot.clone());
            app.load_previews(&cc.egui_ctx);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    )
}

impl SettingsApp {
    fn new(
        dir: PathBuf,
        exe: PathBuf,
        loaded: crate::config::Loaded,
        shot: Option<PathBuf>,
    ) -> SettingsApp {
        let autostart_on = autostart::enabled(&exe);
        let crop_x = (loaded.config.avatar_offset_x * 100.0).round() as i32;
        let crop_y = (loaded.config.avatar_offset_y * 100.0).round() as i32;
        let zoom_pct = (loaded.config.avatar_zoom * 100.0).round() as i32;
        let page = std::env::args()
            .skip(1)
            .collect::<Vec<_>>()
            .windows(2)
            .find(|w| w[0] == "--page")
            .map(|w| match w[1].to_ascii_lowercase().as_str() {
                "account" => Page::Account,
                "hotkey" | "keys" => Page::Hotkey,
                "behavior" => Page::Behavior,
                "about" => Page::About,
                _ => Page::Appearance,
            })
            .unwrap_or(Page::Appearance);
        SettingsApp {
            dir,
            exe,
            cfg: loaded.config,
            notice: loaded.notice,
            page,
            page_start: 0.0,
            pwd1: String::new(),
            pwd2: String::new(),
            show_pwd: false,
            capturing: false,
            capture_hint: String::new(),
            status: None,
            last_status: String::new(),
            status_at: 0.0,
            thumb: None,
            avatar_src: None,
            avatar_thumb: None,
            crop_x,
            crop_y,
            zoom_pct,
            autostart_on,
            autostart_msg: None,
            shot_path: shot,
            shot_frames: 0,
            shot_requested: false,
            dirty: false,
        }
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    fn resolve(&self, raw: &str) -> Option<PathBuf> {
        let raw = raw.trim();
        if raw.is_empty() {
            return None;
        }
        let p = PathBuf::from(raw);
        Some(if p.is_absolute() { p } else { self.dir.join(p) })
    }

    fn load_previews(&mut self, ctx: &egui::Context) {
        self.thumb = self
            .cfg
            .wallpaper_path(&self.dir)
            .and_then(|p| load_thumb(ctx, "wallpaper-preview", &p));
        self.avatar_src = self
            .resolve(&self.cfg.avatar)
            .and_then(|p| image::open(&p).ok())
            .map(|img| img.to_rgba8());
        self.rebuild_avatar(ctx);
    }

    /// 用和锁屏同一套裁剪参数（gfx::avatar_crop）生成圆形预览，所见即所得。
    fn rebuild_avatar(&mut self, ctx: &egui::Context) {
        self.avatar_thumb = None;
        let Some(src) = &self.avatar_src else {
            return;
        };
        let size = 176u32;
        let crop = gfx::avatar_crop(
            src.width() as i32,
            src.height() as i32,
            self.zoom_pct as f32 / 100.0,
            self.crop_x as f32 / 100.0,
            self.crop_y as f32 / 100.0,
        );
        let radius = size as f32 / 2.0;
        let mut pixels = Vec::with_capacity((size * size) as usize);
        for y in 0..size {
            for x in 0..size {
                let dx = x as f32 + 0.5 - radius;
                let dy = y as f32 + 0.5 - radius;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = ((radius - dist) * 1.5).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    pixels.push(Color32::TRANSPARENT);
                    continue;
                }
                let u = (x as f32 + 0.5) / size as f32;
                let v = (y as f32 + 0.5) / size as f32;
                let sx = (crop.x + (u * crop.size as f32) as i32)
                    .clamp(0, src.width().saturating_sub(1) as i32)
                    as u32;
                let sy = (crop.y + (v * crop.size as f32) as i32)
                    .clamp(0, src.height().saturating_sub(1) as i32)
                    as u32;
                let px = src.get_pixel(sx, sy);
                pixels.push(Color32::from_rgba_unmultiplied(
                    px[0],
                    px[1],
                    px[2],
                    (px[3] as f32 * cov) as u8,
                ));
            }
        }
        let color = egui::ColorImage {
            size: [size as usize, size as usize],
            pixels,
        };
        self.avatar_thumb = Some(ctx.load_texture(
            "avatar-circle",
            color,
            egui::TextureOptions::LINEAR,
        ));
    }

    fn reload(&mut self, ctx: &egui::Context) {
        let loaded = Config::load(&self.dir);
        self.cfg = loaded.config;
        self.crop_x = (self.cfg.avatar_offset_x * 100.0).round() as i32;
        self.crop_y = (self.cfg.avatar_offset_y * 100.0).round() as i32;
        self.zoom_pct = (self.cfg.avatar_zoom * 100.0).round() as i32;
        self.notice = loaded.notice;
        self.pwd1.clear();
        self.pwd2.clear();
        self.capturing = false;
        self.autostart_on = autostart::enabled(&self.exe);
        self.status = Some(("已重新读取 config.json".to_string(), false));
        self.dirty = false;
        self.load_previews(ctx);
    }

    fn commit_crop(&mut self) {
        self.cfg.avatar_offset_x = (self.crop_x as f32 / 100.0).clamp(-1.0, 1.0);
        self.cfg.avatar_offset_y = (self.crop_y as f32 / 100.0).clamp(-1.0, 1.0);
        self.cfg.avatar_zoom = (self.zoom_pct as f32 / 100.0).clamp(1.0, 4.0);
    }

    fn save(&mut self, then_lock: bool) -> bool {
        if !self.pwd1.is_empty() || !self.pwd2.is_empty() {
            if self.pwd1.is_empty() {
                self.status = Some(("密码不能为空".to_string(), true));
                return false;
            }
            if self.pwd1.contains(' ') {
                self.status = Some((
                    "密码不能包含空格（锁屏里空格键只用于唤醒）".to_string(),
                    true,
                ));
                return false;
            }
            if self.pwd1 != self.pwd2 {
                self.status = Some(("两次输入的密码不一致，未保存".to_string(), true));
                return false;
            }
            self.cfg.set_password(&self.pwd1);
            self.pwd1.clear();
            self.pwd2.clear();
        }

        if self.cfg.username.trim().is_empty() {
            self.cfg.username = "User".to_string();
        }
        self.commit_crop();
        if !self.cfg.hotkey.valid() {
            self.cfg.hotkey = Hotkey::fixed_escape();
        }

        match self.cfg.save(&self.dir) {
            Ok(()) => {
                self.notice = None;
                self.dirty = false;
                self.status = Some((
                    if then_lock {
                        "已保存，正在进入伪锁屏…".to_string()
                    } else {
                        "已保存到 config.json；锁屏启动时重新读取，没有缓存".to_string()
                    },
                    false,
                ));
                true
            }
            Err(e) => {
                self.status = Some((format!("保存失败：{}", e), true));
                false
            }
        }
    }

    fn handle_hotkey_capture(&mut self, ctx: &egui::Context) {
        if !self.capturing {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if key == egui::Key::Escape {
                    self.capturing = false;
                    self.capture_hint = "已取消，保留原快捷键".to_string();
                    return;
                }
                if let Some(name) = key_name(key) {
                    let hk = Hotkey {
                        ctrl: modifiers.ctrl,
                        alt: modifiers.alt,
                        shift: modifiers.shift,
                        key: name.to_string(),
                    };
                    if hk.valid() {
                        if hk == Hotkey::fixed_escape() {
                            self.capture_hint =
                                "这是固定的最终逃生门，不能改；请换一组（Esc 取消）".to_string();
                        } else {
                            self.cfg.hotkey = hk;
                            self.capturing = false;
                            self.dirty = true;
                            self.capture_hint = "已记录，点“保存设置”后生效".to_string();
                            self.status = Some((
                                format!(
                                    "自定义退出快捷键已设为 {}，保存后下一次锁屏生效",
                                    self.cfg.hotkey.label()
                                ),
                                false,
                            ));
                        }
                    } else {
                        self.capture_hint =
                            "无效：需要 Ctrl/Alt/Shift 中至少两个 + 一个普通键，请再按一次（Esc 取消）"
                                .to_string();
                    }
                } else {
                    self.capture_hint =
                        "不支持的键，请用字母、数字、F1–F12、空格、Tab 或 Enter（Esc 取消）"
                            .to_string();
                }
                return;
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        if self.shot_path.is_none() {
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Screenshot { image, .. } = ev {
                if let Some(path) = self.shot_path.take() {
                    save_color_image(&image, &path);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.shot_frames += 1;
        if self.shot_frames >= 6 && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }

    fn launch_lock(&mut self, ctx: &egui::Context) {
        if self.save(true) {
            match std::process::Command::new(&self.exe).arg("--lock").spawn() {
                Ok(_) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => {
                    self.status = Some((format!("启动锁屏失败：{}", e), true));
                }
            }
        }
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_hotkey_capture(ctx);
        self.handle_screenshot(ctx);

        let now = ctx.input(|i| i.time);
        // 状态提示变化时记下时间：淡入 + 轻微上移（220ms 标准曲线）。
        let current_status = self.status.as_ref().map(|s| s.0.clone()).unwrap_or_default();
        if current_status != self.last_status {
            self.last_status = current_status;
            self.status_at = now;
        }

        egui::SidePanel::left("muse-nav")
            .resizable(false)
            .exact_width(220.0)
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin {
                        left: 14.0,
                        right: 10.0,
                        top: 20.0,
                        bottom: 16.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, Rounding::same(10.0), PRIMARY);
                    ui.painter().circle_stroke(
                        rect.center(),
                        6.5,
                        Stroke::new(1.8_f32, ON_PRIMARY),
                    );
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.add_space(0.0);
                        ui.label(RichText::new("OhMyLockScreen").size(14.5).strong().color(TEXT));
                        ui.label(RichText::new("伪锁屏设置").size(11.0).color(TEXT2));
                    });
                });
                ui.add_space(22.0);

                for (page, label, sub, icon) in [
                    (Page::Appearance, "外观", "壁纸 · 头像", NavIcon::Appearance),
                    (Page::Account, "账户", "用户名 · 密码", NavIcon::Account),
                    (Page::Hotkey, "快捷键", "退出组合键", NavIcon::Hotkey),
                    (Page::Behavior, "行为", "自启 · 唤醒 · 显示", NavIcon::Behavior),
                    (Page::About, "关于", "安全说明 · 配置", NavIcon::About),
                ] {
                    if nav_item(ui, label, sub, icon, self.page == page) {
                        if self.page != page {
                            self.page = page;
                            self.page_start = now;
                        }
                    }
                    ui.add_space(4.0);
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    if ghost_button(ui, "退出设置").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("仅视觉遮挡，不是安全锁").size(11.0).color(TEXT2));
                });
            });

        egui::TopBottomPanel::bottom("muse-footer")
            .frame(
                egui::Frame::none().fill(BG).inner_margin(Margin {
                    left: 16.0,
                    right: 20.0,
                    top: 10.0,
                    bottom: 14.0,
                }),
            )
            .show(ctx, |ui| {
                // 内缩顶部细分隔线（14px 边距）。
                let r = ui.max_rect();
                ui.painter().hline(
                    (r.left() + 2.0)..=(r.right() - 2.0),
                    r.top() - 5.0,
                    Stroke::new(1.0_f32, LINE),
                );
                ui.horizontal(|ui| {
                    if primary_button(ui, "保存设置") {
                        self.save(false);
                    }
                    if primary_button(ui, "立即进入伪锁屏") {
                        self.launch_lock(ctx);
                    }
                    if ghost_button(ui, "重新读取").clicked() {
                        self.reload(ctx);
                    }
                    if ghost_button(ui, "放弃修改").clicked() {
                        self.reload(ctx);
                        self.status = Some(("已放弃未保存的修改".to_string(), false));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (txt, col) = if self.dirty {
                            ("有未保存的修改", WARN)
                        } else {
                            ("所有修改已保存", TEXT2)
                        };
                        ui.label(RichText::new(txt).size(12.0).color(col));
                        if let Some((msg, err)) = &self.status {
                            ui.add_space(6.0);
                            let p = (((now - self.status_at) / 0.22).clamp(0.0, 1.0)) as f32;
                            let k = muse_ease(p);
                            if p < 1.0 {
                                ctx.request_repaint();
                            }
                            // 提示淡入 + 轻微上移，不用硬切。
                            let (bg, fg) = if *err {
                                (DANGER_SOFT, DANGER)
                            } else {
                                (SUCCESS_SOFT, SUCCESS)
                            };
                            egui::Frame::none()
                                .fill(bg)
                                .rounding(Rounding::same(999.0))
                                .inner_margin(Margin::symmetric(12.0, 5.0))
                                .show(ui, |ui| {
                                    ui.set_opacity(k);
                                    ui.add_space((1.0 - k) * 3.0);
                                    ui.label(RichText::new(msg).size(12.0).color(fg));
                                });
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin {
                        left: 6.0,
                        right: 20.0,
                        top: 20.0,
                        bottom: 10.0,
                    }),
            )
            .show(ctx, |ui| {
                if let Some(n) = self.notice.clone() {
                    egui::Frame::none()
                        .fill(SURFACE)
                        .rounding(Rounding::same(16.0))
                        .inner_margin(Margin::symmetric(14.0, 10.0))
                        .shadow(Shadow {
                            offset: egui::vec2(0.0, 2.0),
                            blur: 10.0,
                            spread: 0.0,
                            color: Color32::from_black_alpha(10),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(r.center(), 3.5, WARN);
                                ui.label(RichText::new(n).size(13.0).color(TEXT));
                            });
                        });
                    ui.add_space(10.0);
                }

                // 页面切换：220ms cubic-bezier(0.2,0,0,1) 淡入 + 轻微上移，无硬切、无过冲。
                let page_p = (((now - self.page_start) / 0.22).clamp(0.0, 1.0)) as f32;
                let page_k = muse_ease(page_p);
                if page_p < 1.0 {
                    ctx.request_repaint();
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_opacity(page_k);
                        ui.add_space((1.0 - page_k) * 6.0);
                        match self.page {
                            Page::Appearance => self.page_appearance(ui, ctx),
                            Page::Account => self.page_account(ui),
                            Page::Hotkey => self.page_hotkey(ui),
                            Page::Behavior => self.page_behavior(ui),
                            Page::About => self.page_about(ui),
                        }
                        ui.add_space(28.0);
                    });
            });
    }
}

impl SettingsApp {
    fn page_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_header(ui, "外观", "锁屏的壁纸与头像。改完立即保存，下一次锁屏生效。");
        ui.add_space(12.0);

        card(
            ui,
            "锁屏壁纸",
            Some("支持 JPG / PNG / BMP / GIF；文件缺失或损坏时自动回退到默认冷灰背景，不会崩。"),
            |ui| {
                ui.horizontal(|ui| {
                    match self.thumb.clone() {
                        Some(tex) => {
                            let size = tex.size_vec2();
                            let scale = (252.0 / size.x).min(132.0 / size.y).min(1.0);
                            let show = size * scale;
                            egui::Frame::none()
                                .rounding(Rounding::same(14.0))
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Image::new(egui::load::SizedTexture::new(
                                            tex.id(),
                                            show,
                                        ))
                                        .rounding(Rounding::same(13.0)),
                                    );
                                });
                        }
                        None => {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(252.0, 132.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, Rounding::same(14.0), SURFACE_LOW);
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                "默认冷灰背景",
                                FontId::new(14.0, FontFamily::Proportional),
                                TEXT2,
                            );
                        }
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        let is_set = !self.cfg.wallpaper.trim().is_empty();
                        let shown = if is_set {
                            self.cfg
                                .wallpaper
                                .rsplit(['\\', '/'])
                                .next()
                                .unwrap_or(&self.cfg.wallpaper)
                                .to_string()
                        } else {
                            "未设置（默认冷灰背景）".to_string()
                        };
                        ui.label(RichText::new(shown).size(15.0).strong().color(TEXT));
                        if is_set {
                            ui.label(
                                RichText::new(&self.cfg.wallpaper).size(11.5).color(TEXT2),
                            );
                        }
                        if self.thumb.is_some() {
                            ui.label(RichText::new("预览正常").size(12.0).color(SUCCESS));
                        } else if is_set {
                            ui.label(
                                RichText::new("无法预览：文件不存在或格式不支持，锁屏会回退默认背景")
                                    .size(12.0)
                                    .color(WARN),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, "浏览…") {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("图片", &["jpg", "jpeg", "png", "bmp", "gif", "webp"])
                                    .pick_file()
                                {
                                    self.cfg.wallpaper = path.to_string_lossy().to_string();
                                    self.load_previews(ctx);
                                    self.save(false);
                                }
                            }
                            if ghost_button(ui, "清除").clicked() && is_set {
                                self.cfg.wallpaper.clear();
                                self.load_previews(ctx);
                                self.save(false);
                            }
                        });
                    });
                });
            },
        );

        card(
            ui,
            "头像",
            Some("自定义头像会等比缩放、平移后圆形裁切；不设置则用用户名首字母。"),
            |ui| {
                ui.horizontal(|ui| {
                    match self.avatar_thumb.clone() {
                        Some(tex) => {
                            // 只分配一次：Image 自身占据 132×132 的格子，圆环画在它的矩形上。
                            let resp = ui.add(
                                egui::Image::new(egui::load::SizedTexture::new(
                                    tex.id(),
                                    egui::vec2(132.0, 132.0),
                                ))
                                .rounding(Rounding::same(66.0)),
                            );
                            ui.painter().circle_stroke(
                                resp.rect.center(),
                                65.0,
                                Stroke::new(2.0_f32, SURFACE_LOW),
                            );
                        }
                        None => {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(132.0, 132.0),
                                egui::Sense::hover(),
                            );
                            let c = rect.center();
                            ui.painter().circle_filled(c, 64.0, SURFACE_LOW);
                            let letter = self
                                .cfg
                                .username
                                .chars()
                                .find(|c| !c.is_whitespace())
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_else(|| "?".to_string());
                            ui.painter().text(
                                c,
                                Align2::CENTER_CENTER,
                                letter,
                                FontId::new(52.0, FontFamily::Proportional),
                                TEXT,
                            );
                        }
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        let is_set = !self.cfg.avatar.trim().is_empty();
                        let shown = if is_set {
                            self.cfg
                                .avatar
                                .rsplit(['\\', '/'])
                                .next()
                                .unwrap_or(&self.cfg.avatar)
                                .to_string()
                        } else {
                            "未设置（使用首字母）".to_string()
                        };
                        ui.label(RichText::new(shown).size(15.0).strong().color(TEXT));
                        ui.label(
                            RichText::new("左侧圆形预览与锁屏完全一致，拖动滑块实时更新。")
                                .size(12.0)
                                .color(TEXT2),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if primary_button(ui, "浏览…") {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("图片", &["jpg", "jpeg", "png", "bmp", "gif", "webp"])
                                    .pick_file()
                                {
                                    self.cfg.avatar = path.to_string_lossy().to_string();
                                    self.crop_x = 0;
                                    self.crop_y = 0;
                                    self.zoom_pct = 100;
                                    self.load_previews(ctx);
                                    self.save(false);
                                }
                            }
                            if ghost_button(ui, "清除").clicked() && is_set {
                                self.cfg.avatar.clear();
                                self.avatar_src = None;
                                self.avatar_thumb = None;
                                self.save(false);
                            }
                        });
                        if is_set && self.avatar_thumb.is_none() {
                            ui.label(
                                RichText::new("无法预览：文件不存在或格式不支持，锁屏会回退首字母")
                                    .size(12.0)
                                    .color(WARN),
                            );
                        }
                    });
                });

                ui.add_space(10.0);
                row_separator(ui);
                ui.add_space(6.0);
                let has_avatar = self.avatar_thumb.is_some();
                ui.add_enabled_ui(has_avatar, |ui| {
                    ui.spacing_mut().slider_width = 300.0;
                    let mut changed = false;
                    changed |= ui
                        .add(egui::Slider::new(&mut self.zoom_pct, 100..=400).text("缩放 %"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut self.crop_x, -100..=100).text("水平位置"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut self.crop_y, -100..=100).text("垂直位置"))
                        .changed();
                    if changed {
                        self.rebuild_avatar(ctx);
                        self.commit_crop();
                        let _ = self.cfg.save(&self.dir);
                        self.dirty = true;
                    }
                });
                if !has_avatar {
                    ui.label(
                        RichText::new("先选择一张头像图片，再用滑块调整裁剪。")
                            .size(12.0)
                            .color(TEXT2),
                    );
                }
            },
        );

        card(ui, "锁屏显示", None, |ui| {
            let mut changed = false;
            changed |= toggle_row(
                ui,
                "24 小时制时钟",
                &mut self.cfg.clock_24h,
                "关闭后锁屏显示 AM / PM",
            );
            row_separator(ui);
            changed |= toggle_row(
                ui,
                "显示右下角紧急退出提示",
                &mut self.cfg.show_escape_hint,
                "默认关闭，避免告诉路过的人怎么退出",
            );
            row_separator(ui);
            changed |= toggle_row(
                ui,
                "只遮住主显示器",
                &mut self.cfg.primary_only,
                "关闭 = 覆盖所有显示器（默认）",
            );
            if changed {
                self.dirty = true;
            }
        });
    }

    fn page_account(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "账户", "登录锁屏时显示的用户名、密码和提示文字。");
        ui.add_space(12.0);

        card(ui, "用户名", None, |ui| {
            let resp = field(ui, &mut self.cfg.username, false, "显示在头像下方的名字");
            if resp.changed() {
                self.dirty = true;
            }
            ui.label(
                RichText::new("头像未设置自定义图片时，会显示用户名的大写首字母。")
                    .size(12.0)
                    .color(TEXT2),
            );
        });

        card(
            ui,
            "密码",
            Some("只保存加盐 SHA-256 哈希，不保存明文。但它不是安全锁，见「关于」。"),
            |ui| {
                let has_pwd = !self.cfg.password_hash.is_empty();
                let (label, fg, bg) = if has_pwd {
                    ("已设置密码", SUCCESS, SUCCESS_SOFT)
                } else {
                    ("尚未设置密码", WARN, WARN_SOFT)
                };
                egui::Frame::none()
                    .fill(bg)
                    .rounding(Rounding::same(999.0))
                    .inner_margin(Margin::symmetric(12.0, 5.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(label).size(12.5).strong().color(fg));
                    });
                ui.add_space(8.0);
                ui.label(RichText::new("新密码").size(13.0).color(TEXT2));
                let mut r1 = field(
                    ui,
                    &mut self.pwd1,
                    !self.show_pwd,
                    "输入新密码（留空表示不修改）",
                );
                ui.label(RichText::new("确认密码").size(13.0).color(TEXT2));
                let mut r2 = field(ui, &mut self.pwd2, !self.show_pwd, "再次输入以确认");
                let changed = r1.changed() | r2.changed();
                let _ = changed;
                if r1.lost_focus() || r2.lost_focus() {
                    // 只是记录焦点，保存由按钮/底部“保存设置”触发。
                }
                toggle_row(ui, "显示密码", &mut self.show_pwd, "");
                ui.label(
                    RichText::new("留空表示不修改；不支持空格（锁屏里空格键只用于唤醒）。")
                        .size(12.0)
                        .color(TEXT2),
                );
                ui.add_space(8.0);
                if primary_button(ui, "更新密码") {
                    if self.pwd1.is_empty() {
                        self.status = Some(("密码不能为空".to_string(), true));
                    } else if self.pwd1.contains(' ') {
                        self.status = Some((
                            "密码不能包含空格（锁屏里空格键只用于唤醒）".to_string(),
                            true,
                        ));
                    } else if self.pwd1 != self.pwd2 {
                        self.status = Some(("两次输入的密码不一致，未保存".to_string(), true));
                    } else {
                        self.cfg.set_password(&self.pwd1);
                        self.pwd1.clear();
                        self.pwd2.clear();
                        self.save(false);
                    }
                }
            },
        );

        card(
            ui,
            "提示文字",
            Some("显示在密码框下方的小字。防窥默认留空。"),
            |ui| {
                let resp = field(ui, &mut self.cfg.hint, false, "留空 = 不显示任何提示");
                if resp.changed() {
                    self.dirty = true;
                }
            },
        );
    }

    fn page_hotkey(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "快捷键",
            "退出伪锁屏的组合键。固定逃生门永远有效，不依赖这里的设置。",
        );
        ui.add_space(12.0);

        card(ui, "自定义退出快捷键", None, |ui| {
            egui::Frame::none()
                .fill(SURFACE_LOW)
                .rounding(Rounding::same(14.0))
                .inner_margin(Margin::symmetric(18.0, 12.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(self.cfg.hotkey.label())
                            .size(20.0)
                            .strong()
                            .color(TEXT),
                    );
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if primary_button(
                    ui,
                    if self.capturing {
                        "请按组合键…（Esc 取消）"
                    } else {
                        "重新设置"
                    },
                ) {
                    self.capturing = true;
                    self.capture_hint =
                        "请按下：Ctrl/Alt/Shift 里至少两个 + 一个普通键".to_string();
                }
                if self.capturing && ghost_button(ui, "取消").clicked() {
                    self.capturing = false;
                    self.capture_hint = "已取消，保留原快捷键".to_string();
                }
            });
            if !self.capture_hint.is_empty() {
                ui.label(
                    RichText::new(&self.capture_hint)
                        .size(12.5)
                        .color(PRIMARY),
                );
            }
            ui.label(
                RichText::new("规则：至少两个 Ctrl / Alt / Shift 修饰键 + 一个字母/数字/F1–F12/空格/Tab/Enter；不允许单个键。")
                    .size(12.0).color(TEXT2),
            );
        });

        card(ui, "固定逃生门（不可修改）", None, |ui| {
            egui::Frame::none()
                .fill(SURFACE_LOW)
                .rounding(Rounding::same(14.0))
                .inner_margin(Margin::symmetric(18.0, 12.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, PRIMARY);
                        ui.label(
                            RichText::new("Ctrl + Alt + Shift + Q")
                                .size(18.0)
                                .strong()
                                .color(TEXT),
                        );
                    });
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new("这是写死在程序里的最终逃生门，不依赖密码、配置文件或上面的自定义设置；任何时候按下都会退出伪锁屏（连按两次立即强制退出）。")
                    .size(12.5).color(TEXT2),
            );
        });

        card(ui, "其他退出方式", None, |ui| {
            ui.label(
                RichText::new("· 按住 Ctrl + Alt + Shift 约 2.5 秒")
                    .size(13.0)
                    .color(TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new("· 连按两次紧急快捷键立即结束进程")
                    .size(13.0)
                    .color(TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new("· Ctrl + Alt + Del → 任务管理器结束进程（系统级，钩子拦不住）")
                    .size(13.0)
                    .color(TEXT),
            );
        });
    }

    fn page_behavior(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "行为", "开机自启、唤醒回退、解锁与时钟。");
        ui.add_space(12.0);

        card(
            ui,
            "开机自启",
            Some("写入当前用户注册表 Run 项；开机时以 --lock 参数直接进入伪锁屏。"),
            |ui| {
                let mut on = self.autostart_on;
                ui.horizontal(|ui| {
                    if toggle(ui, &mut on) {
                        let result = if on {
                            autostart::enable(&self.exe)
                        } else {
                            autostart::disable()
                        };
                        self.autostart_on = autostart::enabled(&self.exe);
                        self.autostart_msg = Some(match result {
                            Ok(()) => (
                                format!(
                                    "注册表实际状态：{}",
                                    if self.autostart_on {
                                        "已启用"
                                    } else {
                                        "未启用"
                                    }
                                ),
                                false,
                            ),
                            Err(e) => (e, true),
                        });
                    }
                    ui.label(
                        RichText::new("登录 Windows 后自动进入伪锁屏")
                            .size(14.0)
                            .color(TEXT),
                    );
                });
                ui.label(
                    RichText::new(format!(
                        "注册表实际状态：{}",
                        if self.autostart_on {
                            "已启用"
                        } else {
                            "未启用"
                        }
                    ))
                    .size(12.0)
                    .color(if self.autostart_on { SUCCESS } else { TEXT2 }),
                );
                if let Some((msg, err)) = &self.autostart_msg {
                    ui.label(
                        RichText::new(msg)
                            .size(12.0)
                            .color(if *err { DANGER } else { SUCCESS }),
                    );
                }
            },
        );

        card(
            ui,
            "解锁与唤醒",
            Some("唤醒后一段时间无操作会自动淡回静默态，并清空已输入的密码。"),
            |ui| {
                let mut changed = false;
                changed |= slider_u32(
                    ui,
                    "唤醒后回退到静默（秒）",
                    &mut self.cfg.awake_timeout_seconds,
                    0..=300,
                    "0 = 永不回退",
                );
                changed |= slider_u32(
                    ui,
                    "错误次数上限",
                    &mut self.cfg.max_attempts,
                    0..=20,
                    "0 = 不限",
                );
                changed |= slider_u32(
                    ui,
                    "超限冷却（秒）",
                    &mut self.cfg.cooldown_seconds,
                    0..=120,
                    "",
                );
                changed |= slider_u32(
                    ui,
                    "解锁淡出时长（毫秒）",
                    &mut self.cfg.fade_ms,
                    80..=1500,
                    "",
                );
                if changed {
                    self.dirty = true;
                }
            },
        );

        card(ui, "迁移说明", None, |ui| {
            ui.label(
                RichText::new("旧版本里的“显示密码”“提示文字”等开关仍在「外观」「账户」页；防窥默认保持提示留空、不显示右下角快捷键提示。")
                    .size(12.0).color(TEXT2),
            );
        });
    }

    fn page_about(&mut self, ui: &mut egui::Ui) {
        page_header(ui, "关于", "这个程序是什么、不是什么。");
        ui.add_space(12.0);

        card(ui, "这不是安全锁", None, |ui| {
            ui.label(
                RichText::new("它只是一个盖在所有窗口最上层的全屏窗口：Windows 本身没有锁、也没有挂起，底下的程序、声音、下载和任务照常运行。它只能挡住视线，不能保护数据安全。")
                    .size(13.5).color(TEXT),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("要真正锁住电脑，请用 Win + L。")
                    .size(13.5)
                    .strong()
                    .color(PRIMARY),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("密码以随机盐 + SHA-256 哈希保存在 config.json，不保存明文；但 SHA-256 速度快、不是专门的密码派生函数，能读到配置文件的人可以离线暴力尝试，所以别把它当成真正的安全存储。")
                    .size(12.5).color(TEXT2),
            );
        });

        card(ui, "文件位置", None, |ui| {
            ui.label(
                RichText::new(format!("程序：{}", self.exe.display()))
                    .size(12.0)
                    .color(TEXT2),
            );
            ui.label(
                RichText::new(format!("配置：{}", self.config_path().display()))
                    .size(12.0)
                    .color(TEXT2),
            );
            ui.label(
                RichText::new(format!("日志：{}", self.dir.join("runtime.log").display()))
                    .size(12.0)
                    .color(TEXT2),
            );
        });

        card(ui, "版本", None, |ui| {
            ui.label(
                RichText::new("OhMyLockScreen 1.3 · Muse 冷中性风格")
                    .size(13.0)
                    .color(TEXT),
            );
            ui.label(
                RichText::new("设置界面与锁屏共用一个可执行文件：不带参数启动设置，--lock 直接进入锁屏。")
                    .size(12.5)
                    .color(TEXT2),
            );
        });
    }
}

// ======================= Muse 小组件 =======================

fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(26.0).strong().color(TEXT));
    ui.add_space(2.0);
    ui.label(RichText::new(subtitle).size(13.0).color(TEXT2));
}

#[derive(Clone, Copy)]
enum NavIcon {
    Appearance,
    Account,
    Hotkey,
    Behavior,
    About,
}

/// 圆角线条小图标：选中用实心/强调蓝，未选中冷灰。
fn paint_nav_icon(ui: &egui::Ui, center: Pos2, icon: NavIcon, color: Color32) {
    let p = ui.painter();
    let stroke = Stroke::new(1.6_f32, color);
    match icon {
        NavIcon::Appearance => {
            let r = Rect::from_center_size(center, egui::vec2(15.0, 15.0));
            p.rect_stroke(r, Rounding::same(4.0), stroke);
            p.circle_filled(center + egui::vec2(0.0, -2.0), 2.0, color);
            p.rect_filled(
                Rect::from_min_max(
                    center + egui::vec2(-5.0, 2.0),
                    center + egui::vec2(5.0, 5.0),
                ),
                Rounding::same(1.5),
                color,
            );
        }
        NavIcon::Account => {
            p.circle_stroke(center + egui::vec2(0.0, -3.5), 3.6, stroke);
            let mut pts = Vec::new();
            for i in 0..=16 {
                let t = i as f32 / 16.0;
                let ang = std::f32::consts::PI * (1.0 - t);
                pts.push(center + egui::vec2(ang.cos() * 8.0, 8.5 - ang.sin() * 6.0));
            }
            p.add(egui::Shape::line(pts, stroke));
        }
        NavIcon::Hotkey => {
            let r = Rect::from_center_size(center, egui::vec2(18.0, 13.0));
            p.rect_stroke(r, Rounding::same(3.5), stroke);
            p.rect_filled(
                Rect::from_center_size(center + egui::vec2(0.0, 3.2), egui::vec2(7.0, 1.8)),
                Rounding::same(1.0),
                color,
            );
            for dx in [-5.0, 0.0, 5.0] {
                p.circle_filled(center + egui::vec2(dx, -2.4), 1.0, color);
            }
        }
        NavIcon::Behavior => {
            for (dy, kx) in [(-4.5, -3.0), (0.0, 3.0), (4.5, -1.0)] {
                p.hline(
                    (center.x - 8.0)..=(center.x + 8.0),
                    center.y + dy,
                    stroke,
                );
                p.circle_filled(Pos2::new(center.x + kx, center.y + dy), 2.2, color);
            }
        }
        NavIcon::About => {
            p.circle_stroke(center, 8.0, stroke);
            p.circle_filled(center + egui::vec2(0.0, -3.6), 1.1, color);
            p.vline(center.x, (center.y - 0.6)..=(center.y + 4.6), stroke);
        }
    }
}

fn nav_item(
    ui: &mut egui::Ui,
    label: &str,
    sub: &str,
    icon: NavIcon,
    selected: bool,
) -> bool {
    let desired = egui::vec2(ui.available_width(), 54.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let ctx = ui.ctx().clone();
    // 选中态用浅蓝容器淡入，不硬切。
    let sel_t = ctx.animate_bool_with_time(resp.id.with("sel"), selected, 0.18);
    let hov_t = ctx.animate_bool_with_time(resp.id.with("hov"), resp.hovered(), 0.14);
    let painter = ui.painter();
    let bg_rect = rect.shrink2(egui::vec2(0.0, 2.0));
    let hover_col = Color32::from_rgb(237, 239, 242);
    let base = mix(Color32::TRANSPARENT, hover_col, hov_t);
    let fill = mix(base, SURFACE_HIGH, sel_t);
    if fill.a() > 0 {
        painter.rect_filled(bg_rect, Rounding::same(14.0), fill);
    }
    let icon_center = Pos2::new(rect.left() + 26.0, rect.center().y);
    paint_nav_icon(
        ui,
        icon_center,
        icon,
        mix(TEXT2, PRIMARY, sel_t.max(0.0)),
    );
    let text_x = rect.left() + 46.0;
    let label_col = mix(TEXT, PRIMARY_DARK, sel_t);
    painter.text(
        Pos2::new(text_x, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(15.0, FontFamily::Proportional),
        label_col,
    );
    painter.text(
        Pos2::new(text_x, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        sub,
        FontId::new(10.5, FontFamily::Proportional),
        mix(TEXT2, PRIMARY_DARK, sel_t * 0.8),
    );
    resp.clicked()
}

fn row_separator(ui: &mut egui::Ui) {
    let r = ui.available_rect_before_wrap();
    let y = ui.cursor().top() + 1.0;
    ui.painter()
        .hline((r.left() + 2.0)..=(r.right() - 2.0), y, Stroke::new(1.0_f32, LINE));
    ui.add_space(6.0);
}

fn card<R>(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let inner = egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(18.0))
        .inner_margin(Margin::symmetric(20.0, 16.0))
        .shadow(Shadow {
            offset: egui::vec2(0.0, 2.0),
            blur: 10.0,
            spread: 0.0,
            color: Color32::from_black_alpha(10),
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
            ui.add_space(2.0);
            if let Some(s) = subtitle {
                ui.label(RichText::new(s).size(12.5).color(TEXT2));
            }
            ui.add_space(10.0);
            body(ui)
        })
        .inner;
    ui.add_space(12.0);
    inner
}

fn primary_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = PRIMARY;
        w.inactive.bg_fill = PRIMARY;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, ON_PRIMARY);
        w.inactive.bg_stroke = Stroke::NONE;
        w.hovered.weak_bg_fill = PRIMARY_DARK;
        w.hovered.bg_fill = PRIMARY_DARK;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, ON_PRIMARY);
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.rounding = Rounding::same(999.0);
        w.active.weak_bg_fill = Color32::from_rgb(0, 68, 148);
        w.active.bg_fill = Color32::from_rgb(0, 68, 148);
        w.active.fg_stroke = Stroke::new(1.0_f32, ON_PRIMARY);
        w.active.bg_stroke = Stroke::NONE;
        w.active.rounding = Rounding::same(999.0);
        ui.add(
            egui::Button::new(RichText::new(text).size(14.0).strong())
                .rounding(Rounding::same(999.0))
                .min_size(egui::vec2(0.0, 38.0)),
        )
        .clicked()
    })
    .inner
}

fn ghost_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0_f32, PRIMARY);
        w.hovered.weak_bg_fill = SURFACE_LOW;
        w.hovered.bg_fill = SURFACE_LOW;
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = Stroke::new(1.0_f32, PRIMARY_DARK);
        w.active.weak_bg_fill = Color32::from_rgb(220, 222, 226);
        w.active.bg_fill = Color32::from_rgb(220, 222, 226);
        w.active.bg_stroke = Stroke::NONE;
        ui.add(
            egui::Button::new(RichText::new(text).size(14.0))
                .rounding(Rounding::same(999.0))
                .min_size(egui::vec2(0.0, 36.0)),
        )
    })
    .inner
}

fn field(ui: &mut egui::Ui, value: &mut String, password: bool, hint: &str) -> egui::Response {
    egui::Frame::none()
        .fill(FIELD)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(Margin::symmetric(12.0, 7.0))
        .show(ui, |ui| {
            ui.set_min_width(280.0);
            ui.add(
                egui::TextEdit::singleline(value)
                    .password(password)
                    .hint_text(RichText::new(hint).color(TEXT2))
                    .frame(false)
                    .desired_width(ui.available_width().max(240.0))
                    .font(FontId::new(15.0, FontFamily::Proportional)),
            )
        })
        .inner
}

/// 胶囊开关：#ECECEC 轨道 + 白色圆形旋钮；使用阻尼比 0.85 的弹簧动画，选中为强调蓝。
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(46.0, 26.0), egui::Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let target = if *on { 1.0_f32 } else { 0.0_f32 };
    let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.05);
    let id = resp.id.with("spring");
    let mut p: f32 = ui.data_mut(|d| *d.get_temp_mut_or(id, target));
    // 线性进度按 220ms 走完；视觉位移再过 spring 曲线。
    let step = dt / 0.22;
    if p < target {
        p = (p + step).min(target);
    } else if p > target {
        p = (p - step).max(target);
    }
    ui.data_mut(|d| d.insert_temp(id, p));
    if (p - target).abs() > 0.0005 {
        ui.ctx().request_repaint();
    }
    let k = toggle_spring(p);
    let track = mix(TRACK, PRIMARY, k.clamp(0.0, 1.0));
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(13.0), track);
    let r = 10.0;
    let cx = egui::lerp((rect.left() + r + 3.0)..=(rect.right() - r - 3.0), k);
    let center = egui::pos2(cx, rect.center().y);
    painter.circle_filled(center + egui::vec2(0.0, 1.0), r, Color32::from_black_alpha(28));
    painter.circle_filled(center, r, SURFACE);
    changed
}

fn toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool, hint: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.set_min_height(48.0);
        ui.vertical(|ui| {
            ui.add_space(5.0);
            ui.label(RichText::new(label).size(14.0).color(TEXT));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.5).color(TEXT2));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = toggle(ui, value);
        });
    });
    changed
}

fn slider_u32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    hint: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.0).color(TEXT));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(11.5).color(TEXT2));
        }
    });
    let changed = ui
        .add(egui::Slider::new(value, range).show_value(true))
        .changed();
    ui.add_space(4.0);
    changed
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    let alpha = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        alpha,
    )
}

fn key_name(key: egui::Key) -> Option<&'static str> {
    let n = key.name();
    match n {
        "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H" | "I" | "J" | "K" | "L" | "M" | "N"
        | "O" | "P" | "Q" | "R" | "S" | "T" | "U" | "V" | "W" | "X" | "Y" | "Z" => Some(n),
        "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => Some(n),
        "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F7" | "F8" | "F9" | "F10" | "F11" | "F12" => {
            Some(n)
        }
        "Space" => Some("SPACE"),
        "Tab" => Some("TAB"),
        "Enter" => Some("ENTER"),
        _ => None,
    }
}

fn install_style(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut v = egui::Visuals::light();
    v.override_text_color = Some(TEXT);
    v.window_fill = BG;
    v.panel_fill = BG;
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = SURFACE_LOW;
    v.window_rounding = Rounding::same(16.0);
    v.window_stroke = Stroke::new(1.0_f32, LINE);
    v.window_shadow = Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(24),
    };
    v.popup_shadow = Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: Color32::from_black_alpha(20),
    };
    v.selection.bg_fill = SURFACE_HIGH;
    v.selection.stroke = Stroke::new(1.0_f32, PRIMARY);
    v.hyperlink_color = PRIMARY;
    v.striped = false;

    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.weak_bg_fill = SURFACE;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT2);
    v.widgets.noninteractive.rounding = Rounding::same(12.0);

    v.widgets.inactive.bg_fill = TRACK;
    v.widgets.inactive.weak_bg_fill = TRACK;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.rounding = Rounding::same(12.0);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = SURFACE_LOW;
    v.widgets.hovered.weak_bg_fill = SURFACE_LOW;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(210, 213, 217));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.hovered.rounding = Rounding::same(12.0);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = PRIMARY;
    v.widgets.active.weak_bg_fill = PRIMARY;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, PRIMARY);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, ON_PRIMARY);
    v.widgets.active.rounding = Rounding::same(12.0);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = SURFACE_LOW;
    v.widgets.open.weak_bg_fill = SURFACE_LOW;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, LINE);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.open.rounding = Rounding::same(12.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 8.0);
    style.spacing.window_margin = Margin::same(16.0);
    style.spacing.interact_size.y = 34.0;
    style.spacing.slider_width = 260.0;
    style.text_styles = [
        (
            egui::TextStyle::Heading,
            egui::FontId::new(26.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Body,
            egui::FontId::new(15.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            egui::FontId::new(14.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Small,
            egui::FontId::new(12.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::new(14.0, egui::FontFamily::Monospace),
        ),
    ]
    .into();
    ctx.set_style(style);
}

fn install_fonts(ctx: &egui::Context) {
    if let Some((_path, bytes)) = find_cjk_font() {
        let mut fonts = egui::FontDefinitions::default();
        fonts
            .font_data
            .insert("cjk".to_owned(), egui::FontData::from_owned(bytes));
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, "cjk".to_owned());
        }
        if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
            list.push("cjk".to_owned());
        }
        ctx.set_fonts(fonts);
    }
}

fn find_cjk_font() -> Option<(String, Vec<u8>)> {
    let candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyh.ttf",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];
    for c in candidates {
        if let Ok(bytes) = std::fs::read(c) {
            if ab_glyph::FontVec::try_from_vec_and_index(bytes.clone(), 0).is_ok() {
                return Some((c.to_string(), bytes));
            }
        }
    }
    None
}

fn load_thumb(ctx: &egui::Context, name: &str, path: &Path) -> Option<egui::TextureHandle> {
    let img = image::open(path).ok()?;
    let img = img.thumbnail(640, 360);
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

fn save_color_image(img: &egui::ColorImage, path: &Path) {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for px in &img.pixels {
        let [r, g, b, a] = px.to_array();
        buf.extend_from_slice(&[r, g, b, a]);
    }
    if let Some(out) = image::RgbaImage::from_raw(w, h, buf) {
        let _ = out.save(path);
    }
}
