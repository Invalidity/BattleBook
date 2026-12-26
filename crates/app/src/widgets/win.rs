//! The Windows calls the widgets need. Everything here reads or moves
//! BattleBook's own windows, except three reads of other windows: which one
//! is in front, which program owns it, and where its client area is. Nothing
//! is sent to the game.
//!
//! Window handles are kept as `isize` so the rest of the overlay stays
//! platform-neutral.

use super::layout::Rect;
use super::settings::Hotkey;
use gpui_kit::Window;
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey, VK_LBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClientRect,
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_MESSAGE,
    HWND_TOPMOST, IsIconic, IsWindow, LWA_ALPHA, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_HOTKEY, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};

fn h(hwnd: isize) -> HWND {
    hwnd as HWND
}

/// The native handle of a GPUI window.
pub fn hwnd_of(window: &Window) -> Result<isize, String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window)
        .map_err(|e| format!("no native window handle: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(w) => Ok(w.hwnd.get()),
        _ => Err("not a Win32 window".into()),
    }
}

/// The top-level window in front, if any.
pub fn foreground() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    Some(if root.is_null() { hwnd } else { root } as isize)
}

/// The file name of the program that owns `hwnd`, like `notepad.exe`.
pub fn program_of(hwnd: isize) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h(hwnd), &mut pid) };
    if pid == 0 {
        return None;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
    };
    unsafe { CloseHandle(process) };
    if ok == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit('\\').next().map(str::to_owned)
}

/// The game window's client area on screen, or `None` once it is closed or
/// minimized.
pub fn client_rect(hwnd: isize) -> Option<Rect> {
    unsafe {
        if IsWindow(h(hwnd)) == 0 || IsIconic(h(hwnd)) != 0 {
            return None;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetClientRect(h(hwnd), &mut r) == 0 {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        ClientToScreen(h(hwnd), &mut origin);
        Some(Rect {
            x: origin.x,
            y: origin.y,
            w: r.right - r.left,
            h: r.bottom - r.top,
        })
    }
}

pub fn window_rect(hwnd: isize) -> Option<Rect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    (unsafe { GetWindowRect(h(hwnd), &mut r) } != 0).then(|| Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    })
}

/// The work area (the screen less the taskbar) of the monitor `hwnd` is
/// on.
pub fn work_area(hwnd: isize) -> Option<Rect> {
    let monitor = unsafe { MonitorFromWindow(h(hwnd), MONITOR_DEFAULTTONEAREST) };
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then(|| {
        let r = info.rcWork;
        Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        }
    })
}

/// Moves one of our widget windows, keeping it on top without focusing it.
pub fn move_to(hwnd: isize, x: i32, y: i32) {
    unsafe {
        SetWindowPos(
            h(hwnd),
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

/// Moves and sizes one of our windows, on top, without focusing it.
pub fn set_bounds(hwnd: isize, r: Rect) {
    unsafe { SetWindowPos(h(hwnd), HWND_TOPMOST, r.x, r.y, r.w, r.h, SWP_NOACTIVATE) };
}

/// Puts one of our windows above the other top-most windows, such as the
/// edit-mode zones.
pub fn raise(hwnd: isize) {
    unsafe {
        SetWindowPos(
            h(hwnd),
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

pub fn show(hwnd: isize, visible: bool) {
    unsafe { ShowWindow(h(hwnd), if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// Hands keyboard focus back to the game after editing.
pub fn focus(hwnd: isize) {
    unsafe { SetForegroundWindow(h(hwnd)) };
}

/// `WS_EX_LAYERED` plus `WS_EX_TRANSPARENT`, the route the overlay test uses
/// for Lock. The other style bits are kept.
pub fn set_click_through(hwnd: isize, on: bool) -> Result<(), String> {
    let bits = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
    unsafe {
        let styles = GetWindowLongPtrW(h(hwnd), GWL_EXSTYLE);
        let styles = if on { styles | bits } else { styles & !bits };
        SetWindowLongPtrW(h(hwnd), GWL_EXSTYLE, styles);
        // A layered window stays invisible until it is given an opacity.
        if on && SetLayeredWindowAttributes(h(hwnd), 0, 255, LWA_ALPHA) == 0 {
            return Err("Windows refused to set a widget's opacity".into());
        }
    }
    Ok(())
}

/// Turns off the drop shadow Windows draws under a widget. GPUI makes its
/// pop-ups as ordinary overlapped windows, which get one, and since a widget
/// is see-through the whole shadow shows as a faint dark box where the
/// widget sits, even when it has nothing to show.
pub fn remove_shadow(hwnd: isize) -> Result<(), String> {
    let policy = DWMNCRP_DISABLED;
    let result = unsafe {
        DwmSetWindowAttribute(
            h(hwnd),
            DWMWA_NCRENDERING_POLICY as u32,
            &policy as *const _ as *const core::ffi::c_void,
            size_of_val(&policy) as u32,
        )
    };
    if result < 0 {
        return Err(format!(
            "Windows refused to turn off a widget's shadow (error 0x{result:08x})"
        ));
    }
    Ok(())
}

/// True while the left mouse button is held, so a widget being dragged
/// isn't snapped mid-drag. Reads the button's state only.
pub fn left_button_down() -> bool {
    (unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } as u16 & 0x8000) != 0
}

/// True while the key with this virtual-key code is held, for hold-to-peek.
/// Reads the key's state only; the game still gets the key.
pub fn key_down(vk: u32) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

static HOTKEY_PRESSES: AtomicU32 = AtomicU32::new(0);
const HOTKEY_ID: i32 = 1;

unsafe extern "system" fn hotkey_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_HOTKEY {
        HOTKEY_PRESSES.fetch_add(1, Ordering::Relaxed);
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// The lock/edit hotkey, through `RegisterHotKey`. It is registered only
/// while the game or a widget is in front, so the key combination stays
/// free for other programs the rest of the time.
pub struct HotkeyListener {
    hwnd: isize,
    key: Hotkey,
    registered: bool,
}

impl HotkeyListener {
    /// Makes a hidden message-only window on this thread to receive
    /// `WM_HOTKEY`. GPUI's message loop dispatches its messages.
    pub fn new(key: Hotkey) -> Result<Self, String> {
        let class: Vec<u16> = "BattleBookOverlayHotkey\0".encode_utf16().collect();
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(hotkey_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            // Fails harmlessly if the class already exists.
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err("couldn't create the hotkey window".into());
            }
            Ok(Self {
                hwnd: hwnd as isize,
                key,
                registered: false,
            })
        }
    }

    /// Registers or releases the hotkey. Fails when another program already
    /// holds the same combination.
    pub fn set_active(&mut self, active: bool) -> Result<(), String> {
        if active == self.registered {
            return Ok(());
        }
        if active {
            let mut mods = MOD_NOREPEAT;
            if self.key.ctrl {
                mods |= MOD_CONTROL;
            }
            if self.key.shift {
                mods |= MOD_SHIFT;
            }
            if self.key.alt {
                mods |= MOD_ALT;
            }
            if unsafe { RegisterHotKey(h(self.hwnd), HOTKEY_ID, mods, self.key.key) } == 0 {
                return Err("another program already uses this hotkey".into());
            }
        } else {
            unsafe { UnregisterHotKey(h(self.hwnd), HOTKEY_ID) };
        }
        self.registered = active;
        Ok(())
    }

    /// How many times the hotkey was pressed since the last call.
    pub fn take_presses(&self) -> u32 {
        HOTKEY_PRESSES.swap(0, Ordering::Relaxed)
    }
}
