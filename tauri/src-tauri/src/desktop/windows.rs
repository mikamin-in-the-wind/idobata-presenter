use std::{io, ptr};

use tauri::Manager;
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError, HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowLongW, SetWindowLongW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST,
            HWND_TOP, HWND_TOPMOST, MA_NOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WM_MOUSEACTIVATE, WM_NCDESTROY,
            WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT,
        },
    },
};

use super::{cursor_position, gear_in_strip, platform::rect, Area, Layout, WebviewWindow};

pub fn gear_position(window: &WebviewWindow, _: Layout) -> Option<(f64, f64)> {
    // カーソルとクライアント領域は物理ピクセル。原点を引いてから CSS ピクセルへ戻す。
    let cursor = cursor_position(window.app_handle())?;
    let client = rect(&window.inner_position().ok()?, &window.inner_size().ok()?);
    gear_in_strip(cursor, client, window.scale_factor().ok()?)
}

pub fn place(window: &WebviewWindow, area: Area) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0;
    let x = area.x.round() as i32;
    let y = area.y.round() as i32;
    let width = area.width.round() as i32;
    let height = area.height.round() as i32;
    let place = || -> tauri::Result<()> {
        if unsafe {
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    };
    place()?;
    // DPI の異なる画面へ移動すると、Tao が WM_DPICHANGED で矩形を調整することがある。
    let position = window.outer_position()?;
    let size = window.outer_size()?;
    if (
        position.x,
        position.y,
        size.width as i32,
        size.height as i32,
    ) != (x, y, width, height)
    {
        place()?;
    }
    Ok(())
}

pub fn show(window: &WebviewWindow, area: Area, click_through: bool) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0;
    if unsafe { SetWindowSubclass(hwnd, Some(floating_window_proc), 0, 0) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    set_ignore_cursor_events(window, click_through)?;
    place(window, area)?;
    set_z_order(hwnd, HWND_TOPMOST, SWP_SHOWWINDOW)
}

pub fn hide(window: &WebviewWindow) -> tauri::Result<()> {
    unsafe { ShowWindow(window.hwnd()?.0, SW_HIDE) };
    Ok(())
}

pub fn set_ignore_cursor_events(window: &WebviewWindow, ignore: bool) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0;
    // Tao のスタイル全体の更新を避け、ツールウィンドウと表示状態を保つ。
    let old_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let pass_through = WS_EX_LAYERED | WS_EX_TRANSPARENT;
    let mut style = (old_style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
    if ignore {
        style |= pass_through;
    } else {
        style &= !pass_through;
    }
    if old_style != style {
        unsafe {
            SetLastError(0);
            if SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32) == 0 && GetLastError() != 0 {
                return Err(io::Error::last_os_error().into());
            }
            if SetWindowPos(
                hwnd,
                ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
            ) == 0
            {
                return Err(io::Error::last_os_error().into());
            }
        }
    }
    Ok(())
}

unsafe extern "system" fn floating_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    _: usize,
) -> LRESULT {
    // 歯車へのクリックを WebView に届けながら、スライド側のフォーカスを保つ。
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(floating_window_proc), subclass);
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

fn set_z_order(hwnd: HWND, after: HWND, flags: u32) -> tauri::Result<()> {
    if unsafe {
        SetWindowPos(
            hwnd,
            after,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | flags,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

pub fn lower_for_menu(window: &WebviewWindow, lower: bool) -> tauri::Result<()> {
    set_z_order(
        window.hwnd()?.0,
        if lower { HWND_NOTOPMOST } else { HWND_TOPMOST },
        0,
    )
}

pub fn raise_above_overlay(window: &WebviewWindow) -> tauri::Result<()> {
    let hwnd = window.hwnd()?.0;
    let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    // 最前面属性を持つ窓は HWND_TOP で最前面グループの先頭に戻す。
    let after = if style & WS_EX_TOPMOST != 0 {
        HWND_TOP
    } else {
        HWND_TOPMOST
    };
    set_z_order(hwnd, after, 0)
}
