//! Hunter mode: identify the program behind whatever window the user clicks next.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, POINT};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetCursorPos, GetWindowThreadProcessId, WindowFromPoint, GA_ROOT,
};

fn down(vk: i32) -> bool {
    // SAFETY: reads global key state; no pointers.
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

/// Full image path of a process id.
pub fn process_image(pid: u32) -> Option<PathBuf> {
    // SAFETY: the handle is checked and closed; the buffer outlives the call.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

/// Wait for the next left click on a window that is not Raze's own, and return the clicked
/// program's executable. `None` on timeout or Escape.
pub fn pick_window(timeout: Duration) -> Option<PathBuf> {
    let started = Instant::now();
    // SAFETY: plain query.
    let me = unsafe { GetCurrentProcessId() };
    // The click that started hunting may still be held down.
    while down(VK_LBUTTON.0 as i32) && started.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(15));
    }
    while started.elapsed() < timeout {
        if down(VK_ESCAPE.0 as i32) {
            return None;
        }
        if down(VK_LBUTTON.0 as i32) {
            let mut pt = POINT::default();
            // SAFETY: valid out-pointers; window handle used only for queries.
            let pid = unsafe {
                if GetCursorPos(&mut pt).is_err() {
                    continue;
                }
                let hwnd = WindowFromPoint(pt);
                let root = GetAncestor(hwnd, GA_ROOT);
                let mut pid = 0u32;
                GetWindowThreadProcessId(
                    if root.0.is_null() { hwnd } else { root },
                    Some(&mut pid),
                );
                pid
            };
            while down(VK_LBUTTON.0 as i32) {
                std::thread::sleep(Duration::from_millis(15));
            }
            if pid != 0 && pid != me {
                return process_image(pid);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    None
}
