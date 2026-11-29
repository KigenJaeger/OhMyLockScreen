use std::path::{Path, PathBuf};

use eframe::egui;
use egui::{Color32, Margin, RichText, Rounding, Shadow, Stroke};

use crate::autostart;
use crate::gfx;
use crate::config::{Config, Hotkey};

const BG: Color32 = Color32::from_rgb(18, 18, 22);
const NAV: Color32 = Color32::from_rgb(22, 22, 27);
const SURFACE: Color32 = Color32::from_rgb(30, 30, 36);
const TEXT: Color32 = Color32::from_rgb(230, 232, 240);
const TEXT_DIM: Color32 = Color32::from_rgb(152, 156, 170);
const PRIMARY: Color32 = Color32::from_rgb(98, 0, 238);
const ACCENT: Color32 = Color32::from_rgb(187, 134, 252);
const DANGER: Color32 = Color32::from_rgb(240, 120, 120);
const OK: Color32 = Color32::from_rgb(130, 210, 140);
const BORDER: Color32 = Color32::from_rgb(44, 44, 54);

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
    pwd1: String,
    pwd2: String,
    show_pwd: bool,
    capturing: bool,
    capture_hint: String,
    status: Option<(String, bool)>,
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
}

pub fn run(shot: Option<PathBuf>) -> eframe::Result<()> {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("OhMyLockScreen.exe"));
    let loaded = Config::load(&dir);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([880.0, 780.0])
            .with_min_inner_size([720.0, 560.0])
            .with_title("OhMyLockScreen 设置"),
        ..Default::default()
    };

    eframe::run_native(
        "OhMyLockScreen 设置",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            install_style(&cc.egui_ctx);
            let mut app = SettingsApp::new(dir.clone(), exe.clone(), loaded);
            app.shot_path = shot.clone();
            app.load_previews(&cc.egui_ctx);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    )
}

impl SettingsApp {
    fn new(dir: PathBuf, exe: PathBuf, loaded: crate::config::Loaded) -> SettingsApp {
        let autostart_on = autostart::enabled(&exe);
        let crop_x = (loaded.config.avatar_offset_x * 100.0).round() as i32;
        let crop_y = (loaded.config.avatar_offset_y * 100.0).round() as i32;
        let zoom_pct = (loaded.config.avatar_zoom * 100.0).round() as i32;
        SettingsApp {
            dir,
            exe,
            cfg: loaded.config,
            notice: loaded.notice,
            page: Page::Appearance,
            pwd1: String::new(),
            pwd2: String::new(),
            show_pwd: false,
            capturing: false,
            capture_hint: String::new(),
            status: None,
            thumb: None,
            avatar_src: None,
            avatar_thumb: None,
            crop_x,
            crop_y,
            zoom_pct,
            autostart_on,
            autostart_msg: None,
            shot_path: None,
            shot_frames: 0,
            shot_requested: false,
        }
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
        self.thumb = load_texture(
            ctx,
            self.resolve(&self.cfg.wallpaper),
            "wallpaper-preview",
            520,
            320,
        );
        self.avatar_src = self
            .resolve(&self.cfg.avatar)
            .and_then(|p| image::open(&p).ok())
            .map(|img| img.to_rgba8());
        self.rebuild_avatar(ctx);
    }

    /// 用和锁屏同一套裁剪参数生成圆形预览（所见即所得）。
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
                    pixels.push(egui::Color32::TRANSPARENT);
                    continue;
                }
                let u = (x as f32 + 0.5) / size as f32;
                let v = (y as f32 + 0.5) / size as f32;
                let sx = (crop.x + (u * crop.size as f32) as i32)
                    .clamp(0, src.width().saturating_sub(1) as i32) as u32;
                let sy = (crop.y + (v * crop.size as f32) as i32)
                    .clamp(0, src.height().saturating_sub(1) as i32) as u32;
                let px = src.get_pixel(sx, sy);
                pixels.push(egui::Color32::from_rgba_unmultiplied(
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
        self.autostart_on = autostart::enabled(&self.exe);
        self.status = Some(("已重新读取 config.json".to_string(), false));
        self.load_previews(ctx);
    }

    fn save(&mut self, then_lock: bool) -> bool {
        if !self.pwd1.is_empty() || !self.pwd2.is_empty() {
            if self.pwd1 != self.pwd2 {
                self.status = Some(("两次输入的密码不一致，未保存".to_string(), true));
                return false;
            }
            if self.pwd1.is_empty() {
                self.status = Some(("密码不能为空".to_string(), true));
                return false;
            }
            self.cfg.set_password(&self.pwd1);
            self.pwd1.clear();
            self.pwd2.clear();
        }

        if self.cfg.username.trim().is_empty() {
            self.cfg.username = "User".to_string();
        }
        self.cfg.avatar_offset_x = self.crop_x as f32 / 100.0;
        self.cfg.avatar_offset_y = self.crop_y as f32 / 100.0;
        self.cfg.avatar_zoom = self.zoom_pct as f32 / 100.0;
        self.cfg.avatar_offset_x = self.cfg.avatar_offset_x.clamp(-1.0, 1.0);
        self.cfg.avatar_offset_y = self.cfg.avatar_offset_y.clamp(-1.0, 1.0);
        self.cfg.avatar_zoom = self.cfg.avatar_zoom.clamp(1.0, 4.0);
        if !self.cfg.hotkey.valid() {
            self.cfg.hotkey = Hotkey::fixed_escape();
        }

        match self.cfg.save(&self.dir) {
            Ok(()) => {
                self.notice = None;
                self.status = Some((
                    if then_lock {
                        "已保存，正在进入伪锁屏…".to_string()
                    } else {
                        "已保存到 config.json；下次启动锁屏会重新读取，没有缓存".to_string()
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
                    self.capture_hint = "已取消".to_string();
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
                        self.cfg.hotkey = hk;
                        self.capturing = false;
                        self.capture_hint = "已记录，点“保存设置”后生效".to_string();
                    } else {
                        self.capture_hint =
                            "无效：需要 Ctrl/Alt/Shift 中至少两个 + 一个普通键，请再按一次（Esc 取消）"
                                .to_string();
                    }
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
        if self.shot_frames >= 5 && !self.shot_requested {
            self.shot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_hotkey_capture(ctx);
        self.handle_screenshot(ctx);

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(196.0)
            .frame(
                egui::Frame::none()
                    .fill(NAV)
                    .inner_margin(Margin::same(16.0)),
            )
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("OhMyLockScreen").size(17.0).strong().color(TEXT));
                ui.label(RichText::new("伪锁屏设置").size(12.0).color(TEXT_DIM));
                ui.add_space(18.0);

                for (page, label) in [
                    (Page::Appearance, "外观"),
                    (Page::Account, "账户"),
                    (Page::Hotkey, "快捷键"),
                    (Page::Behavior, "行为"),
                    (Page::About, "关于"),
                ] {
                    if nav_item(ui, label, self.page == page) {
                        self.page = page;
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(RichText::new("v1.2 · 视觉遮挡，不是安全锁").size(11.0).color(TEXT_DIM));
                });
            });

        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(22.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if primary_button(ui, "保存设置") {
                        self.save(false);
                    }
                    if primary_button(ui, "立即进入伪锁屏") {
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
                    ui.add_space(6.0);
                    if text_button(ui, "重新读取") {
                        self.reload(ctx);
                    }
                    if let Some((msg, err)) = &self.status {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(msg)
                                .size(13.0)
                                .color(if *err { DANGER } else { OK }),
                        );
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(22.0, 16.0)),
            )
            .show(ctx, |ui| {
                if let Some(n) = self.notice.clone() {
                    egui::Frame::none()
                        .fill(Color32::from_rgb(52, 40, 20))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::same(12.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(n).size(13.0).color(Color32::from_rgb(235, 185, 95)));
                        });
                    ui.add_space(10.0);
                }

                egui::ScrollArea::vertical().show(ui, |ui| {
                    match self.page {
                        Page::Appearance => {
                            self.page_appearance(ui, ctx);
                        }
                        Page::Account => {
                            self.page_account(ui);
                        }
                        Page::Hotkey => {
                            self.page_hotkey(ui);
                        }
                        Page::Behavior => {
                            self.page_behavior(ui);
                        }
                        Page::About => {
                            self.page_about(ui);
                        }
                    }
                    ui.add_space(20.0);
                });
            });
    }
}

impl SettingsApp {
    fn page_appearance(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("外观").size(22.0).strong().color(TEXT));
        ui.label(RichText::new("壁纸、头像和锁屏显示").size(13.0).color(TEXT_DIM));
        ui.add_space(12.0);

        card(ui, "壁纸", |ui| {
            ui.horizontal(|ui| {
                if primary_button(ui, "浏览…") {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("图片", &["jpg", "jpeg", "png", "bmp", "gif"])
                        .pick_file()
                    {
                        self.cfg.wallpaper = path.to_string_lossy().to_string();
                        self.load_previews(ctx);
                    }
                }
                if text_button(ui, "清除") {
                    self.cfg.wallpaper.clear();
                    self.load_previews(ctx);
                }
            });
            let shown = if self.cfg.wallpaper.trim().is_empty() {
                "（默认渐变背景）".to_string()
            } else {
                self.cfg.wallpaper.clone()
            };
            ui.label(RichText::new(shown).size(12.0).color(TEXT_DIM));
            if let Some(tex) = &self.thumb {
                preview(ui, tex, 340.0, 140.0);
            } else if !self.cfg.wallpaper.trim().is_empty() {
                ui.label(RichText::new("无法预览（文件不存在或格式不支持）").size(12.0).color(DANGER));
            }
        });

        card(ui, "头像", |ui| {
            ui.horizontal(|ui| {
                if primary_button(ui, "浏览…") {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("图片", &["jpg", "jpeg", "png", "bmp", "gif"])
                        .pick_file()
                    {
                        self.cfg.avatar = path.to_string_lossy().to_string();
                        self.crop_x = 0;
                        self.crop_y = 0;
                        self.zoom_pct = 100;
                        self.load_previews(ctx);
                    }
                }
                if text_button(ui, "清除（用首字母）") {
                    self.cfg.avatar.clear();
                    self.load_previews(ctx);
                }
            });
            let shown = if self.cfg.avatar.trim().is_empty() {
                "（用用户名首字母）".to_string()
            } else {
                self.cfg.avatar.clone()
            };
            ui.label(RichText::new(shown).size(12.0).color(TEXT_DIM));

            if let Some(tex) = self.avatar_thumb.clone() {
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(egui::load::SizedTexture::new(
                        tex.id(),
                        egui::vec2(140.0, 140.0),
                    )));
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("拖动滑块调整圆形裁剪（所见即所得）")
                                .size(12.0)
                                .color(TEXT_DIM),
                        );
                        changed |= ui
                            .add(egui::Slider::new(&mut self.crop_x, -100..=100).text("水平"))
                            .changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut self.crop_y, -100..=100).text("垂直"))
                            .changed();
                        changed |= ui
                            .add(egui::Slider::new(&mut self.zoom_pct, 100..=400).text("缩放 %"))
                            .changed();
                    });
                });
                if changed {
                    self.rebuild_avatar(ctx);
                }
            } else if !self.cfg.avatar.trim().is_empty() {
                ui.label(
                    RichText::new("无法预览（文件不存在或格式不支持）")
                        .size(12.0)
                        .color(DANGER),
                );
            }
        });

        card(ui, "显示", |ui| {
            toggle_row(
                ui,
                "24 小时制时钟",
                &mut self.cfg.clock_24h,
                "关闭后锁屏显示 AM / PM",
            );
            toggle_row(
                ui,
                "显示右下角紧急退出提示",
                &mut self.cfg.show_escape_hint,
                "默认关闭，避免告诉路过的人怎么退出",
            );
            toggle_row(
                ui,
                "只遮住主显示器",
                &mut self.cfg.primary_only,
                "关闭 = 覆盖所有显示器（默认）",
            );
        });
    }

    fn page_account(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("账户").size(22.0).strong().color(TEXT));
        ui.label(RichText::new("用户名、密码和提示").size(13.0).color(TEXT_DIM));
        ui.add_space(12.0);

        card(ui, "用户名", |ui| {
            ui.add_space(2.0);
            field(ui, &mut self.cfg.username, false, 260.0);
            ui.label(RichText::new("头像圆里显示它的大写首字母").size(12.0).color(TEXT_DIM));
        });

        card(ui, "密码", |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("新密码").size(13.0).color(TEXT_DIM));
                field(ui, &mut self.pwd1, !self.show_pwd, 220.0);
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("确认密码").size(13.0).color(TEXT_DIM));
                field(ui, &mut self.pwd2, !self.show_pwd, 220.0);
            });
            toggle_row(ui, "显示密码", &mut self.show_pwd, "");
            ui.label(
                RichText::new("留空表示不修改。只保存加盐 SHA-256，不保存明文。")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });

        card(ui, "提示文字", |ui| {
            field(ui, &mut self.cfg.hint, false, 320.0);
            ui.label(
                RichText::new("显示在密码框下方。防窥默认留空。")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });
    }

    fn page_hotkey(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("快捷键").size(22.0).strong().color(TEXT));
        ui.label(RichText::new("紧急退出组合键").size(13.0).color(TEXT_DIM));
        ui.add_space(12.0);

        card(ui, "自定义紧急退出", |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(self.cfg.hotkey.label())
                        .size(20.0)
                        .strong()
                        .color(ACCENT),
                );
                ui.add_space(10.0);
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
            });
            if !self.capture_hint.is_empty() {
                ui.label(RichText::new(&self.capture_hint).size(12.0).color(TEXT_DIM));
            }
            ui.label(
                RichText::new("规则：至少两个修饰键 + 一个字母/数字/F1–F12。")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });

        card(ui, "固定逃生门", |ui| {
            ui.label(
                RichText::new("Ctrl + Alt + Shift + Q")
                    .size(18.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                RichText::new("写死在程序里，改不掉；配置损坏、忘记密码时也能退出。")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });

        card(ui, "其他退出方式", |ui| {
            ui.label(RichText::new("· 按住 Ctrl + Alt + Shift 约 2.5 秒").size(13.0).color(TEXT));
            ui.label(RichText::new("· 连按两次紧急快捷键立即结束进程").size(13.0).color(TEXT));
            ui.label(
                RichText::new("· Ctrl + Alt + Del → 任务管理器结束进程（系统级，钩子拦不住）")
                    .size(13.0)
                    .color(TEXT),
            );
        });
    }

    fn page_behavior(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("行为").size(22.0).strong().color(TEXT));
        ui.label(RichText::new("尝试限制、两态行为和开机自启").size(13.0).color(TEXT_DIM));
        ui.add_space(12.0);

        card(ui, "尝试限制", |ui| {
            slider_row(ui, "错误次数上限", &mut self.cfg.max_attempts, 0..=20, "0 = 不限");
            slider_row(ui, "超限冷却（秒）", &mut self.cfg.cooldown_seconds, 0..=120, "");
        });

        card(ui, "锁屏两态", |ui| {
            slider_row(
                ui,
                "唤醒后多久回到静默（秒）",
                &mut self.cfg.awake_timeout_seconds,
                0..=300,
                "0 = 永不休眠",
            );
            slider_row(ui, "解锁淡出时长（毫秒）", &mut self.cfg.fade_ms, 80..=1500, "");
            ui.label(
                RichText::new("静默态只显示壁纸和时钟；鼠标/键盘一有动作就淡入登录区。")
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });

        card(ui, "开机自启", |ui| {
            let mut on = self.autostart_on;
            let changed = toggle_row(
                ui,
                "开机后自动进入伪锁屏",
                &mut on,
                "写入 HKCU\\...\\Run，命令带 --lock",
            );
            if changed {
                let result = if on {
                    autostart::enable(&self.exe)
                } else {
                    autostart::disable()
                };
                self.autostart_on = autostart::enabled(&self.exe);
                match result {
                    Ok(()) => {
                        self.autostart_msg = Some((
                            format!(
                                "注册表实际状态：{}",
                                if self.autostart_on { "已启用" } else { "未启用" }
                            ),
                            false,
                        ))
                    }
                    Err(e) => self.autostart_msg = Some((e, true)),
                }
            }
            ui.label(
                RichText::new(format!(
                    "注册表实际状态：{}",
                    if self.autostart_on { "已启用" } else { "未启用" }
                ))
                .size(12.0)
                .color(TEXT_DIM),
            );
            if let Some((msg, err)) = &self.autostart_msg {
                ui.label(RichText::new(msg).size(12.0).color(if *err { DANGER } else { OK }));
            }
        });
    }

    fn page_about(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("关于").size(22.0).strong().color(TEXT));
        ui.label(RichText::new("这个程序是什么、不是什么").size(13.0).color(TEXT_DIM));
        ui.add_space(12.0);

        card(ui, "OhMyLockScreen 1.2", |ui| {
            ui.label(
                RichText::new(
                    "一个盖在所有窗口上面的伪锁屏，外加一个设置窗口。Windows 没有锁，也不会挂起任何程序。",
                )
                .size(13.0)
                .color(TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("它不是安全锁：拿到键盘鼠标的人都能退出。真要保护数据请用 Win + L。")
                    .size(13.0)
                    .color(Color32::from_rgb(235, 185, 95)),
            );
        });

        card(ui, "文件位置", |ui| {
            ui.label(RichText::new(format!("程序：{}", self.exe.display())).size(12.0).color(TEXT_DIM));
            ui.label(
                RichText::new(format!("配置：{}", self.dir.join("config.json").display()))
                    .size(12.0)
                    .color(TEXT_DIM),
            );
            ui.label(
                RichText::new(format!("日志：{}", self.dir.join("runtime.log").display()))
                    .size(12.0)
                    .color(TEXT_DIM),
            );
        });
    }
}

fn nav_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let text = RichText::new(label)
        .size(15.0)
        .color(if selected { Color32::WHITE } else { TEXT });
    ui.add(
        egui::Button::new(text)
            .fill(if selected { PRIMARY } else { Color32::TRANSPARENT })
            .rounding(Rounding::same(22.0))
            .min_size(egui::vec2(ui.available_width(), 40.0)),
    )
    .clicked()
}

fn card<R>(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let inner = egui::Frame::none()
        .fill(SURFACE)
        .rounding(Rounding::same(16.0))
        .inner_margin(Margin::same(18.0))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(title).size(15.0).strong().color(ACCENT));
            ui.add_space(8.0);
            body(ui)
        })
        .inner;
    ui.add_space(12.0);
    inner
}

fn primary_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(14.0).color(Color32::WHITE).strong())
            .fill(PRIMARY)
            .rounding(Rounding::same(22.0))
            .min_size(egui::vec2(0.0, 38.0)),
    )
    .clicked()
}

fn text_button(ui: &mut egui::Ui, text: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(text).size(14.0).color(ACCENT))
            .fill(Color32::TRANSPARENT)
            .rounding(Rounding::same(20.0)),
    )
    .clicked()
}

fn field(ui: &mut egui::Ui, value: &mut String, password: bool, width: f32) {
    let edit = egui::TextEdit::singleline(value)
        .password(password)
        .desired_width(width)
        .margin(Margin::symmetric(10.0, 7.0));
    ui.add(edit);
}

fn preview(ui: &mut egui::Ui, tex: &egui::TextureHandle, max_w: f32, max_h: f32) {
    let size = tex.size_vec2();
    let scale = (max_w / size.x).min(max_h / size.y).min(1.0);
    ui.add_space(6.0);
    ui.image(egui::load::SizedTexture::new(tex.id(), size * scale));
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(46.0, 26.0), egui::Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let painter = ui.painter();
    let bg = if *on {
        ACCENT
    } else {
        Color32::from_rgb(64, 64, 76)
    };
    painter.rect_filled(rect, Rounding::same(13.0), bg);
    let r = 9.0;
    let cx = egui::lerp((rect.left() + r + 3.0)..=(rect.right() - r - 3.0), t);
    painter.circle_filled(egui::pos2(cx, rect.center().y), r, Color32::WHITE);
    changed
}

fn toggle_row(ui: &mut egui::Ui, label: &str, value: &mut bool, hint: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed = toggle(ui, value);
        ui.vertical(|ui| {
            ui.label(RichText::new(label).size(13.5).color(TEXT));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.5).color(TEXT_DIM));
            }
        });
    });
    changed
}

fn slider_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    hint: &str,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.5).color(TEXT));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(11.5).color(TEXT_DIM));
        }
    });
    ui.add(egui::Slider::new(value, range).show_value(true));
    ui.add_space(4.0);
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
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(TEXT);
    v.panel_fill = BG;
    v.window_fill = BG;
    v.extreme_bg_color = Color32::from_rgb(22, 22, 27);
    v.faint_bg_color = SURFACE;
    v.window_rounding = Rounding::same(16.0);
    v.window_shadow = Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: Color32::from_black_alpha(90),
    };
    v.selection.bg_fill = PRIMARY;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    v.widgets.noninteractive.bg_fill = SURFACE;
    v.widgets.noninteractive.rounding = Rounding::same(12.0);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);

    v.widgets.inactive.bg_fill = Color32::from_rgb(45, 45, 55);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 38, 46);
    v.widgets.inactive.rounding = Rounding::same(20.0);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    v.widgets.inactive.bg_stroke = Stroke::new(0.0_f32, Color32::TRANSPARENT);

    v.widgets.hovered.bg_fill = Color32::from_rgb(58, 48, 78);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 52, 64);
    v.widgets.hovered.rounding = Rounding::same(20.0);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);

    v.widgets.active.bg_fill = PRIMARY;
    v.widgets.active.weak_bg_fill = Color32::from_rgb(70, 55, 100);
    v.widgets.active.rounding = Rounding::same(20.0);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);

    let mut style = egui::Style::default();
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.text_styles = [
        (
            egui::TextStyle::Heading,
            egui::FontId::new(24.0, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Body,
            egui::FontId::new(14.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            egui::FontId::new(14.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Small,
            egui::FontId::new(12.5, egui::FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            egui::FontId::new(13.0, egui::FontFamily::Monospace),
        ),
    ]
    .into();
    ctx.set_style(style);
}

fn load_texture(
    ctx: &egui::Context,
    path: Option<PathBuf>,
    name: &str,
    max_w: u32,
    max_h: u32,
) -> Option<egui::TextureHandle> {
    let path = path?;
    let img = image::open(&path).ok()?;
    let img = img.thumbnail(max_w, max_h);
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, color, egui::TextureOptions::LINEAR))
}

fn install_fonts(ctx: &egui::Context) {
    if let Some((path, bytes)) = find_cjk_font() {
        crate::log_event(&format!("settings: cjk font = {}", path));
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
    } else {
        crate::log_event("settings: no CJK font found, Chinese text may show as boxes");
    }
}

fn find_cjk_font() -> Option<(String, Vec<u8>)> {
    let candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\msyhl.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\Deng.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
        "C:\\Windows\\Fonts\\msyh.ttf",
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
