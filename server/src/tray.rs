/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 *
 * Copyright (c) 2026 itzdanti
 */
#![cfg(windows)]

use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MB_ICONERROR, MB_OK,
    MF_SEPARATOR, MF_STRING, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP,
    WNDCLASSW,
};

const TRAY_ICON_ID: u32 = 1;
const TRAY_CALLBACK_MSG: u32 = WM_APP + 1;
const IDM_OPEN_CONFIG: u32 = 1001;
const IDM_EXIT: u32 = 1002;

const NOTIFY_TITLE: &str = "Y.CS запущен!";
const NOTIFY_BODY: &str = "Можно запускать клиент. Y.CS свёрнут в трей для удобства.";

static CONFIG_PATH: OnceLock<PathBuf> = OnceLock::new();
static TASKBAR_CREATED_MESSAGE: AtomicU32 = AtomicU32::new(0);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide(destination: &mut [u16], text: &str) {
    if destination.is_empty() {
        return;
    }
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let count = encoded.len().min(destination.len() - 1);
    destination[..count].copy_from_slice(&encoded[..count]);
    destination[count] = 0;
}

fn build_icon_data(hwnd: HWND, with_balloon: bool) -> NOTIFYICONDATAW {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ICON_ID;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY_CALLBACK_MSG;
    let instance = unsafe { GetModuleHandleW(null()) };
    data.hIcon = unsafe { LoadIconW(instance, IDI_APPLICATION) };
    copy_wide(&mut data.szTip, "Yandex.Code Server - 127.0.0.1:44983");
    if with_balloon {
        data.uFlags |= NIF_INFO;
        copy_wide(&mut data.szInfoTitle, NOTIFY_TITLE);
        copy_wide(&mut data.szInfo, NOTIFY_BODY);
        data.dwInfoFlags = NIIF_INFO;
    }
    data
}

fn add_icon(hwnd: HWND, with_balloon: bool) -> bool {
    let data = build_icon_data(hwnd, with_balloon);
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) } != 0;
    if !added {
        return false;
    }
    if !with_balloon {
        // Re-assert the icon state after an Explorer restart.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
    true
}

fn show_balloon(hwnd: HWND) {
    let data = build_icon_data(hwnd, true);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn remove_icon(hwnd: HWND) {
    let data = build_icon_data(hwnd, false);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn open_config() {
    if let Some(path) = CONFIG_PATH.get() {
        let _ = std::process::Command::new("notepad").arg(path).spawn();
    }
}

fn open_health_page() {
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", "http://127.0.0.1:44983/health"])
        .spawn();
}

fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open_config_label = wide("Открыть config.json");
        let open_health_label = wide("Открыть http://127.0.0.1:44983");
        let exit_label = wide("Выход");
        AppendMenuW(
            menu,
            MF_STRING,
            IDM_OPEN_CONFIG as usize,
            open_config_label.as_ptr(),
        );
        AppendMenuW(menu, MF_STRING, 1003, open_health_label.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, IDM_EXIT as usize, exit_label.as_ptr());

        let mut point = POINT { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        match command as u32 {
            IDM_OPEN_CONFIG => open_config(),
            1003 => open_health_page(),
            IDM_EXIT => {
                remove_icon(hwnd);
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_created = TASKBAR_CREATED_MESSAGE.load(Ordering::Relaxed);
    if taskbar_created != 0 && message == taskbar_created {
        add_icon(hwnd, false);
        return 0;
    }
    match message {
        TRAY_CALLBACK_MSG => {
            let event = lparam as u32;
            if event == WM_RBUTTONUP {
                show_menu(hwnd);
            } else if event == WM_LBUTTONDBLCLK {
                show_balloon(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let command = (wparam & 0xFFFF) as u32;
            match command {
                IDM_OPEN_CONFIG => open_config(),
                1003 => open_health_page(),
                IDM_EXIT => {
                    remove_icon(hwnd);
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

pub fn show_fatal(message: &str) {
    let title = wide("Yandex.Code Server");
    let body = wide(message);
    unsafe {
        MessageBoxW(
            null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn run_tray(config_path: PathBuf) {
    let _ = CONFIG_PATH.set(config_path);
    let class_name = wide("YandexCodeServerTrayWindow");
    let window_title = wide("Yandex.Code Server");

    unsafe {
        let taskbar_message = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED_MESSAGE.store(taskbar_message, Ordering::Relaxed);

        let instance = GetModuleHandleW(null());
        let window_class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, IDI_APPLICATION),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&window_class);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let added = add_icon(hwnd, true);
        if let Some(config_path) = CONFIG_PATH.get() {
            crate::log_line(
                config_path,
                &format!("tray icon added: {added}, notification shown"),
            );
        }

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(not(windows))]
pub fn run_tray(_config_path: PathBuf) {}

#[cfg(not(windows))]
pub fn show_fatal(message: &str) {
    eprintln!("{message}");
}
