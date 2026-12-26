use std::time::Duration;
use winapi::shared::minwindef::{LPARAM, BOOL, DWORD, BYTE};
use winapi::shared::windef::{RECT, HMONITOR, HDC};
use winapi::um::lowlevelmonitorconfigurationapi::{
    SetVCPFeature, GetVCPFeatureAndVCPFeatureReply,
};
use winapi::um::physicalmonitorenumerationapi::{
    GetPhysicalMonitorsFromHMONITOR, GetNumberOfPhysicalMonitorsFromHMONITOR,
    DestroyPhysicalMonitor, PHYSICAL_MONITOR,
};
use winapi::um::winuser::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    MONITORINFOEXW, MONITORINFO, ENUM_CURRENT_SETTINGS,
};
use winapi::um::wingdi::DEVMODEW;

/// VCP codes (MCCS)
const VCP_POWER_MODE: BYTE = 0xD6;
const POWER_ON: DWORD = 0x04;
const POWER_OFF: DWORD = 0x05;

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

unsafe extern "system" fn collect_cb(
    hmon: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    unsafe {
        let vec = &mut *(lparam as *mut Vec<HMONITOR>);
        vec.push(hmon);
    }
    1
}

fn hmonitor_list() -> Vec<HMONITOR> {
    let mut v = Vec::<HMONITOR>::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect_cb),
            &mut v as *mut Vec<HMONITOR> as LPARAM,
        );
    }
    v
}

/// Collects physical monitor handles for the i-th logical monitor (0-based).
/// Caller must release them with destroy_handles.
fn physical_handles_for(index: usize) -> Vec<PHYSICAL_MONITOR> {
    let hmons = hmonitor_list();
    let hmon = match hmons.get(index) {
        Some(h) => *h,
        None => return Vec::new(),
    };
    unsafe {
        let mut count: DWORD = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) == 0 || count == 0 {
            return Vec::new();
        }
        let mut phys = vec![std::mem::zeroed::<PHYSICAL_MONITOR>(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(hmon, count, phys.as_mut_ptr()) == 0 {
            return Vec::new();
        }
        phys
    }
}

fn all_physical_handles() -> Vec<PHYSICAL_MONITOR> {
    let mut out = Vec::new();
    for i in 0..hmonitor_list().len() {
        out.extend(physical_handles_for(i));
    }
    out
}

fn destroy_handles(handles: &[PHYSICAL_MONITOR]) {
    for h in handles {
        unsafe {
            DestroyPhysicalMonitor(h.hPhysicalMonitor);
        }
    }
}

/// Sets VCP power mode on a single physical monitor handle.
fn set_power(handle: winapi::um::winnt::HANDLE, value: DWORD) -> bool {
    unsafe { SetVCPFeature(handle, VCP_POWER_MODE, value) != 0 }
}

/// Reads current VCP power state; returns None if the monitor does not answer.
fn get_power(handle: winapi::um::winnt::HANDLE) -> Option<DWORD> {
    unsafe {
        let mut ty = 0;
        let mut current = 0;
        let mut max = 0;
        if GetVCPFeatureAndVCPFeatureReply(handle, VCP_POWER_MODE, &mut ty, &mut current, &mut max) != 0
        {
            Some(current)
        } else {
            None
        }
    }
}

fn power_all(monitor_index: usize, value: DWORD) -> usize {
    let handles = if monitor_index == 0 {
        all_physical_handles()
    } else {
        physical_handles_for(monitor_index - 1)
    };
    let mut sent = 0;
    for h in &handles {
        if set_power(h.hPhysicalMonitor, value) {
            sent += 1;
        }
    }
    destroy_handles(&handles);
    sent
}

fn any_off(monitor_index: usize) -> bool {
    let handles = if monitor_index == 0 {
        all_physical_handles()
    } else {
        physical_handles_for(monitor_index - 1)
    };
    let mut off = false;
    for h in &handles {
        if let Some(v) = get_power(h.hPhysicalMonitor) {
            if v != POWER_ON {
                off = true;
            }
        }
    }
    destroy_handles(&handles);
    off
}

/// monitor_index: 0 = wszystkie monitory, >0 = index+1-ty monitor z listy.
/// Wykonanie jest zablokujące (DDC/CI bywa powolne) — wołaj z wątku roboczego.
/// Zwraca liczbę monitorów, którym faktycznie wysłano polecenie.
pub fn send_monitor_power_off(monitor_index: usize) -> usize {
    power_all(monitor_index, POWER_OFF)
}

/// Włącza monitory; jeśli któryś nie raportuje stanu 'on', ponawia polecenie
/// (max 3 próby) — część monitorów gubi pierwsze polecenie po przejściu
/// przez stan uśpienia. Wykonanie jest zablokujące — wołaj z wątku roboczego.
pub fn send_monitor_power_on(monitor_index: usize) -> usize {
    let mut sent = power_all(monitor_index, POWER_ON);
    for _ in 0..2 {
        if !any_off(monitor_index) {
            break;
        }
        std::thread::sleep(Duration::from_millis(700));
        sent += power_all(monitor_index, POWER_ON);
    }
    sent
}

pub fn debug_report() -> String {
    let mut out = String::new();
    let mons = list_monitors();
    for (i, m) in mons.iter().enumerate() {
        out.push_str(&format!(
            "Monitor {}: {} ({}x{}) primary={} rect=({},{})-({},{})\n",
            i + 1, m.name, m.width, m.height, m.primary,
            m.rect.left, m.rect.top, m.rect.right, m.rect.bottom
        ));
        let handles = physical_handles_for(i);
        if handles.is_empty() {
            out.push_str("  -> BRAK DOSTEPU DDC/CI (monitor nie obsluguje DDC/CI lub kabel go nie wspiera)\n");
            continue;
        }
        for h in &handles {
            // PHYSICAL_MONITOR jest packed — kopiuj przez addr_of! + read_unaligned.
            let desc: Vec<u16> = unsafe {
                let src = std::ptr::addr_of!((*h).szPhysicalMonitorDescription) as *const u16;
                let mut out = Vec::with_capacity(128);
                for i in 0..128 {
                    let c = std::ptr::read_unaligned(src.add(i));
                    if c == 0 {
                        break;
                    }
                    out.push(c);
                }
                out
            };
            let desc = String::from_utf16_lossy(&desc);
            let power = match get_power(h.hPhysicalMonitor) {
                Some(v) => format!("power=0x{:02X}", v),
                None => "power=? (brak odpowiedzi)".to_string(),
            };
            out.push_str(&format!("  -> fizyczny: '{}' {}\n", desc, power));
        }
        destroy_handles(&handles);
    }
    out
}