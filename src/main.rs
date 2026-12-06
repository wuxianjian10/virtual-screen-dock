//! 虚拟屏托管 —— 把窗口搬到 1920x1080 虚拟显示器并锁定
//! 单文件绿色版：内嵌虚拟显示驱动，首次运行可一键安装

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod win;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, CornerRadius, FontId, Margin, RichText, Stroke};

const TITLE: &str = "虚拟屏托管";
const ACCENT: Color32 = Color32::from_rgb(0, 103, 192);
const CARD_BG: Color32 = Color32::from_rgb(255, 255, 255);
const BORDER: Color32 = Color32::from_rgb(229, 229, 229);
const TEXT: Color32 = Color32::from_rgb(26, 26, 26);
const TEXT_WEAK: Color32 = Color32::from_rgb(96, 96, 96);
const OK_GREEN: Color32 = Color32::from_rgb(16, 124, 16);

// ---------------------------------------------------------------------------
// 锁定项
// ---------------------------------------------------------------------------
struct LockState {
    hwnd: isize,
    target: (i32, i32, i32, i32),
    no_min: bool,
    orig_style: i64,
    orig_exstyle: i64,
    orig_rect: (i32, i32, i32, i32),
    title: String,
    proc: String,
}

type LockMap = Arc<Mutex<HashMap<isize, LockState>>>;

// ---------------------------------------------------------------------------
// 应用状态
// ---------------------------------------------------------------------------
struct App {
    windows: Vec<win::WinInfo>,
    selected: HashSet<isize>,
    locks: LockMap,
    virtual_mon: Option<win::Monitor>,
    status: String,
    filter: String,
    opt_borderless: bool,
    opt_hide_taskbar: bool,
    opt_no_min: bool,
    last_scan: Instant,
    preview_source: Option<isize>,
    preview_tex: Option<egui::TextureHandle>,
    preview_at: Option<Instant>,
    preview_hint: String,
    installing: bool,
    install_started: Option<Instant>,
    /// 启动参数 --lock "标题片段"：找到匹配窗口后自动锁定
    pending_lock: Option<String>,
    tray: Option<tray_icon::TrayIcon>,
    tray_show: Option<tray_icon::menu::MenuId>,
    tray_toggle_screen: Option<tray_icon::menu::MenuId>,
    tray_recall: Option<tray_icon::menu::MenuId>,
    tray_quit: Option<tray_icon::menu::MenuId>,
    /// 正在退出：先关掉虚拟屏再真正关闭
    exiting: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);

        let locks: LockMap = Arc::new(Mutex::new(HashMap::new()));
        {
            let locks = locks.clone();
            std::thread::spawn(move || keep_alive_loop(locks));
        }

        let mut app = Self {
            windows: Vec::new(),
            selected: HashSet::new(),
            locks,
            virtual_mon: None,
            status: "就绪".to_string(),
            filter: String::new(),
            opt_borderless: true,
            opt_hide_taskbar: false,
            opt_no_min: true,
            last_scan: Instant::now(),
            preview_source: None,
            preview_tex: None,
            preview_at: None,
            preview_hint: "锁定窗口后这里显示虚拟屏画面".to_string(),
            installing: false,
            install_started: None,
            pending_lock: arg_value("--lock"),
            tray: None,
            tray_show: None,
            tray_toggle_screen: None,
            tray_recall: None,
            tray_quit: None,
            exiting: false,
        };
        app.setup_tray();
        app.refresh_monitor();
        // 驱动装了但虚拟屏是被上次退出时关掉的 → 自动打开
        if app.virtual_mon.is_none() {
            let installed = win::vdd_installed();
            log_line(&format!("startup: 没有虚拟屏，驱动已安装={installed}"));
            if installed {
                win::attach_virtual_display();
                // 显示器枚举有时要等一会儿
                for _ in 0..10 {
                    app.refresh_monitor();
                    if app.virtual_mon.is_some() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                log_line(&format!(
                    "startup: 打开后 virtual_mon={:?}",
                    app.virtual_mon.as_ref().map(|m| m.device.clone())
                ));
            }
        }
        app.scan();
        if let Some(kw) = app.pending_lock.clone() {
            log_line(&format!(
                "scan {} windows: {:?}",
                app.windows.len(),
                app.windows
                    .iter()
                    .map(|w| w.title.clone())
                    .collect::<Vec<_>>()
            ));
            let hit = app
                .windows
                .iter()
                .find(|w| w.title.to_lowercase().contains(&kw.to_lowercase()))
                .map(|w| w.hwnd);
            match hit {
                Some(h) => {
                    app.lock_window(h);
                    log_line(&format!("auto lock '{kw}' -> hwnd {h}: {}", app.status));
                }
                None => {
                    app.status = format!("没有找到标题包含「{kw}」的窗口");
                    log_line(&format!("auto lock '{kw}': no window"));
                }
            }
            app.pending_lock = None;
        }
        app
    }

    fn refresh_monitor(&mut self) {
        let mons = win::enum_monitors();
        self.virtual_mon = win::pick_virtual_monitor(&mons);
        if let Some(m) = &self.virtual_mon {
            // 把虚拟屏固定成 1920x1080@60
            win::set_virtual_mode(&m.device, 1920, 1080, 60);
        }
    }

    fn monitor_rect(&self) -> Option<(i32, i32, i32, i32)> {
        self.virtual_mon.as_ref().map(|m| m.rect)
    }

    fn is_locked(&self, hwnd: isize) -> bool {
        self.locks
            .lock()
            .map(|m| m.contains_key(&hwnd))
            .unwrap_or(false)
    }

    // ------------------------------------------------------ 锁定 / 解除
    fn lock_window(&mut self, hwnd: isize) {
        let Some(mrect) = self.monitor_rect() else {
            self.status = "没有虚拟显示器，请先一键安装虚拟屏".into();
            return;
        };
        if !win::is_window(hwnd) {
            self.status = "窗口已关闭".into();
            return;
        }
        let target = if self.opt_borderless {
            mrect
        } else {
            win::fit_client_rect(hwnd, mrect)
        };

        let (orig_style, orig_exstyle) = win::get_style(hwnd);
        let orig_rect = win::get_rect(hwnd).unwrap_or((100, 100, 900, 700));
        let title = win::window_text(hwnd);
        let proc = win::process_name(hwnd);

        // 先清掉旧的锁定记录（防止样式叠加）
        if let Ok(mut map) = self.locks.lock() {
            if let Some(old) = map.remove(&hwnd) {
                win::set_style(hwnd, old.orig_style, old.orig_exstyle);
            }
        }

        // 应用窗口样式：无边框 / 任务栏按钮
        let mut style = orig_style;
        if self.opt_borderless {
            style |= win::WS_POPUP | win::WS_VISIBLE | win::WS_CLIPCHILDREN | win::WS_CLIPSIBLINGS;
            style &= !(win::WS_CAPTION | win::WS_THICKFRAME);
        }
        let mut exstyle = orig_exstyle;
        if self.opt_hide_taskbar {
            exstyle = (exstyle | win::WS_EX_TOOLWINDOW) & !win::WS_EX_APPWINDOW;
        } else {
            exstyle = (exstyle & !win::WS_EX_TOOLWINDOW) | win::WS_EX_APPWINDOW;
        }
        win::set_style(hwnd, style, exstyle);
        win::move_to(hwnd, target, true);

        let state = LockState {
            hwnd,
            target,
            no_min: self.opt_no_min,
            orig_style,
            orig_exstyle,
            orig_rect,
            title: title.clone(),
            proc: proc.clone(),
        };
        if let Ok(mut map) = self.locks.lock() {
            map.insert(hwnd, state);
        }

        self.preview_source = Some(hwnd);
        self.status = format!("已锁定：{} ({})", truncate(&title, 36), proc);
    }

    fn unlock_window(&mut self, hwnd: isize) {
        let removed = self.locks.lock().ok().and_then(|mut m| m.remove(&hwnd));
        if let Some(state) = removed {
            if win::is_window(hwnd) {
                win::set_style(hwnd, state.orig_style, state.orig_exstyle);
                win::move_to(hwnd, state.orig_rect, true);
            }
            self.status = format!("已解除锁定：{}", truncate(&state.title, 30));
        }
        if self.preview_source == Some(hwnd) {
            self.preview_source = None;
        }
    }
    // ------------------------------------------------------ 预览（抓取虚拟屏画面）
    fn preview_ui(&mut self, ui: &mut egui::Ui) {
        let size = ui.available_size();
        let (rect, _resp) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(24, 24, 24));

        let Some(mrect) = self.monitor_rect() else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "没有虚拟显示器",
                FontId::proportional(13.0),
                Color32::from_rgb(160, 160, 160),
            );
            return;
        };

        // 每 600ms 抓一帧虚拟屏画面
        let due = self
            .preview_at
            .map(|t| t.elapsed() > Duration::from_millis(600))
            .unwrap_or(true);
        if due {
            self.preview_at = Some(Instant::now());
            if let Some((w, h, rgba)) = win::grab_rect(mrect) {
                let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                match &mut self.preview_tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => {
                        self.preview_tex = Some(ui.ctx().load_texture(
                            "vdscreen",
                            img,
                            egui::TextureOptions::LINEAR,
                        ))
                    }
                }
                self.preview_hint.clear();
            }
        }

        if let Some(tex) = &self.preview_tex {
            let tsize = tex.size_vec2();
            if tsize.x > 0.0 && tsize.y > 0.0 {
                let scale = (rect.width() / tsize.x).min(rect.height() / tsize.y);
                let dst = egui::Rect::from_center_size(rect.center(), tsize * scale);
                ui.painter().image(
                    tex.id(),
                    dst,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        } else {
            let hint = if self.preview_hint.is_empty() {
                "正在抓取画面…"
            } else {
                self.preview_hint.as_str()
            };
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                hint,
                FontId::proportional(13.0),
                Color32::from_rgb(160, 160, 160),
            );
        }
    }

    // ------------------------------------------------------ 扫描
    fn scan(&mut self) {
        self.windows = win::enum_windows();
        self.windows
            .sort_by(|a, b| a.proc.to_lowercase().cmp(&b.proc.to_lowercase()));
        self.last_scan = Instant::now();
    }

    // ------------------------------------------------------ 托盘
    fn setup_tray(&mut self) {
        use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
        let show = MenuItem::new("显示主界面", true, None);
        let toggle = MenuItem::new("打开 / 关闭虚拟屏", true, None);
        let recall = MenuItem::new("全部召回主屏", true, None);
        let quit = MenuItem::new("退出（关闭虚拟屏）", true, None);
        let sep = PredefinedMenuItem::separator();
        let menu = Menu::new();
        if menu
            .append_items(&[&show, &toggle, &sep, &recall, &sep, &quit])
            .is_err()
        {
            log_line("tray: 菜单创建失败");
            return;
        }
        let icon = tray_icon::Icon::from_rgba(tray_icon_rgba(32), 32, 32).ok();
        let mut builder = tray_icon::TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("虚拟屏托管");
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }
        match builder.build() {
            Ok(t) => {
                self.tray_show = Some(show.id().clone());
                self.tray_toggle_screen = Some(toggle.id().clone());
                self.tray_recall = Some(recall.id().clone());
                self.tray_quit = Some(quit.id().clone());
                self.tray = Some(t);
                log_line("tray: 已创建");
            }
            Err(e) => log_line(&format!("tray: 创建失败 {e}")),
        }
    }

    /// 托盘菜单/图标的点击
    fn poll_tray(&mut self, ctx: &egui::Context) {
        // 图标点击：显示主界面
        let mut clicked = false;
        for ev in tray_icon::TrayIconEvent::receiver().try_iter() {
            if matches!(
                ev,
                tray_icon::TrayIconEvent::Click { .. } | tray_icon::TrayIconEvent::DoubleClick { .. }
            ) {
                clicked = true;
            }
        }
        if clicked {
            show_main_window(ctx);
        }

        let mut action: Option<u8> = None; // 1 显示 2 开关 3 召回 4 退出
        if let Ok(ev) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            if Some(&ev.id) == self.tray_quit.as_ref() {
                action = Some(4);
            } else if Some(&ev.id) == self.tray_show.as_ref() {
                action = Some(1);
            } else if Some(&ev.id) == self.tray_toggle_screen.as_ref() {
                action = Some(2);
            } else if Some(&ev.id) == self.tray_recall.as_ref() {
                action = Some(3);
            }
        }
        match action {
            Some(1) => show_main_window(ctx),
            Some(2) => {
                if self.virtual_mon.is_some() {
                    self.close_virtual_screen();
                } else {
                    self.open_virtual_screen();
                }
            }
            Some(3) => {
                let all: Vec<isize> = self
                    .locks
                    .lock()
                    .map(|m| m.keys().cloned().collect())
                    .unwrap_or_default();
                for h in all {
                    self.unlock_window(h);
                }
            }
            Some(4) => self.exit_app(ctx),
            _ => {}
        }
    }

    /// 关闭虚拟屏（把它从桌面拓扑里摘掉，不用管理员）
    fn close_virtual_screen(&mut self) {
        if win::detach_virtual_display() {
            // 先把窗口都放回主屏，避免它们跟着消失
            let all: Vec<isize> = self
                .locks
                .lock()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            for h in all {
                self.unlock_window(h);
            }
            self.virtual_mon = None;
            self.preview_tex = None;
            self.status = "虚拟屏已关闭（托盘/菜单里可再打开）".into();
        } else {
            self.status = "关闭虚拟屏失败".into();
        }
    }

    /// 打开虚拟屏（恢复扩展拓扑并设成 1920x1080@60）
    fn open_virtual_screen(&mut self) {
        if !win::vdd_installed() {
            self.status = "还没装虚拟显示驱动，请点「一键安装虚拟屏」".into();
            return;
        }
        self.status = "正在打开虚拟屏…".into();
        win::attach_virtual_display();
        for _ in 0..10 {
            self.refresh_monitor();
            if self.virtual_mon.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(400));
        }
        self.status = if self.virtual_mon.is_some() {
            "虚拟屏已打开".into()
        } else {
            "虚拟屏没打开成功，可试试「重启虚拟屏」".into()
        };
    }

    /// 退出：关虚拟屏 → 关窗口
    fn exit_app(&mut self, ctx: &egui::Context) {
        self.shutdown(ctx);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// 收尾：把锁定的窗口放回去，然后关掉虚拟屏
    fn shutdown(&mut self, _ctx: &egui::Context) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        let all: Vec<isize> = self
            .locks
            .lock()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        for h in all {
            self.unlock_window(h);
        }
        if self.virtual_mon.is_some() {
            // 等窗口真的搬回去再摘屏，否则窗口会跟着虚拟屏一起消失
            std::thread::sleep(Duration::from_millis(150));
            win::detach_virtual_display();
        }
        log_line("exit: 虚拟屏已关闭，程序退出");
    }
}

/// 把主窗口重新显示出来（从托盘恢复）
fn show_main_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

/// 生成托盘图标（简单的显示器造型，蓝底白屏）
fn tray_icon_rgba(size: u32) -> Vec<u8> {
    let mut px = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    let acc = [0u8, 103, 192, 255];
    let white = [255u8, 255, 255, 255];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 / s;
            let fy = y as f32 / s;
            // 屏幕外框
            let in_screen = (0.10..0.90).contains(&fx) && (0.16..0.72).contains(&fy);
            let in_bezel = (0.10..0.90).contains(&fx) && (0.16..0.72).contains(&fy);
            let inner = (0.18..0.82).contains(&fx) && (0.23..0.65).contains(&fy);
            // 支架
            let stand = (0.45..0.55).contains(&fx) && (0.72..0.83).contains(&fy);
            let base = (0.32..0.68).contains(&fx) && (0.83..0.90).contains(&fy);
            let c = if inner {
                white
            } else if in_screen || stand || base {
                acc
            } else {
                [0u8, 0, 0, 0]
            };
            let _ = in_bezel;
            let i = ((y * size + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    px
}

/// 取命令行参数值，例如 --lock "mpv"
fn arg_value(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        if args[i] == name && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{name}=")) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n).collect();
        format!("{t}…")
    }
}

/// 后台保持线程：窗口跑偏就拉回来，被最小化就恢复
fn keep_alive_loop(locks: LockMap) {
    let mut dead: Vec<isize> = Vec::new();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        let Ok(map) = locks.lock() else { continue };
        dead.clear();
        for (hwnd, st) in map.iter() {
            if !win::is_window(*hwnd) {
                dead.push(*hwnd);
                continue;
            }
            if st.no_min && win::is_iconic(*hwnd) {
                win::restore(*hwnd);
            }
            if let Some(cur) = win::get_rect(*hwnd) {
                let t = st.target;
                if (cur.0 - t.0).abs() > 2
                    || (cur.1 - t.1).abs() > 2
                    || (cur.2 - t.2).abs() > 2
                    || (cur.3 - t.3).abs() > 2
                {
                    win::move_to(*hwnd, t, false);
                }
            }
        }
        drop(map);
        if !dead.is_empty() {
            if let Ok(mut map) = locks.lock() {
                for h in &dead {
                    map.remove(h);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 外观（Fluent / WinUI 风格）
// ---------------------------------------------------------------------------
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        r"C:\Windows\Fonts\simsun.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::light();
    v.panel_fill = Color32::from_rgb(243, 243, 243);
    v.window_fill = CARD_BG;
    v.faint_bg_color = Color32::from_rgb(250, 250, 250);
    v.extreme_bg_color = Color32::WHITE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(253, 253, 253);
    v.widgets.inactive.bg_fill = Color32::from_rgb(240, 240, 240);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(215, 215, 215));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(4);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(246, 246, 246);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(200, 200, 200));
    v.widgets.hovered.corner_radius = CornerRadius::same(4);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(238, 238, 238);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.corner_radius = CornerRadius::same(4);
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(11.0, 5.0);
    ctx.set_style(style);
}

fn accent_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).size(13.0))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(4))
        .min_size(egui::vec2(96.0, 28.0))
}

fn plain_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).size(13.0))
        .corner_radius(CornerRadius::same(4))
        .min_size(egui::vec2(84.0, 28.0))
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_tray(ctx);

        // 点窗口的 × ：直接退出，并把虚拟屏关掉
        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting {
            self.shutdown(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if self.last_scan.elapsed() > Duration::from_millis(1500) {
            self.scan();
        }

        // 安装虚拟屏后自动识别（最多等 2 分钟）
        if self.installing {
            let started = *self.install_started.get_or_insert_with(Instant::now);
            if self.virtual_mon.is_none() && started.elapsed() > Duration::from_millis(2500) {
                self.refresh_monitor();
                if self.virtual_mon.is_some() {
                    self.installing = false;
                    self.install_started = None;
                    self.status = "虚拟屏已就绪".into();
                } else if started.elapsed() > Duration::from_secs(120) {
                    self.installing = false;
                    self.install_started = None;
                    self.status = "等了 2 分钟仍然没有出现虚拟屏，可点「重启虚拟屏」重试".into();
                }
            }
        }

        // ---- 顶部 ----
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(248, 248, 248))
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(TITLE).size(17.0).strong());
                    ui.add_space(10.0);
                    match &self.virtual_mon {
                        Some(m) => {
                            let (l, t, r, b) = m.rect;
                            let pill =
                                format!("虚拟屏 {}  {}×{}  @({},{})", m.device, r - l, b - t, l, t);
                            egui::Frame::new()
                                .fill(Color32::from_rgb(223, 246, 221))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 3))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(pill).size(12.0).color(OK_GREEN));
                                });
                        }
                        None => {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(253, 231, 233))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(10, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("未检测到虚拟显示器")
                                            .size(12.0)
                                            .color(Color32::from_rgb(196, 43, 28)),
                                    );
                                });
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(plain_button("退出")).clicked() {
                            self.exit_app(ctx);
                        }
                        if ui.add(plain_button("托盘")).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        }
                        if ui.add(plain_button("刷新")).clicked() {
                            self.refresh_monitor();
                            self.scan();
                        }
                        if self.virtual_mon.is_some() {
                            if ui.add(plain_button("关闭虚拟屏")).clicked() {
                                self.close_virtual_screen();
                            }
                            if ui.add(plain_button("重启虚拟屏")).clicked() {
                                if win::is_admin() {
                                    win::restart_device();
                                    self.status = "已重启虚拟显示设备".into();
                                } else {
                                    let exe = std::env::current_exe().unwrap_or_default();
                                    win::run_elevated(&exe.to_string_lossy(), "--restart-vdd");
                                    self.status = "已请求以管理员身份重启虚拟屏".into();
                                }
                            }
                        } else if win::vdd_installed() {
                            if ui.add(accent_button("打开虚拟屏")).clicked() {
                                self.open_virtual_screen();
                            }
                        } else if ui.add(accent_button("一键安装虚拟屏")).clicked() && !self.installing {
                            let exe = std::env::current_exe().unwrap_or_default();
                            self.installing =
                                win::run_elevated(&exe.to_string_lossy(), "--install-driver");
                            self.status = if self.installing {
                                "正在安装虚拟显示驱动，请在权限窗口确认…".into()
                            } else {
                                "启动安装失败（可能取消了 UAC）".into()
                            };
                            ctx.request_repaint_after(Duration::from_millis(1200));
                        }
                    });
                });
            });

        // ---- 底部 ----
        egui::TopBottomPanel::bottom("bottom")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(248, 248, 248))
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.opt_borderless, "无边框铺满");
                    ui.checkbox(&mut self.opt_hide_taskbar, "隐藏任务栏按钮");
                    ui.checkbox(&mut self.opt_no_min, "禁止最小化");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(&self.status).size(12.0).color(TEXT_WEAK),
                        );
                    });
                });
            });

        // ---- 右侧预览 ----
        egui::SidePanel::right("preview")
            .resizable(true)
            .default_width(340.0)
            .width_range(240.0..=620.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(243, 243, 243))
                    .inner_margin(Margin::symmetric(12, 12)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("虚拟屏预览").size(13.0).strong());
                ui.add_space(6.0);
                self.preview_ui(ui);
                ui.add_space(6.0);
                if let Some(src) = self.preview_source {
                    if win::is_window(src) {
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {}",
                                truncate(&win::window_text(src), 28),
                                win::process_name(src)
                            ))
                            .size(12.0)
                            .color(TEXT_WEAK),
                        );
                    }
                }
            });

        // ---- 中间列表 ----
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(243, 243, 243))
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("窗口列表").size(13.0).strong());
                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .hint_text("按标题或进程筛选…")
                            .desired_width(200.0),
                    );
                    ui.add_space(6.0);
                    if ui.add(plain_button("刷新列表")).clicked() {
                        self.scan();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(plain_button("全部召回")).clicked() {
                            let all: Vec<isize> = self
                                .locks
                                .lock()
                                .map(|m| m.keys().cloned().collect())
                                .unwrap_or_default();
                            for h in all {
                                self.unlock_window(h);
                            }
                        }
                        if ui.add(accent_button("锁定选中")).clicked() {
                            let sel: Vec<isize> = self.selected.iter().cloned().collect();
                            if sel.is_empty() {
                                self.status = "请先勾选要移动的窗口".into();
                            }
                            for h in sel {
                                self.lock_window(h);
                            }
                        }
                    });
                });
                ui.add_space(6.0);

                let keyword = self.filter.to_lowercase();
                let list: Vec<win::WinInfo> = self
                    .windows
                    .iter()
                    .filter(|w| {
                        keyword.is_empty()
                            || w.title.to_lowercase().contains(&keyword)
                            || w.proc.to_lowercase().contains(&keyword)
                    })
                    .cloned()
                    .collect();

                if list.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("没有匹配的窗口").size(13.0).color(TEXT_WEAK));
                    });
                    return;
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for w in list {
                            self.window_row(ui, &w);
                            ui.add_space(6.0);
                        }
                    });
            });

        ctx.request_repaint_after(Duration::from_millis(400));
    }
}

impl App {
    fn window_row(&mut self, ui: &mut egui::Ui, w: &win::WinInfo) {
        let locked = self.is_locked(w.hwnd);
        let selected = self.selected.contains(&w.hwnd);
        let on_virtual = self
            .virtual_mon
            .as_ref()
            .map(|m| win::monitor_of_window(w.hwnd) == m.handle)
            .unwrap_or(false);

        let bg = if selected {
            Color32::from_rgb(238, 246, 254)
        } else {
            CARD_BG
        };

        let frame = egui::Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.0, if selected { ACCENT } else { BORDER }))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(10, 8));

        let resp = frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut checked = selected;
                if ui.checkbox(&mut checked, "").changed() {
                    if checked {
                        self.selected.insert(w.hwnd);
                    } else {
                        self.selected.remove(&w.hwnd);
                    }
                }

                ui.vertical(|ui| {
                    let title_color = if locked { ACCENT } else { TEXT };
                    ui.label(
                        RichText::new(truncate(&w.title, 60))
                            .size(13.5)
                            .color(title_color),
                    );
                    let mut meta = format!("{}  ·  {}", w.proc, w.class);
                    if w.iconic {
                        meta.push_str("  ·  已最小化");
                    }
                    ui.label(RichText::new(meta).size(11.5).color(TEXT_WEAK));
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if locked {
                        if ui.add(plain_button("召回主屏")).clicked() {
                            self.unlock_window(w.hwnd);
                        }
                        ui.label(RichText::new("已锁定").size(11.5).color(ACCENT).strong());
                    } else if ui.add(accent_button("移到虚拟屏")).clicked() {
                        self.lock_window(w.hwnd);
                    } else if on_virtual {
                        ui.label(RichText::new("在虚拟屏").size(11.5).color(TEXT_WEAK));
                    }
                });
            });
        });

        // 点击卡片空白处切换勾选
        if resp.response.interact(egui::Sense::click()).clicked() {
            if selected {
                self.selected.remove(&w.hwnd);
            } else {
                self.selected.insert(w.hwnd);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------
fn log_line(msg: &str) {
    use std::io::Write;
    let dir = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let path = std::path::Path::new(&dir)
        .join("VirtualScreenDock")
        .join("log.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", msg);
    }
}

fn install_mode() -> i32 {
    log_line("== install-driver start ==");
    match win::install_vdd_driver() {
        Ok(()) => {
            log_line("driver installed ok");
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(500));
                let mons = win::enum_monitors();
                if let Some(m) = win::pick_virtual_monitor(&mons) {
                    win::set_virtual_mode(&m.device, 1920, 1080, 60);
                    log_line(&format!("virtual monitor ready: {} {:?}", m.device, m.rect));
                    return 0;
                }
            }
            log_line("driver installed but no monitor appeared");
            2
        }
        Err(e) => {
            log_line(&format!("install failed: {e}"));
            1
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--install-driver") {
        std::process::exit(install_mode());
    }
    if args.iter().any(|a| a == "--restart-vdd") {
        win::restart_device();
        std::process::exit(0);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 680.0])
            .with_min_inner_size([900.0, 560.0])
            .with_title(TITLE),
        ..Default::default()
    };

    eframe::run_native(TITLE, options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}


