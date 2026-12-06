#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod desktop;
mod presenter_menu;
mod settings;

use std::{
    error::Error,
    io::Cursor,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use desktop::{Area, DisplayOption, Layout};
use image::{DynamicImage, ImageFormat, Luma};
use presenter_menu as menu;
use qrcode::{EcLevel, QrCode};
use serde::Serialize;
use serde_json::{json, Value};
use settings::{Settings, DEFAULT_SERVER, FLOORS};
use tauri::{
    image::Image,
    tray::TrayIconBuilder,
    webview::{Color, NewWindowResponse, PageLoadEvent},
    AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

type AppResult<T = ()> = Result<T, Box<dyn Error>>;

const OVERLAY: &str = "overlay";
const SETTINGS_WINDOW: &str = "settings";
const QR_WINDOW: &str = "qr";
const HIDE_GEAR: (f64, f64) = (-1000.0, -1000.0);
const HIDE_TAURI: &str = "delete window.__TAURI__; window.__TAURI_IIFE__ = undefined;";

struct Presenter {
    path: PathBuf,
    settings: Mutex<Settings>,
    ui: Mutex<Ui>,
}

struct Ui {
    layout: Option<Layout>,
    strip_visible: bool,
    gear_near: bool,
    menu_open: bool,
    qr_ready: bool,
}

impl Presenter {
    fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn persist(&self, next: Settings) -> std::io::Result<()> {
        let mut current = self.settings.lock().unwrap();
        next.write(&self.path)?;
        *current = next;
        Ok(())
    }
}

fn report(result: AppResult) {
    if let Err(error) = result {
        eprintln!("Idobata Presenter: {error}");
    }
}

fn local_page(url: &Url, path: &str, dev_url: Option<&Url>) -> bool {
    url.path() == path
        && (matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        ) || dev_url.is_some_and(|dev| dev.origin() == url.origin()))
}

fn floating_window<'a>(
    app: &'a AppHandle,
    label: &'a str,
    url: WebviewUrl,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, label, url)
        .visible(false)
        .transparent(true)
        .background_color(Color(0, 0, 0, 0))
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .disable_drag_drop_handler()
        .on_new_window(|_, _| NewWindowResponse::Deny)
}

fn overlay_target(settings: &Settings) -> Url {
    settings.overlay_url().unwrap_or_else(|| {
        Settings {
            server: DEFAULT_SERVER.into(),
            ..settings.clone()
        }
        .overlay_url()
        .unwrap()
    })
}

fn refresh_overlay(app: &AppHandle, settings: &Settings) -> AppResult {
    let Some(window) = app.get_webview_window(OVERLAY) else {
        return Ok(());
    };
    let target = overlay_target(settings);
    if let Ok(current) = window.url() {
        if current == target {
            window.reload()?;
            return Ok(());
        }
        let without_fragment = |mut url: Url| {
            url.set_fragment(None);
            url
        };
        if without_fragment(current) == without_fragment(target.clone()) {
            // 合言葉だけ変えたときもページを起動し直す。
            let target = serde_json::to_string(target.as_str())?;
            window.eval(format!("location.replace({target}); location.reload();"))?;
            return Ok(());
        }
    }
    window.navigate(target)?;
    Ok(())
}

fn refresh_placement(app: &AppHandle, force_strip: bool) -> AppResult {
    let presenter = app.state::<Presenter>();
    let settings = presenter.settings();
    let layout = Layout::new(&desktop::displays(app), &settings);
    let (previous, strip_visible, qr_ready) = {
        let ui = presenter.ui.lock().unwrap();
        (ui.layout, ui.strip_visible, ui.qr_ready)
    };
    if layout == previous && !force_strip {
        return Ok(());
    }
    if let Some(layout) = layout {
        if strip_visible {
            if let Some(window) = app.get_webview_window(OVERLAY) {
                if force_strip || !window.is_visible()? {
                    show_floating_window(&window, layout.strip, true)?;
                    presenter.ui.lock().unwrap().gear_near = false;
                    move_gear(&window, HIDE_GEAR)?;
                } else if previous.map(|layout| layout.strip) != Some(layout.strip) {
                    desktop::place(&window, layout.strip)?;
                }
            }
        }
        if settings.qr_visible && qr_ready {
            if let Some(window) = app.get_webview_window(QR_WINDOW) {
                if !window.is_visible()? {
                    show_floating_window(&window, layout.qr, false)?;
                } else if previous.map(|layout| layout.qr) != Some(layout.qr) {
                    desktop::place(&window, layout.qr)?;
                }
            }
        }
    }
    presenter.ui.lock().unwrap().layout = layout;
    Ok(())
}

fn show_floating_window(window: &WebviewWindow, area: Area, click_through: bool) -> AppResult {
    desktop::show(window, area, click_through)?;
    #[cfg(windows)]
    report(refresh_z_order(window.app_handle()));
    Ok(())
}

#[cfg(windows)]
fn refresh_z_order(app: &AppHandle) -> AppResult {
    if app.state::<Presenter>().ui.lock().unwrap().menu_open {
        return Ok(());
    }
    // スライドショーが最前面を取り直しても、表示中の窓を背面から順に前へ戻す。
    for label in [OVERLAY, QR_WINDOW, SETTINGS_WINDOW] {
        if let Some(window) = app.get_webview_window(label) {
            if window.is_visible()? && !window.is_minimized()? {
                desktop::raise_above_overlay(&window)?;
            }
        }
    }
    Ok(())
}

fn move_gear(window: &WebviewWindow, (x, y): (f64, f64)) -> tauri::Result<()> {
    window.eval(format!(
        "window.dispatchEvent(new MouseEvent('mousemove', {{ clientX: {x}, clientY: {y}, bubbles: true }}));"
    ))
}

fn poll_gear(app: &AppHandle) -> AppResult {
    let presenter = app.state::<Presenter>();
    let (layout, was_near) = {
        let ui = presenter.ui.lock().unwrap();
        if !ui.strip_visible || ui.menu_open {
            return Ok(());
        }
        (ui.layout, ui.gear_near)
    };
    let Some(window) = app.get_webview_window(OVERLAY) else {
        return Ok(());
    };
    let position = layout
        .and_then(|layout| desktop::gear_position(&window, layout))
        .filter(|_| {
            window.url().is_ok_and(|url| {
                matches!(
                    url.origin().ascii_serialization().as_str(),
                    DEFAULT_SERVER | "http://localhost:5173"
                )
            })
        });
    let is_near = position.is_some();
    if was_near != is_near {
        desktop::set_ignore_cursor_events(&window, !is_near)?;
        presenter.ui.lock().unwrap().gear_near = is_near;
    }
    if is_near || was_near {
        move_gear(&window, position.unwrap_or(HIDE_GEAR))?;
    }
    Ok(())
}

fn start_polling(app: AppHandle) {
    thread::spawn(move || {
        let pending = Arc::new(AtomicBool::new(false));
        let mut last_placement = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(100));
            if pending.swap(true, Ordering::Relaxed) {
                continue;
            }
            let refresh = last_placement.elapsed() >= Duration::from_secs(2);
            if refresh {
                last_placement = Instant::now();
            }
            let pending = pending.clone();
            let handle = app.clone();
            if app
                .run_on_main_thread(move || {
                    if refresh {
                        report(refresh_placement(&handle, false));
                        #[cfg(windows)]
                        report(refresh_z_order(&handle));
                    }
                    report(poll_gear(&handle));
                    pending.store(false, Ordering::Relaxed);
                })
                .is_err()
            {
                break;
            }
        }
    });
}

fn open_settings(app: &AppHandle) -> AppResult {
    let dev_url = app.config().build.dev_url.clone();
    let window = match app.get_webview_window(SETTINGS_WINDOW) {
        Some(window) => window,
        None => WebviewWindowBuilder::new(
            app,
            SETTINGS_WINDOW,
            WebviewUrl::App("settings.html".into()),
        )
        .title("井戸端会議 overlay の設定")
        .inner_size(460.0, 692.0)
        .resizable(false)
        .center()
        .on_navigation(move |url| local_page(url, "/settings.html", dev_url.as_ref()))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?,
    };
    window.show()?;
    desktop::raise_above_overlay(&window)?;
    window.set_focus()?;
    Ok(())
}

fn qr_image(settings: &Settings) -> AppResult<String> {
    let code = QrCode::with_error_correction_level(settings.qr_url().as_bytes(), EcLevel::M)?;
    let width = settings.qr_dimensions().image_width;
    let image = code
        .render::<Luma<u8>>()
        .min_dimensions(width, width)
        .build();
    let mut png = Cursor::new(Vec::new());
    DynamicImage::ImageLuma8(image).write_to(&mut png, ImageFormat::Png)?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png.into_inner())
    ))
}

fn render_qr(window: &WebviewWindow, settings: &Settings) -> AppResult {
    let (image, error) = if settings.key.is_empty() {
        (None, false)
    } else {
        match qr_image(settings) {
            Ok(image) => (Some(image), false),
            Err(_) => (None, true),
        }
    };
    let data = json!({ "size": settings.qr_size, "image": image, "error": error });
    window.eval(format!("window.renderQr({data});"))?;
    Ok(())
}

fn sync_qr(app: &AppHandle) -> AppResult {
    let presenter = app.state::<Presenter>();
    let settings = presenter.settings();
    let window = app.get_webview_window(QR_WINDOW);
    if !settings.qr_visible {
        if let Some(window) = window {
            desktop::hide(&window)?;
        }
        return Ok(());
    }

    if let Some(window) = window {
        let (ready, layout) = {
            let ui = presenter.ui.lock().unwrap();
            (ui.qr_ready, ui.layout)
        };
        if ready {
            render_qr(&window, &settings)?;
            if let Some(layout) = layout {
                if !window.is_visible()? {
                    show_floating_window(&window, layout.qr, false)?;
                }
            }
        }
    } else {
        let size = settings.qr_dimensions();
        let dev_url = app.config().build.dev_url.clone();
        floating_window(app, QR_WINDOW, WebviewUrl::App("qr.html".into()))
            .title("井戸端会議に参加")
            .inner_size(size.width, size.height)
            .initialization_script(HIDE_TAURI)
            .on_navigation(move |url| local_page(url, "/qr.html", dev_url.as_ref()))
            .on_page_load(|window, payload| {
                if payload.event() != PageLoadEvent::Finished {
                    return;
                }
                let app = window.app_handle().clone();
                let handle = app.clone();
                if let Err(error) = app.run_on_main_thread(move || {
                    handle.state::<Presenter>().ui.lock().unwrap().qr_ready = true;
                    report(sync_qr(&handle));
                }) {
                    eprintln!("QRコードを表示できませんでした: {error}");
                }
            })
            .build()?;
    }
    Ok(())
}

fn current_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let presenter = app.state::<Presenter>();
    let visible = presenter.ui.lock().unwrap().strip_visible;
    menu::build(app, &presenter.settings(), visible)
}

fn update_menu(app: &AppHandle) -> AppResult {
    if let Some(tray) = app.tray_by_id(menu::TRAY) {
        tray.set_menu(Some(current_menu(app)?))?;
    }
    Ok(())
}

fn apply_settings(app: &AppHandle, settings: &Settings) {
    report(refresh_overlay(app, settings));
    report(refresh_placement(app, false));
    report(sync_qr(app));
    report(update_menu(app));
}

fn toggle_strip(app: &AppHandle) -> AppResult {
    let presenter = app.state::<Presenter>();
    let show = !presenter.ui.lock().unwrap().strip_visible;
    presenter.ui.lock().unwrap().strip_visible = show;
    let result = if show {
        refresh_placement(app, true)
    } else if let Some(window) = app.get_webview_window(OVERLAY) {
        presenter.ui.lock().unwrap().gear_near = false;
        move_gear(&window, HIDE_GEAR).ok();
        desktop::hide(&window).map_err(Into::into)
    } else {
        Ok(())
    };
    if result.is_err() {
        presenter.ui.lock().unwrap().strip_visible = !show;
    }
    result?;
    update_menu(app)
}

fn menu_action(app: &AppHandle, action: &str) -> AppResult {
    let presenter = app.state::<Presenter>();
    let mut next = presenter.settings();
    match action {
        menu::STRIP => return toggle_strip(app),
        menu::SETTINGS => return open_settings(app),
        menu::QUIT => {
            app.exit(0);
            return Ok(());
        }
        menu::RELOAD => {
            if let Some(window) = app.get_webview_window(OVERLAY) {
                window.reload()?;
            }
            return Ok(());
        }
        menu::QR => next.qr_visible = !next.qr_visible,
        menu::AVOID_BARS => next.avoid_bars = !next.avoid_bars,
        _ => match action.split_once(':') {
            Some(("size", size)) => next.qr_size = size.into(),
            Some(("position", position)) => next.qr_pos = position.into(),
            Some(("floor", floor)) => next.floor = floor.into(),
            _ => return Ok(()),
        },
    }

    if let Err(error) = presenter.persist(next.clone()) {
        // 保存に失敗したときはチェックを元に戻す。
        report(update_menu(app));
        return Err(error.into());
    }
    if action.starts_with("floor:") {
        report(refresh_overlay(app, &next));
    }
    report(refresh_placement(app, false));
    if action == menu::QR || action.starts_with("size:") {
        report(sync_qr(app));
    }
    update_menu(app)
}

async fn on_main<T: Send + 'static>(
    app: AppHandle,
    action: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.try_send(action(&handle));
    })
    .map_err(|error| error.to_string())?;
    rx.recv()
        .await
        .ok_or_else(|| "ウィンドウを操作できませんでした".to_owned())?
}

#[derive(Serialize)]
struct SettingsForm {
    settings: Settings,
    floors: [(&'static str, &'static str); 5],
    displays: Vec<DisplayOption>,
}

#[tauri::command]
async fn get_settings(app: AppHandle) -> Result<SettingsForm, String> {
    on_main(app, |app| {
        let displays = desktop::displays(app)
            .iter()
            .enumerate()
            .map(|(index, display)| display.option(index))
            .collect();
        Ok(SettingsForm {
            settings: app.state::<Presenter>().settings(),
            floors: FLOORS,
            displays,
        })
    })
    .await
}

#[tauri::command]
async fn save_settings(app: AppHandle, next: Value) -> Result<(), String> {
    on_main(app, move |app| {
        let presenter = app.state::<Presenter>();
        let mut next = Settings::from_input(&next);
        next.qr_visible = presenter.settings().qr_visible;
        presenter
            .persist(next.clone())
            .map_err(|error| format!("設定を保存できませんでした: {error}"))?;
        apply_settings(app, &next);
        if let Some(window) = app.get_webview_window(SETTINGS_WINDOW) {
            report(window.close().map_err(Into::into));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
async fn open_overlay_menu(window: WebviewWindow) -> Result<(), String> {
    on_main(window.app_handle().clone(), move |app| {
        let presenter = app.state::<Presenter>();
        {
            let mut ui = presenter.ui.lock().unwrap();
            if !ui.strip_visible || ui.menu_open || !ui.gear_near {
                return Ok(());
            }
            ui.menu_open = true;
            ui.gear_near = false;
        }
        let result: AppResult<Option<String>> = (|| {
            let menu = current_menu(app)?;
            desktop::set_ignore_cursor_events(&window, true)?;
            move_gear(&window, HIDE_GEAR)?;
            desktop::lower_for_menu(&window, true)?;
            #[cfg(windows)]
            let shown = menu::popup_without_activation(&window, &menu);
            #[cfg(not(windows))]
            let shown = window.popup_menu(&menu).map(|()| None);
            desktop::lower_for_menu(&window, false)?;
            Ok(shown?)
        })();
        presenter.ui.lock().unwrap().menu_open = false;
        #[cfg(windows)]
        report(refresh_z_order(app));
        match result {
            Ok(Some(action)) => menu_action(app, &action),
            Ok(None) => Ok(()),
            #[cfg(windows)]
            Err(error) => Err(error),
            #[cfg(not(windows))]
            Err(_) => open_settings(app),
        }
        .map_err(|error| error.to_string())
    })
    .await
}

fn register_shortcuts(app: &AppHandle) {
    let command = if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::CONTROL
    };
    for (modifier, code, action) in [
        (Modifiers::ALT, Code::KeyB, menu::STRIP),
        (Modifiers::ALT, Code::KeyQ, menu::QR),
        (Modifiers::SHIFT, Code::KeyO, menu::SETTINGS),
        (Modifiers::SHIFT, Code::KeyQ, menu::QUIT),
    ] {
        let shortcut = Shortcut::new(Some(command | modifier), code);
        if let Err(error) = app
            .global_shortcut()
            .on_shortcut(shortcut, move |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    let handle = app.clone();
                    report(
                        app.run_on_main_thread(move || report(menu_action(&handle, action)))
                            .map_err(Into::into),
                    );
                }
            })
        {
            eprintln!("ショートカット {shortcut} を登録できませんでした: {error}");
        }
    }
}

fn setup(app: &mut tauri::App) -> AppResult {
    #[cfg(target_os = "macos")]
    app.handle()
        .set_activation_policy(tauri::ActivationPolicy::Accessory)?;

    let handle = app.handle();
    let path = app.path().app_config_dir()?.join("settings.json");
    let settings = Settings::load(&path);
    app.manage(Presenter {
        path,
        settings: Mutex::new(settings.clone()),
        ui: Mutex::new(Ui {
            layout: None,
            strip_visible: true,
            gear_near: false,
            menu_open: false,
            qr_ready: false,
        }),
    });

    floating_window(
        handle,
        OVERLAY,
        WebviewUrl::External(overlay_target(&settings)),
    )
    .initialization_script(include_str!("overlay-init.js"))
    .on_navigation(|url| matches!(url.scheme(), "http" | "https"))
    .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
    .build()?;

    TrayIconBuilder::with_id(menu::TRAY)
        .icon_templated(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
        .tooltip("井戸端会議 overlay")
        .menu(&current_menu(handle)?)
        .build(handle)?;

    register_shortcuts(handle);
    refresh_placement(handle, true)?;
    sync_qr(handle)?;
    if settings.key.is_empty() {
        open_settings(handle)?;
    }
    start_polling(handle.clone());
    Ok(())
}

fn main() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            open_overlay_menu
        ])
        .on_menu_event(|app, event| report(menu_action(app, event.id().as_ref())))
        .setup(setup)
        .build(tauri::generate_context!())
        .expect("Idobata Presenter を起動できませんでした")
        .run(|_, event| {
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_png_with_a_white_margin_for_each_qr_size() {
        for size in settings::QR_SIZES {
            let settings = Settings {
                key: "井戸端 2026".into(),
                qr_size: size.id.into(),
                ..Settings::default()
            };
            let data_url = qr_image(&settings).unwrap();
            let bytes = STANDARD
                .decode(data_url.strip_prefix("data:image/png;base64,").unwrap())
                .unwrap();
            let png = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
                .unwrap()
                .into_luma8();
            assert_eq!(png.width(), png.height());
            assert!(png.width() >= size.image_width);
            assert_eq!(png.get_pixel(0, 0), &Luma([255]));
            assert!(png.pixels().any(|pixel| *pixel == Luma([0])));
        }
    }
}
