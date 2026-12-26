use crate::settings::Hotkey;
use std::sync::mpsc::{Receiver, Sender};
use winapi::shared::minwindef::{LPARAM, UINT, WPARAM};
use winapi::um::processthreadsapi::GetCurrentThreadId;
use winapi::um::winuser::{
    GetMessageW, PostThreadMessageW, RegisterHotKey, TranslateMessage, UnregisterHotKey, MSG,
};

const HOTKEY_ID: i32 = 1;
const MOD_NOREPEAT: UINT = 0x4000;
const WM_HOTKEY: u32 = 0x0312;
const WM_QUIT: u32 = 0x0012;
/// Komunikat prywatny: wParam = vk, lParam = modifiers.
const WM_REGISTER: u32 = 0x8001;

pub struct HotkeyThread {
    tx: Sender<()>,
    handle: Option<std::thread::JoinHandle<()>>,
    /// Identyfikator wątku roboczego (0 gdy watek nie zyje).
    thread_id: u32,
}

impl HotkeyThread {
    /// Returns the thread handle and the receiver for hotkey events.
    pub fn new() -> (Self, Receiver<()>) {
        let (tx, rx) = std::sync::mpsc::channel();
        (Self { tx, handle: None, thread_id: 0 }, rx)
    }

    /// Runs the worker thread with a message pump (if not already running).
    pub fn start(&mut self) {
        if self.handle.is_some() {
            return;
        }
        let tx = self.tx.clone();
        let (id_tx, id_rx) = std::sync::mpsc::channel::<u32>();
        let handle = std::thread::spawn(move || {
            let _ = id_tx.send(unsafe { GetCurrentThreadId() });
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                loop {
                    let ret = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                    if ret <= 0 {
                        break;
                    }
                    match msg.message {
                        WM_HOTKEY => {
                            if msg.wParam as i32 == HOTKEY_ID {
                                let _ = tx.send(());
                            }
                        }
                        WM_REGISTER => {
                            // Register in the thread whose queue receives WM_HOTKEY.
                            let _ = RegisterHotKey(
                                std::ptr::null_mut(),
                                HOTKEY_ID,
                                msg.lParam as UINT | MOD_NOREPEAT,
                                msg.wParam as UINT,
                            );
                        }
                        _ => {}
                    }
                    TranslateMessage(&msg);
                }
            }
        });
        self.handle = Some(handle);
        self.thread_id = id_rx.recv().unwrap_or(0);
    }

    /// Registers the global hotkey in the worker thread.
    pub fn register(&mut self, hk: &Hotkey) {
        self.start();
        if self.thread_id == 0 {
            return;
        }
        unsafe {
            PostThreadMessageW(
                self.thread_id,
                WM_REGISTER,
                hk.vk as WPARAM,
                hk.modifiers as LPARAM,
            );
        }
    }

    pub fn unregister(&mut self) {
        if self.thread_id != 0 {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            self.thread_id = 0;
        }
    }
}

impl Drop for HotkeyThread {
    fn drop(&mut self) {
        self.unregister();
    }
}