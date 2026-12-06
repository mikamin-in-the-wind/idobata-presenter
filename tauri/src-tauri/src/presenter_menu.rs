use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle,
};

use crate::settings::{Settings, FLOORS, QR_POSITIONS, QR_SIZES};

pub const TRAY: &str = "presenter";
pub const STRIP: &str = "toggle-strip";
pub const QR: &str = "toggle-qr";
pub const SETTINGS: &str = "open-settings";
pub const QUIT: &str = "quit";
pub const AVOID_BARS: &str = "avoid-bars";
pub const RELOAD: &str = "reload";

pub fn build(
    app: &AppHandle,
    settings: &Settings,
    strip_visible: bool,
) -> tauri::Result<Menu<tauri::Wry>> {
    let status = MenuItem::new(
        app,
        if settings.key.is_empty() {
            "合言葉: 未設定"
        } else {
            "合言葉: 設定済み"
        },
        false,
        None::<&str>,
    )?;
    let strip = MenuItem::with_id(
        app,
        STRIP,
        if strip_visible {
            "帯を隠す"
        } else {
            "帯を表示する"
        },
        true,
        Some("CmdOrCtrl+Alt+B"),
    )?;
    let qr = MenuItem::with_id(
        app,
        QR,
        if settings.qr_visible {
            "QRコードを隠す"
        } else {
            "QRコードを表示"
        },
        true,
        Some("CmdOrCtrl+Alt+Q"),
    )?;
    let qr_size = choices(
        app,
        "QRの大きさ",
        "size",
        &settings.qr_size,
        QR_SIZES.iter().map(|size| (size.id, size.label)),
    )?;
    let qr_pos = choices(app, "QRの位置", "position", &settings.qr_pos, QR_POSITIONS)?;
    let avoid_bars = CheckMenuItem::with_id(
        app,
        AVOID_BARS,
        "Dock・タスクバーを避ける",
        true,
        settings.avoid_bars,
        None::<&str>,
    )?;
    let open_settings = MenuItem::with_id(app, SETTINGS, "設定…", true, Some("CmdOrCtrl+Shift+O"))?;
    let floors = choices(app, "床", "floor", &settings.floor, FLOORS)?;
    let reload = MenuItem::with_id(app, RELOAD, "再読み込み", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT, "終了", true, Some("CmdOrCtrl+Shift+Q"))?;

    Menu::with_items(
        app,
        &[
            &status,
            &strip,
            &qr,
            &qr_size,
            &qr_pos,
            &avoid_bars,
            &open_settings,
            &floors,
            &reload,
            &separator,
            &quit,
        ],
    )
}

fn choices<'a>(
    app: &AppHandle,
    title: &str,
    prefix: &str,
    selected: &str,
    options: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> tauri::Result<Submenu<tauri::Wry>> {
    let menu = Submenu::new(app, title, true)?;
    // 選択中の項目だけにチェックを付ける。
    for (id, label) in options {
        let item = CheckMenuItem::with_id(
            app,
            format!("{prefix}:{id}"),
            label,
            true,
            selected == id,
            None::<&str>,
        )?;
        menu.append(&item)?;
    }
    Ok(menu)
}

#[cfg(windows)]
pub fn popup_without_activation(
    window: &tauri::WebviewWindow,
    menu: &Menu<tauri::Wry>,
) -> tauri::Result<Option<String>> {
    use std::{io, ptr};
    use tauri::menu::ContextMenu;
    use windows_sys::Win32::{
        Foundation::POINT,
        UI::WindowsAndMessaging::{
            GetCursorPos, TrackPopupMenu, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
            TPM_RIGHTALIGN,
        },
    };

    let hwnd = window.hwnd()?.0;
    let native = menu.hpopupmenu()? as _;
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    // Tauri のポップアップは親窓をアクティブにするため、ここでは選択結果だけを受け取る。
    let command = unsafe {
        TrackPopupMenu(
            native,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTALIGN | TPM_BOTTOMALIGN,
            cursor.x,
            cursor.y,
            0,
            hwnd,
            ptr::null(),
        )
    };
    if command == 0 {
        return Ok(None);
    }
    popup_action(native, menu.items()?, command as u32)
}

#[cfg(windows)]
fn popup_action(
    native: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
    items: Vec<tauri::menu::MenuItemKind<tauri::Wry>>,
    command: u32,
) -> tauri::Result<Option<String>> {
    use tauri::menu::MenuItemKind;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenuItemID, GetSubMenu};

    // Win32 のコマンド番号を、同じ順序で構築した Tauri のメニュー項目に対応させる。
    for (index, item) in items.into_iter().enumerate() {
        let index = index as i32;
        if let MenuItemKind::Submenu(submenu) = item {
            let native = unsafe { GetSubMenu(native, index) };
            if let Some(action) = popup_action(native, submenu.items()?, command)? {
                return Ok(Some(action));
            }
        } else if unsafe { GetMenuItemID(native, index) } == command {
            return Ok(Some(item.id().as_ref().to_owned()));
        }
    }
    Ok(None)
}
