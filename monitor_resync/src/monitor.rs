use winapi::um::winuser::{
    EnumDisplayMonitors, EnumDisplaySettingsW, EnumWindows, GetMonitorInfoW, GetWindowRect,
    IsWindowVisible, GetWindowTextLengthW, GetForegroundWindow,
    MONITORINFOEXW, MONITORINFO, ENUM_CURRENT_SETTINGS, WM_SYSCOMMAND, SC_MONITORPOWER,
    HWND_BROADCAST,
};
use winapi::shared::windef::{RECT, HMONITOR, HDC, HWND};
use winapi::shared::minwindef::{LPARAM, BOOL};
use winapi::um::wingdi::DEVMODEW;

pub struct MonitorInfo {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
    pub rect: RECT,
}

impl MonitorInfo {
    pub fn label(&self, primary_word: &str) -> String {
        if self.primary {
            format!("{} ({}x{}, {})", self.name, self.width, self.height, primary_word)
        } else {
            format!("{} ({}x{})", self.name, self.width, self.height)
        }
    }
}

thread_local! {
    static RESULTS: std::cell::RefCell<Vec<MonitorInfo>> = std::cell::RefCell::new(Vec::new());
    static TARGET_RECT: std::cell::RefCell<Option<RECT>> = std::cell::RefCell::new(None);
    static FOUND_HWND: std::cell::RefCell<HWND> = std::cell::RefCell::new(std::ptr::null_mut());
}

fn query_resolution(name: &str) -> (i32, i32) {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(wide.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0 {
            (dm.dmPelsWidth as i32, dm.dmPelsHeight as i32)
        } else {
            (0, 0)
        }
    }
}

unsafe extern "system" fn enum_cb(
    hmon: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    _lparam: LPARAM,
) -> BOOL {
    unsafe {
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi as *mut _ as *mut MONITORINFO) != 0 {
            let wstr: Vec<u16> = mi.szDevice.iter().cloned().collect();
            let name = {
                let end = wstr.iter().position(|&c| c == 0).unwrap_or(wstr.len());
                String::from_utf16_lossy(&wstr[..end])
            };
            let (width, height) = query_resolution(&name);
            let primary = (mi.dwFlags & 1) != 0;
            RESULTS.with(|r| {
                r.borrow_mut().push(MonitorInfo {
                    name,
                    width,
                    height,
                    primary,
                    rect: mi.rcMonitor,
                });
            });
        }
        1
    }
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    RESULTS.with(|r| r.borrow_mut().clear());
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_cb),
            0 as LPARAM,
        );
    }
    RESULTS.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Finds a visible top-level window whose center lies on the monitor with the given rect.
unsafe extern "system" fn find_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(hwnd as *mut _) == 0 {
            return 1;
        }
        // Skip windows without a title (e.g. desktop, taskbar).
        if GetWindowTextLengthW(hwnd as *mut _) == 0 {
            return 1;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd as *mut _, &mut r) == 0 {
            return 1;
        }
        // Skip windows with an empty rect (e.g. hidden tools).
        if r.right <= r.left || r.bottom <= r.top {
            return 1;
        }
        let cx = (r.left + r.right) / 2;
        let cy = (r.top + r.bottom) / 2;
        if let Some(target) = TARGET_RECT.with(|t| *t.borrow()) {
            if cx >= target.left && cx < target.right && cy >= target.top && cy < target.bottom {
                TARGET_RECT.with(|t| *t.borrow_mut() = None);
                // Store hwnd in a thread-local slot; smuggling the pointer
                // through lparam is not safe here.
                FOUND_HWND.with(|f| *f.borrow_mut() = hwnd);
                return 0; // stop enumeration
            }
        }
        1
    }
}

fn find_window_on(rect: RECT) -> Option<HWND> {
    TARGET_RECT.with(|t| *t.borrow_mut() = Some(rect));
    FOUND_HWND.with(|f| *f.borrow_mut() = std::ptr::null_mut());
    unsafe {
        EnumWindows(Some(find_cb), 0 as LPARAM);
    }
    let hwnd = FOUND_HWND.with(|f| *f.borrow());
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd)
    }
}

fn send_power(target: Option<HWND>, param: isize) {
    unsafe {
        match target {
            Some(hwnd) => {
                winapi::um::winuser::SendMessageW(hwnd, WM_SYSCOMMAND, SC_MONITORPOWER as usize, param);
            }
            None => {
                winapi::um::winuser::SendMessageW(
                    HWND_BROADCAST,
                    WM_SYSCOMMAND,
                    SC_MONITORPOWER as usize,
                    param,
                );
            }
        }
    }
}

pub fn debug_report() -> String {
    let mut out = String::new();
    let mons = list_monitors();
    for (i, m) in mons.iter().enumerate() {
        out.push_str(&format!("Monitor {}: {} ({}x{}) primary={} rect=({},{})-({},{})\n",
            i + 1, m.name, m.width, m.height, m.primary,
            m.rect.left, m.rect.top, m.rect.right, m.rect.bottom));
        match find_window_on(m.rect) {
            Some(hwnd) => {
                let mut buf = vec![0u16; 256];
                let len = unsafe { winapi::um::winuser::GetWindowTextW(hwnd as *mut _, buf.as_mut_ptr(), 256) };
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                let mut r: RECT = unsafe { std::mem::zeroed() };
                unsafe { winapi::um::winuser::GetWindowRect(hwnd as *mut _, &mut r) };
                out.push_str(&format!("  -> znaleziono okno: '{}' rect=({},{})-({},{})\n", title, r.left, r.top, r.right, r.bottom));
            }
            None => out.push_str("  -> BRAK OKNA (fallback: broadcast!)\n"),
        }
    }
    out
}

/// monitor_index: 0 = wszystkie (broadcast), >0 = index+1-ty monitor z listy
pub fn send_monitor_power_off(monitor_index: usize) {
    let target = if monitor_index == 0 {
        None
    } else {
        let mons = list_monitors();
        mons.get(monitor_index - 1).and_then(|m| find_window_on(m.rect))
    };
    send_power(target, 2);
}

/// Włączanie: wyślij do tego samego okna; jeśli go nie ma, spróbuj okna
/// foreground, a ostatecznie broadcast.
pub fn send_monitor_power_on(monitor_index: usize) {
    let target = if monitor_index == 0 {
        None
    } else {
        let mons = list_monitors();
        mons.get(monitor_index - 1).and_then(|m| find_window_on(m.rect))
    };
    let target = target.or_else(|| {
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() { None } else { Some(fg) }
    });
    // target == None -> send_power wysyła broadcast
    send_power(target, -1);
}