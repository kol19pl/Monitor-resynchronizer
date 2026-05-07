use winapi::um::winuser::{SendMessageW, WM_SYSCOMMAND, SC_MONITORPOWER, HWND_BROADCAST};
use std::thread;
use std::time::Duration;

fn main() {
    println!("Starting monitor resync...");
    unsafe {
        // Wyłącz monitor
        SendMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            SC_MONITORPOWER as usize,
            2,
        );
        println!("Sent monitor off message");
        // Czekaj 5 sekund
        thread::sleep(Duration::from_secs(5));
        // Włącz monitor
        SendMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            SC_MONITORPOWER as usize,
            -1,
        );
        println!("Sent monitor on message");
    }
    println!("Done");
}
