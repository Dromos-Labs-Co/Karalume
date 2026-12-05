//! Detects when another app (usually a game) has taken over the mouse.
//!
//! Games hide the cursor and/or lock it inside their window while you play,
//! and release it when you pause or open a menu. While the mouse is taken,
//! Karalume lets clicks and hover pass straight through its window so it
//! never steals input or focus from the game.

#[cfg(windows)]
pub fn mouse_captured() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        CURSOR_SHOWING, CURSORINFO, GetClipCursor, GetCursorInfo, GetSystemMetrics, SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    unsafe {
        // Cursor locked inside a smaller area than the whole desktop.
        let mut clip = RECT::default();
        if GetClipCursor(&mut clip).is_ok() {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let whole = clip.left <= x && clip.top <= y && clip.right >= x + w && clip.bottom >= y + h;
            if !whole {
                return true;
            }
        }

        // Hidden cursor (raw mouse input, crosshair) only counts while a
        // fullscreen app is in front: Windows also hides the cursor while you
        // type or when no mouse is connected, and that must not lock the widget.
        let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        let hidden = GetCursorInfo(&mut info).is_ok() && info.flags.0 & CURSOR_SHOWING.0 == 0;
        hidden && fullscreen_app_in_front()
    }
}

/// True when the foreground window belongs to another app and covers its
/// whole monitor (a game in fullscreen or borderless-fullscreen).
#[cfg(windows)]
unsafe fn fullscreen_app_in_front() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
        IsZoomed, WS_CAPTION,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return false;
        }
        // The desktop and taskbar also span the screen.
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        // A maximized window with a title bar (browser, editor) isn't a game.
        if IsZoomed(hwnd).as_bool() || (GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0) == WS_CAPTION.0 {
            return false;
        }
        let mut win = RECT::default();
        if GetWindowRect(hwnd, &mut win).is_err() {
            return false;
        }
        let mut mon = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mon).as_bool() {
            return false;
        }
        let m = mon.rcMonitor;
        win.left <= m.left && win.top <= m.top && win.right >= m.right && win.bottom >= m.bottom
    }
}

#[cfg(not(windows))]
pub fn mouse_captured() -> bool {
    false
}
