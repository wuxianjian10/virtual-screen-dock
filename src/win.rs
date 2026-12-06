//! Win32 底层封装：窗口枚举、显示器枚举、窗口定位/样式、DWM 预览、虚拟显示驱动安装
#![allow(non_snake_case, dead_code)]

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

pub type HWND = isize;
pub type HMONITOR = isize;
pub type BOOL = i32;
pub type DWORD = u32;

// ---------------------------------------------------------------------------
// 结构体
// ---------------------------------------------------------------------------
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

#[repr(C)]
pub struct MONITORINFOEXW {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
    pub szDevice: [u16; 32],
}

#[repr(C)]
pub struct DISPLAY_DEVICEW {
    pub cb: u32,
    pub DeviceName: [u16; 32],
    pub DeviceString: [u16; 128],
    pub StateFlags: u32,
    pub DeviceID: [u16; 128],
    pub DeviceKey: [u16; 128],
}

#[repr(C)]
pub struct SP_DEVINFO_DATA {
    pub cbSize: u32,
    pub ClassGuid: GUID,
    pub DevInst: u32,
    pub Reserved: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct DWM_THUMBNAIL_PROPERTIES {
    pub dwFlags: u32,
    pub rcDestination: RECT,
    pub rcSource: RECT,
    pub opacity: u8,
    pub fVisible: BOOL,
    pub fSourceClientAreaOnly: BOOL,
}

/// DEVMODEW（Windows 7+ 布局，含 dmPosition 等字段）
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DEVMODEW {
    pub dmDeviceName: [u16; 32],
    pub dmSpecVersion: u16,
    pub dmDriverVersion: u16,
    pub dmSize: u16,
    pub dmDriverExtra: u16,
    pub dmFields: u32,
    pub dmPositionX: i32,
    pub dmPositionY: i32,
    pub dmDisplayOrientation: u32,
    pub dmDisplayFixedOutput: u32,
    pub dmColor: i16,
    pub dmDuplex: i16,
    pub dmYResolution: i16,
    pub dmTTOption: i16,
    pub dmCollate: i16,
    pub dmFormName: [u16; 32],
    pub dmLogPixels: u16,
    pub dmBitsPerPel: u32,
    pub dmPelsWidth: u32,
    pub dmPelsHeight: u32,
    pub dmDisplayFlags: u32,
    pub dmDisplayFrequency: u32,
    pub dmICMMethod: u32,
    pub dmICMIntent: u32,
    pub dmMediaType: u32,
    pub dmDitherType: u32,
    pub dmReserved1: u32,
    pub dmReserved2: u32,
    pub dmPanningWidth: u32,
    pub dmPanningHeight: u32,
}

impl Default for DEVMODEW {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

// ---------------------------------------------------------------------------
// 常量
// ---------------------------------------------------------------------------
pub const GWL_STYLE: i32 = -16;
pub const GWL_EXSTYLE: i32 = -20;

pub const WS_CAPTION: i64 = 0x00C0_0000;
pub const WS_THICKFRAME: i64 = 0x0004_0000;
pub const WS_POPUP: i64 = 0x8000_0000;
pub const WS_VISIBLE: i64 = 0x1000_0000;
pub const WS_CLIPCHILDREN: i64 = 0x0200_0000;
pub const WS_CLIPSIBLINGS: i64 = 0x0400_0000;

pub const WS_EX_TOOLWINDOW: i64 = 0x0000_0080;
pub const WS_EX_APPWINDOW: i64 = 0x0004_0000;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_NOOWNERZORDER: u32 = 0x0200;

pub const SW_RESTORE: i32 = 9;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

const DWM_TNP_RECTDESTINATION: u32 = 0x0000_0001;
const DWM_TNP_OPACITY: u32 = 0x0000_0004;
const DWM_TNP_VISIBLE: u32 = 0x0000_0008;
const DWM_TNP_SOURCECLIENTAREAONLY: u32 = 0x0000_0010;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const DIF_REGISTERDEVICE: u32 = 0x0000_0019;
const DICD_GENERATE_ID: u32 = 0x0000_0001;
const SPDRP_HARDWAREID: u32 = 0x0000_0001;
const INSTALLFLAG_FORCE: u32 = 0x0000_0001;
const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
const CDS_UPDATEREGISTRY: u32 = 0x0000_0001;
const DM_PELSWIDTH: u32 = 0x0008_0000;
const DM_PELSHEIGHT: u32 = 0x0010_0000;
const DM_DISPLAYFREQUENCY: u32 = 0x0040_0000;

// ---------------------------------------------------------------------------
// FFI 声明
// ---------------------------------------------------------------------------
#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(cb: extern "system" fn(HWND, isize) -> BOOL, lparam: isize) -> BOOL;
    fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    fn GetWindowTextW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    fn GetClassNameW(hwnd: HWND, buf: *mut u16, max: i32) -> i32;
    fn IsWindowVisible(hwnd: HWND) -> BOOL;
    fn IsWindow(hwnd: HWND) -> BOOL;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn IsZoomed(hwnd: HWND) -> BOOL;
    fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
    fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    fn SetWindowPos(hwnd: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
    fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR;
    fn GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFOEXW) -> BOOL;
    fn EnumDisplayMonitors(
        dc: isize,
        clip: *mut RECT,
        cb: extern "system" fn(HMONITOR, isize, *mut RECT, isize) -> BOOL,
        data: isize,
    ) -> BOOL;
    fn EnumDisplayDevicesW(
        device: *const u16,
        index: u32,
        disp: *mut DISPLAY_DEVICEW,
        flags: u32,
    ) -> BOOL;
    fn AdjustWindowRectEx(rect: *mut RECT, style: u32, menu: BOOL, exstyle: u32) -> BOOL;
    fn CreateWindowExW(
        exstyle: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: isize,
        instance: isize,
        param: isize,
    ) -> HWND;
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn FindWindowW(class: *const u16, name: *const u16) -> HWND;
    fn MoveWindow(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, repaint: BOOL) -> BOOL;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
    fn SetProcessDpiAwarenessContext(ctx: isize) -> BOOL;
    fn ChangeDisplaySettingsExW(
        device: *const u16,
        mode: *mut DEVMODEW,
        hwnd: HWND,
        flags: u32,
        param: isize,
    ) -> i32;
    fn EnumDisplaySettingsW(device: *const u16, mode: u32, devmode: *mut DEVMODEW) -> BOOL;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: BOOL, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(handle: isize, flags: u32, buf: *mut u16, size: *mut u32) -> BOOL;
    fn CloseHandle(handle: isize) -> BOOL;
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmRegisterThumbnail(dest: HWND, src: HWND, thumb: *mut isize) -> i32;
    fn DwmUpdateThumbnailProperties(thumb: isize, props: *const DWM_THUMBNAIL_PROPERTIES) -> i32;
    fn DwmUnregisterThumbnail(thumb: isize) -> i32;
}

#[link(name = "setupapi")]
unsafe extern "system" {
    fn SetupDiCreateDeviceInfoList(guid: *const GUID, parent: HWND) -> isize;
    fn SetupDiCreateDeviceInfoW(
        set: isize,
        name: *const u16,
        guid: *const GUID,
        desc: *const u16,
        parent: HWND,
        flags: u32,
        did: *mut SP_DEVINFO_DATA,
    ) -> BOOL;
    fn SetupDiSetDeviceRegistryPropertyW(
        set: isize,
        did: *mut SP_DEVINFO_DATA,
        prop: u32,
        data: *const u8,
        size: u32,
    ) -> BOOL;
    fn SetupDiCallClassInstaller(
        function: u32,
        set: isize,
        did: *mut SP_DEVINFO_DATA,
    ) -> BOOL;
    fn SetupDiDestroyDeviceInfoList(set: isize) -> BOOL;
    fn SetupDiGetClassDevsW(guid: *const GUID, enumerator: *const u16, parent: HWND, flags: u32) -> isize;
    fn SetupDiEnumDeviceInfo(set: isize, index: u32, did: *mut SP_DEVINFO_DATA) -> BOOL;
    fn SetupDiGetDeviceRegistryPropertyW(
        set: isize,
        did: *mut SP_DEVINFO_DATA,
        prop: u32,
        reg_type: *mut u32,
        buf: *mut u8,
        size: u32,
        required: *mut u32,
    ) -> BOOL;
    fn SetupDiGetDeviceInstanceIdW(
        set: isize,
        did: *mut SP_DEVINFO_DATA,
        buf: *mut u16,
        size: u32,
        required: *mut u32,
    ) -> BOOL;
}

#[link(name = "newdev")]
unsafe extern "system" {
    fn UpdateDriverForPlugAndPlayDevicesW(
        parent: HWND,
        hwid: *const u16,
        inf: *const u16,
        flags: u32,
        reboot: *mut BOOL,
    ) -> BOOL;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        parent: HWND,
        verb: *const u16,
        file: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CLSIDFromString(s: *const u16, guid: *mut GUID) -> i32;
}

// ---------------------------------------------------------------------------
// 工具函数
// ---------------------------------------------------------------------------
pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().to_string()
}

pub fn is_admin() -> bool {
    // 尝试打开物理磁盘符号链接来判断提升权限；简单可靠：尝试写 System32 下的临时文件
    let probe = Path::new(r"C:\Windows\System32\vddock_admin_probe.tmp");
    match std::fs::write(probe, b"1") {
        Ok(_) => {
            let _ = std::fs::remove_file(probe);
            true
        }
        Err(_) => false,
    }
}

pub fn window_text(hwnd: HWND) -> String {
    let n = unsafe { GetWindowTextLengthW(hwnd) };
    if n <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (n + 1) as usize];
    unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), n + 1) };
    from_wide(&buf)
}

pub fn class_name(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 256];
    unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 256) };
    from_wide(&buf)
}

pub fn process_name(hwnd: HWND) -> String {
    let mut pid: u32 = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return String::new();
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return String::new();
    }
    let full = from_wide(&buf[..size as usize]);
    Path::new(&full)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or(full)
}

pub fn get_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        None
    } else {
        Some((r.left, r.top, r.right, r.bottom))
    }
}

pub fn is_window(hwnd: HWND) -> bool {
    unsafe { IsWindow(hwnd) != 0 }
}

pub fn is_iconic(hwnd: HWND) -> bool {
    unsafe { IsIconic(hwnd) != 0 }
}

pub fn restore(hwnd: HWND) {
    if is_iconic(hwnd) {
        unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
}

pub fn get_style(hwnd: HWND) -> (i64, i64) {
    unsafe {
        (
            GetWindowLongPtrW(hwnd, GWL_STYLE) as i64,
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as i64,
        )
    }
}

pub fn set_style(hwnd: HWND, style: i64, exstyle: i64) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, exstyle as isize);
    }
}

pub fn move_to(hwnd: HWND, rect: (i32, i32, i32, i32), framechanged: bool) -> bool {
    let mut flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    if framechanged {
        flags |= SWP_FRAMECHANGED;
    }
    unsafe {
        SetWindowPos(
            hwnd,
            0,
            rect.0,
            rect.1,
            rect.2 - rect.0,
            rect.3 - rect.1,
            flags,
        ) != 0
    }
}

/// 让客户区刚好等于 target 尺寸（保留标题栏/边框时使用）
pub fn fit_client_rect(hwnd: HWND, target: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
    let (style, exstyle) = get_style(hwnd);
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: target.2 - target.0,
        bottom: target.3 - target.1,
    };
    unsafe { AdjustWindowRectEx(&mut rc, style as u32, 0, exstyle as u32) };
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    (target.0 + rc.left, target.1 + rc.top, target.0 + rc.left + w, target.1 + rc.top + h)
}

// ---------------------------------------------------------------------------
// 窗口 / 显示器枚举
// ---------------------------------------------------------------------------
#[derive(Clone)]
pub struct WinInfo {
    pub hwnd: HWND,
    pub title: String,
    pub class: String,
    pub proc: String,
    pub iconic: bool,
    pub rect: (i32, i32, i32, i32),
}

extern "system" fn enum_windows_cb(hwnd: HWND, lparam: isize) -> BOOL {
    unsafe {
        let list = &mut *(lparam as *mut Vec<WinInfo>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let title = window_text(hwnd);
        if title.is_empty() {
            return 1;
        }
        let class = class_name(hwnd);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Windows.UI.Core.CoreWindow"
        ) {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            return 1;
        }
        let rect = get_rect(hwnd).unwrap_or((0, 0, 0, 0));
        list.push(WinInfo {
            hwnd,
            title,
            class,
            proc: process_name(hwnd),
            iconic: IsIconic(hwnd) != 0,
            rect,
        });
        1
    }
}

pub fn enum_windows() -> Vec<WinInfo> {
    let mut list: Vec<WinInfo> = Vec::new();
    unsafe { EnumWindows(enum_windows_cb, &mut list as *mut _ as isize) };
    list
}

#[derive(Clone)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub device: String,
    pub label: String,
    pub device_id: String,
    pub rect: (i32, i32, i32, i32),
    pub primary: bool,
}

extern "system" fn enum_monitors_cb(
    monitor: HMONITOR,
    _dc: isize,
    _rect: *mut RECT,
    lparam: isize,
) -> BOOL {
    unsafe {
        let list = &mut *(lparam as *mut Vec<Monitor>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let device = from_wide(&info.szDevice);
            let mut dd: DISPLAY_DEVICEW = std::mem::zeroed();
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            let dev_w = wide(&device);
            let (label, device_id) = if EnumDisplayDevicesW(dev_w.as_ptr(), 0, &mut dd, 0) != 0 {
                (from_wide(&dd.DeviceString), from_wide(&dd.DeviceID))
            } else {
                (String::new(), String::new())
            };
            list.push(Monitor {
                handle: monitor,
                device,
                label,
                device_id,
                rect: (
                    info.rcMonitor.left,
                    info.rcMonitor.top,
                    info.rcMonitor.right,
                    info.rcMonitor.bottom,
                ),
                primary: info.dwFlags & 1 != 0,
            });
        }
        1
    }
}

pub fn enum_monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe { EnumDisplayMonitors(0, std::ptr::null_mut(), enum_monitors_cb, &mut list as *mut _ as isize) };
    list
}

/// 挑出虚拟显示器：优先 MTT/Virtual 标识，其次取最小的非主屏
pub fn pick_virtual_monitor(mons: &[Monitor]) -> Option<Monitor> {
    if let Some(m) = mons.iter().find(|m| {
        let blob = format!("{}{}", m.device_id, m.label).to_uppercase();
        blob.contains("MTT") || blob.contains("VIRTUAL")
    }) {
        return Some(m.clone());
    }
    mons.iter()
        .filter(|m| !m.primary)
        .min_by_key(|m| (m.rect.2 - m.rect.0) * (m.rect.3 - m.rect.1))
        .cloned()
}

pub fn monitor_of_window(hwnd: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }
}

// ---------------------------------------------------------------------------
// DWM 预览
// ---------------------------------------------------------------------------
pub fn register_thumbnail(dest: HWND, src: HWND) -> Option<isize> {
    let mut thumb: isize = 0;
    let hr = unsafe { DwmRegisterThumbnail(dest, src, &mut thumb) };
    if hr == 0 && thumb != 0 {
        Some(thumb)
    } else {
        None
    }
}

pub fn update_thumbnail(thumb: isize, w: i32, h: i32) {
    let props = DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
        rcDestination: RECT { left: 0, top: 0, right: w, bottom: h },
        rcSource: RECT::default(),
        opacity: 255,
        fVisible: 1,
        fSourceClientAreaOnly: 0,
    };
    unsafe { DwmUpdateThumbnailProperties(thumb, &props) };
}

pub fn unregister_thumbnail(thumb: isize) {
    unsafe { DwmUnregisterThumbnail(thumb) };
}

/// 在 parent 下创建一个子窗口用于承载 DWM 预览
pub fn create_preview_child(parent: HWND) -> HWND {
    let class = wide("STATIC");
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0x4000_0000 | 0x1000_0000 | 0x0200_0000, // WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN
            0,
            0,
            100,
            100,
            parent,
            0,
            GetModuleHandleW(std::ptr::null()) as isize,
            0,
        )
    }
}

pub fn move_child(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    unsafe { MoveWindow(hwnd, x, y, w.max(8), h.max(8), 1) };
}

// ---------------------------------------------------------------------------
// 虚拟屏 打开 / 关闭（不需要管理员）
// ---------------------------------------------------------------------------
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LUID {
    pub low: u32,
    pub high: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PATH_SOURCE_INFO {
    pub adapter_id: LUID,
    pub id: u32,
    pub mode_info_idx: u32,
    pub status_flags: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct RATIONAL {
    pub numerator: u32,
    pub denominator: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PATH_TARGET_INFO {
    pub adapter_id: LUID,
    pub id: u32,
    pub mode_info_idx: u32,
    pub output_technology: u32,
    pub rotation: u32,
    pub scaling: u32,
    pub refresh_rate: RATIONAL,
    pub scan_line_ordering: u32,
    pub target_available: i32,
    pub status_flags: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PATH_INFO {
    pub source_info: PATH_SOURCE_INFO,
    pub target_info: PATH_TARGET_INFO,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TARGET_DEVICE_NAME {
    pub type_: u32,
    pub size: u32,
    pub adapter_id: LUID,
    pub id: u32,
    pub mode_info_idx: u32,
    pub output_technology: u32,
    pub edid_manufacture_id: u16,
    pub edid_product_code: u16,
    pub connector_instance: u32,
    pub friendly_name: [u16; 64],
    pub device_path: [u16; 128],
}

impl Default for TARGET_DEVICE_NAME {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

unsafe extern "system" {
    fn GetDisplayConfigBufferSizes(flags: u32, num_path: *mut u32, num_mode: *mut u32) -> i32;
    fn QueryDisplayConfig(
        flags: u32,
        num_path: *mut u32,
        paths: *mut PATH_INFO,
        num_mode: *mut u32,
        modes: *mut u8,
        current: *mut u32,
    ) -> i32;
    fn DisplayConfigGetDeviceInfo(packet: *mut TARGET_DEVICE_NAME) -> i32;
    fn SetDisplayConfig(
        num_path: u32,
        paths: *const PATH_INFO,
        num_mode: u32,
        modes: *const u8,
        flags: u32,
    ) -> i32;
}

const QDC_ALL_PATHS: u32 = 1;
const MODE_INFO_SIZE: usize = 64;
const DISPLAYCONFIG_PATH_ACTIVE: u32 = 1;

/// 取当前所有显示路径（paths, modes 缓冲）
fn query_paths() -> Option<(Vec<PATH_INFO>, Vec<u8>, u32)> {
    unsafe {
        let mut np: u32 = 0;
        let mut nm: u32 = 0;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut np, &mut nm) != 0 {
            return None;
        }
        let mut paths = vec![PATH_INFO::default(); np as usize];
        let mut modes = vec![0u8; (nm as usize) * MODE_INFO_SIZE];
        let mut np2 = np;
        let mut nm2 = nm;
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut np2,
            paths.as_mut_ptr(),
            &mut nm2,
            modes.as_mut_ptr(),
            std::ptr::null_mut(),
        ) != 0
        {
            return None;
        }
        paths.truncate(np2 as usize);
        modes.truncate((nm2 as usize) * MODE_INFO_SIZE);
        Some((paths, modes, nm2))
    }
}

/// 找出虚拟显示（按目标设备名匹配 MTT / VDD）
fn virtual_path_index(paths: &[PATH_INFO]) -> Option<usize> {
    unsafe {
        for (i, p) in paths.iter().enumerate() {
            let mut tn = TARGET_DEVICE_NAME {
                type_: 2, // DISPLAYCONFIG_TARGET_DEVICE_NAME
                size: std::mem::size_of::<TARGET_DEVICE_NAME>() as u32,
                ..Default::default()
            };
            tn.adapter_id = p.target_info.adapter_id;
            tn.id = p.target_info.id;
            if DisplayConfigGetDeviceInfo(&mut tn) != 0 {
                continue;
            }
            let name = from_wide(&tn.friendly_name).to_uppercase();
            let dev = from_wide(&tn.device_path).to_uppercase();
            if name.contains("MTT") || name.contains("VDD") || dev.contains("MTT") {
                return Some(i);
            }
        }
        None
    }
}

/// 关闭虚拟屏：把该目标从桌面拓扑里摘掉（不需要管理员）
pub fn detach_virtual_display() -> bool {
    let Some((mut paths, modes, nm)) = query_paths() else {
        return false;
    };
    let Some(idx) = virtual_path_index(&paths) else {
        return false;
    };
    if paths[idx].flags & DISPLAYCONFIG_PATH_ACTIVE == 0 {
        return true; // 已经是关的
    }
    paths[idx].flags &= !DISPLAYCONFIG_PATH_ACTIVE;
    paths[idx].source_info.id = u32::MAX;
    paths[idx].source_info.mode_info_idx = u32::MAX;
    paths[idx].target_info.mode_info_idx = u32::MAX;
    let flags = 0x0000_0020 | 0x0000_0080; // SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_APPLY
    unsafe {
        SetDisplayConfig(
            paths.len() as u32,
            paths.as_ptr(),
            nm,
            modes.as_ptr(),
            flags,
        ) == 0
    }
}

/// 打开虚拟屏：恢复扩展拓扑（不需要管理员）
pub fn attach_virtual_display() -> bool {
    // SDC_TOPOLOGY_EXTEND | SDC_APPLY
    let ok = unsafe { SetDisplayConfig(0, std::ptr::null(), 0, std::ptr::null(), 0x0000_0004 | 0x0000_0080) == 0 };
    if !ok {
        // 兜底：系统自带的显示切换
        let _ = std::process::Command::new("DisplaySwitch.exe")
            .arg("/extend")
            .creation_flags_detached()
            .status();
    }
    std::thread::sleep(std::time::Duration::from_millis(1200));
    ok
}

/// 虚拟显示设备是否已安装（不判断当前是否连接）
pub fn vdd_installed() -> bool {
    find_vdd_instance().is_some()
}

pub fn find_window_by_title(title: &str) -> HWND {
    let t = wide(title);
    unsafe { FindWindowW(std::ptr::null(), t.as_ptr()) }
}

// ---------------------------------------------------------------------------
// 屏幕抓取（预览用）
// ---------------------------------------------------------------------------
const SRCCOPY: u32 = 0x00CC_0020;
const CAPTUREBLT: u32 = 0x4000_0000;
const DIB_RGB_COLORS: u32 = 0;
const BI_RGB: u32 = 0;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct BITMAPINFOHEADER {
    biSize: u32,
    biWidth: i32,
    biHeight: i32,
    biPlanes: u16,
    biBitCount: u16,
    biCompression: u32,
    biSizeImage: u32,
    biXPelsPerMeter: i32,
    biYPelsPerMeter: i32,
    biClrUsed: u32,
    biClrImportant: u32,
}

unsafe extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn BitBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, rop: u32) -> BOOL;
    fn GetDIBits(dc: isize, bmp: isize, start: u32, lines: u32, bits: *mut u8, bi: *mut BITMAPINFOHEADER, usage: u32) -> i32;
    fn DeleteObject(obj: isize) -> BOOL;
    fn DeleteDC(dc: isize) -> BOOL;
    fn GetDC(h: HWND) -> isize;
    fn ReleaseDC(h: HWND, dc: isize) -> i32;
    fn GetSystemMetrics(idx: i32) -> i32;
}

/// 抓取屏幕区域（物理像素），返回 (宽, 高, RGBA 数据)
pub fn grab_rect(rect: (i32, i32, i32, i32)) -> Option<(usize, usize, Vec<u8>)> {
    let w = rect.2 - rect.0;
    let h = rect.3 - rect.1;
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, bmp);
        let ok = BitBlt(mem_dc, 0, 0, w, h, screen_dc, rect.0, rect.1, SRCCOPY | CAPTUREBLT);
        let mut out = vec![0u8; (w * h * 4) as usize];
        if ok != 0 {
            let mut bi = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // 负数 = 自上而下
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let lines = GetDIBits(mem_dc, bmp, 0, h as u32, out.as_mut_ptr(), &mut bi, DIB_RGB_COLORS);
            if lines == 0 {
                out.clear();
            }
        } else {
            out.clear();
        }
        SelectObject(mem_dc, old);
        DeleteObject(bmp);
        DeleteDC(mem_dc);
        ReleaseDC(0, screen_dc);
        if out.is_empty() {
            return None;
        }
        // BGRA -> RGBA
        for px in out.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        Some((w as usize, h as usize, out))
    }
}

/// 虚拟桌面尺寸，用于兜底判断
pub fn virtual_screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(78), GetSystemMetrics(79)) }
}

// ---------------------------------------------------------------------------
// 虚拟显示驱动：安装 / 卸载 / 分辨率
// ---------------------------------------------------------------------------
pub const VDD_INF: &[u8] = include_bytes!("../res/MttVDD.inf");
pub const VDD_CAT: &[u8] = include_bytes!("../res/MttVDD.cat");
pub const VDD_DLL: &[u8] = include_bytes!("../res/MttVDD.dll");
pub const VDD_XML: &[u8] = include_bytes!("../res/vdd_settings.xml");

pub fn driver_dir() -> std::path::PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    Path::new(&base).join("VirtualScreenDock").join("driver")
}

pub fn settings_dir() -> std::path::PathBuf {
    Path::new(r"C:\VirtualDisplayDriver").to_path_buf()
}

/// 释放内嵌驱动文件
pub fn extract_driver() -> Result<std::path::PathBuf, String> {
    let dir = driver_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败: {e}"))?;
    for (name, data) in [
        ("MttVDD.inf", VDD_INF),
        ("MttVDD.cat", VDD_CAT),
        ("MttVDD.dll", VDD_DLL),
    ] {
        std::fs::write(dir.join(name), data).map_err(|e| format!("写入 {name} 失败: {e}"))?;
    }
    let sdir = settings_dir();
    std::fs::create_dir_all(&sdir).map_err(|e| format!("创建设置目录失败: {e}"))?;
    std::fs::write(sdir.join("vdd_settings.xml"), VDD_XML)
        .map_err(|e| format!("写入 vdd_settings.xml 失败: {e}"))?;
    Ok(dir.join("MttVDD.inf"))
}

/// 枚举设备，找出硬件 ID 为 Root\MttVDD 的实例 ID（如 ROOT\MTTVDD\0000）
pub fn find_vdd_instance() -> Option<String> {
    const DIGCF_ALLCLASSES: u32 = 0x0000_0004;
    let guid_display: Vec<u16> = wide("{4d36e968-e325-11ce-bfc1-08002be10318}");
    unsafe {
        let mut guid = GUID::default();
        CLSIDFromString(guid_display.as_ptr(), &mut guid);
        let set = SetupDiGetClassDevsW(std::ptr::null(), std::ptr::null(), 0, DIGCF_ALLCLASSES);
        if set == 0 || set == -1 {
            return None;
        }
        let mut found: Option<String> = None;
        let mut idx = 0u32;
        loop {
            let mut did: SP_DEVINFO_DATA = std::mem::zeroed();
            did.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, idx, &mut did) == 0 {
                break;
            }
            idx += 1;
            let mut buf = vec![0u8; 1024];
            let mut req = 0u32;
            let mut reg_type = 0u32;
            if SetupDiGetDeviceRegistryPropertyW(
                set,
                &mut did,
                SPDRP_HARDWAREID,
                &mut reg_type,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut req,
            ) != 0
            {
                let units: Vec<u16> = buf
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let hw = from_wide(&units);
                if hw.to_uppercase().contains("ROOT\\MTTVDD") {
                    let mut idbuf = [0u16; 512];
                    let mut idreq = 0u32;
                    if SetupDiGetDeviceInstanceIdW(
                        set,
                        &mut did,
                        idbuf.as_mut_ptr(),
                        idbuf.len() as u32,
                        &mut idreq,
                    ) != 0
                    {
                        found = Some(from_wide(&idbuf));
                        break;
                    }
                }
            }
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}

/// 创建 Root\MttVDD 设备节点并安装 INF（需要管理员）
pub fn install_vdd_driver() -> Result<(), String> {
    let inf_path = extract_driver()?;

    // 设备已存在：直接跳过创建，只重新绑定驱动
    let already = find_vdd_instance().is_some();
    if !already {
        create_vdd_device_node()?;
    }

    let hwid_w = wide("Root\\MttVDD");
    let inf_w = wide(&inf_path.to_string_lossy());
    let mut reboot: BOOL = 0;
    unsafe {
        if UpdateDriverForPlugAndPlayDevicesW(
            0,
            hwid_w.as_ptr(),
            inf_w.as_ptr(),
            INSTALLFLAG_FORCE,
            &mut reboot,
        ) == 0
        {
            // 驱动已装但更新失败时，只要虚拟屏已存在也算成功
            if pick_virtual_monitor(&enum_monitors()).is_none() {
                return Err("驱动安装失败（可能是系统策略或签名问题）".into());
            }
        }
    }
    Ok(())
}

fn create_vdd_device_node() -> Result<(), String> {
    let mut guid = GUID::default();
    let guid_text = wide("{4d36e968-e325-11ce-bfc1-08002be10318}");
    unsafe { CLSIDFromString(guid_text.as_ptr(), &mut guid) };

    unsafe {
        let set = SetupDiCreateDeviceInfoList(&guid, 0);
        if set == 0 || set == -1 {
            return Err("SetupDiCreateDeviceInfoList 失败".into());
        }

        let mut did: SP_DEVINFO_DATA = std::mem::zeroed();
        did.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
        let dev_name = wide("MttVDD");
        if SetupDiCreateDeviceInfoW(
            set,
            dev_name.as_ptr(),
            &guid,
            std::ptr::null(),
            0,
            DICD_GENERATE_ID,
            &mut did,
        ) == 0
        {
            SetupDiDestroyDeviceInfoList(set);
            return Err("创建设备信息失败".into());
        }

        // REG_MULTI_SZ，宽字符、双 0 结尾
        let mut hwid: Vec<u16> = wide("Root\\MttVDD");
        hwid.push(0);
        let bytes = std::slice::from_raw_parts(hwid.as_ptr() as *const u8, hwid.len() * 2);
        if SetupDiSetDeviceRegistryPropertyW(
            set,
            &mut did,
            SPDRP_HARDWAREID,
            bytes.as_ptr(),
            bytes.len() as u32,
        ) == 0
        {
            SetupDiDestroyDeviceInfoList(set);
            return Err("写入硬件 ID 失败".into());
        }

        if SetupDiCallClassInstaller(DIF_REGISTERDEVICE, set, &mut did) == 0 {
            SetupDiDestroyDeviceInfoList(set);
            return Err("注册设备失败".into());
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    Ok(())
}

/// 把虚拟屏设置为指定分辨率（并摆到主屏右侧）
pub fn set_virtual_mode(device: &str, width: u32, height: u32, hz: u32) -> bool {
    const DM_POSITION: u32 = 0x0000_0020;
    let dev = wide(device);
    unsafe {
        let mut dm = DEVMODEW::default();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(dev.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) == 0 {
            return false;
        }
        let primary_w = enum_monitors()
            .iter()
            .find(|m| m.primary)
            .map(|m| m.rect.2 - m.rect.0)
            .unwrap_or(1920);
        dm.dmPelsWidth = width;
        dm.dmPelsHeight = height;
        dm.dmDisplayFrequency = hz;
        dm.dmPositionX = primary_w;
        dm.dmPositionY = 0;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_POSITION;
        ChangeDisplaySettingsExW(dev.as_ptr(), &mut dm, 0, CDS_UPDATEREGISTRY, 0) == 0
    }
}

/// 以管理员身份重新启动自身
pub fn run_elevated(exe: &str, args: &str) -> bool {
    let verb = wide("runas");
    let file = wide(exe);
    let params = wide(args);
    unsafe {
        let r = ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            1,
        );
        r > 32
    }
}

pub fn restart_device() -> bool {
    let Some(inst) = find_vdd_instance() else {
        return false;
    };
    let out = std::process::Command::new("pnputil")
        .args(["/restart-device", &inst])
        .creation_flags_detached()
        .output();
    matches!(out, Ok(o) if o.status.success())
}

trait Detached {
    fn creation_flags_detached(&mut self) -> &mut Self;
}

impl Detached for std::process::Command {
    fn creation_flags_detached(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}
