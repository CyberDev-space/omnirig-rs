// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! What the program needs from Windows besides its settings window: the
//! hidden window by which a second copy of the program finds the first, as
//! in OmniRig, and the icon in the notification area, which OmniRig has not.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use omnirig::omni;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, IDYES, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
    MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MF_SEPARATOR, MF_STRING, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_USER, WNDCLASSW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::app::{Command, Shared};

/// `Main.pas, initialization`: the window of a Delphi program that OmniRig
/// looks for. With the same names OmniRig and this program find each other,
/// and only one of the two runs.
const CLASS_NAME: PCWSTR = w!("TApplication");
const WINDOW_NAME: PCWSTR = w!("Omni-Rig");
// the message by which a second copy asks the first for its window
const SHOW_WPARAM: usize = 73;
const SHOW_LPARAM: isize = 88;

/// the notification area tells about the mouse
const WM_TRAY: u32 = WM_APP + 1;
/// the state of a rig has changed: the tip of the icon is to be written anew
const WM_REFRESH: u32 = WM_APP + 2;
/// the program ends: the window and its icon go
const WM_STOP: u32 = WM_APP + 3;
const MENU_SETTINGS: usize = 1;
const MENU_EXIT: usize = 2;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// `Main.pas, initialization`: if the program runs already, its window is
/// asked to show itself, and this copy has nothing more to do.
pub fn show_other_instance() -> bool {
    unsafe {
        match FindWindowW(CLASS_NAME, WINDOW_NAME) {
            Ok(window) if !window.is_invalid() => {
                let _ = PostMessageW(Some(window), WM_USER, WPARAM(SHOW_WPARAM), LPARAM(SHOW_LPARAM));
                true
            }
            _ => {
                // by this an installer can tell that OmniRig runs
                let _ = CreateMutexW(None, false, w!("OMNIRIG"));
                false
            }
        }
    }
}

/// The tip of the icon is written anew.
pub fn refresh() {
    let window = WINDOW.load(Ordering::SeqCst);
    if window != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as *mut c_void)), WM_REFRESH, WPARAM(0), LPARAM(0));
        }
    }
}

/// The hidden window and the icon, on a thread of their own.
pub struct Shell {
    thread: JoinHandle<()>,
}

pub fn start(shared: &Arc<Shared>) -> Shell {
    let _ = SHARED.set(shared.clone());
    let (ready, wait) = channel();
    let thread = std::thread::spawn(move || unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        // a window that is never shown
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            WINDOW_NAME,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        );
        match &window {
            Ok(window) => {
                WINDOW.store(window.0 as isize, Ordering::SeqCst);
                TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::SeqCst);
                tray(*window, NIM_ADD);
            }
            Err(error) => {
                if let Some(shared) = SHARED.get() {
                    shared.log(&format!("{{!}}The window of the program: {error}"));
                }
            }
        }
        let _ = ready.send(());
        if window.is_err() {
            return;
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    });
    // a second copy of the program must find the window from now on
    let _ = wait.recv();
    Shell { thread }
}

impl Shell {
    /// Takes the icon away and ends the thread.
    pub fn stop(self) {
        let window = WINDOW.swap(0, Ordering::SeqCst);
        if window != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(window as *mut c_void)), WM_STOP, WPARAM(0), LPARAM(0));
            }
            let _ = self.thread.join();
        }
    }
}

/// What the tip of the icon says: the rigs and how they are.
fn tip() -> String {
    let Some(shared) = SHARED.get() else { return String::new() };
    let mut omni_rig = omni::lock(&shared.omni_rig);
    let mut tip = String::from("Omni-Rig");
    for number in 1..=2 {
        let rig = omni_rig.rig(number);
        if rig.rig_commands().is_some() {
            tip.push_str(&format!("\nRIG {number}, {}: {}", rig.rig_type(), rig.status_str()));
        }
    }
    tip
}

/// Adds, changes or removes the icon in the notification area.
unsafe fn tray(window: HWND, message: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        // the icon of the program is its resource number 1
        let icon = LoadImageW(
            Some(instance.into()),
            PCWSTR(std::ptr::without_provenance(1)),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        // the tip holds 127 characters and the zero after them; it is written
        // here and not in its field, which 32-bit Windows does not align
        let mut text = [0; 128];
        for (to, from) in text.iter_mut().zip(tip().encode_utf16().take(127)) {
            *to = from;
        }
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon.map(|icon| HICON(icon.0)).unwrap_or_default(),
            szTip: text,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(message, &data);
    }
}

/// The menu of the icon: the settings window and the way out.
unsafe fn menu(window: HWND, shared: &Shared) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Settings..."));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Exit"));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // without this the menu stays open when the user clicks elsewhere
        let _ = SetForegroundWindow(window);
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        match chosen.0 as usize {
            MENU_SETTINGS => shared.send(Command::Show),
            MENU_EXIT if may_exit(window, shared) => shared.send(Command::Exit),
            _ => {}
        }
    }
}

/// OmniRig cannot be ended from its window while a program uses it; here
/// the user is asked.
unsafe fn may_exit(window: HWND, shared: &Shared) -> bool {
    let clients = shared.com.clients();
    if clients == 0 {
        return true;
    }
    let who = if clients == 1 { "A program uses".to_string() } else { format!("{clients} programs use") };
    let text = HSTRING::from(format!("{who} Omni-Rig now and will lose the rigs.\n\nExit anyway?"));
    let answer = unsafe { MessageBoxW(Some(window), &text, w!("Omni-Rig"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
    answer == IDYES
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let Some(shared) = SHARED.get() else { return DefWindowProcW(window, message, wparam, lparam) };
        match message {
            // `Main.pas, TMainForm.ApplicationEvents1Message`: another copy of the program asks for the window
            WM_USER if wparam.0 == SHOW_WPARAM && lparam.0 == SHOW_LPARAM => shared.send(Command::Show),
            WM_TRAY => match lparam.0 as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => shared.send(Command::Show),
                WM_RBUTTONUP => menu(window, shared),
                _ => {}
            },
            WM_REFRESH => tray(window, NIM_MODIFY),
            // Windows or another program asks the program to end
            WM_CLOSE => shared.send(Command::Exit),
            WM_STOP => {
                let _ = DestroyWindow(window);
            }
            WM_DESTROY => {
                tray(window, NIM_DELETE);
                PostQuitMessage(0);
            }
            // Explorer has started again and has lost the icon
            _ if message != 0 && message == TASKBAR_CREATED.load(Ordering::SeqCst) => tray(window, NIM_ADD),
            _ => return DefWindowProcW(window, message, wparam, lparam),
        }
        LRESULT(0)
    }
}
