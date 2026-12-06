use serde::Serialize;
#[cfg(not(windows))]
use tauri::Manager;
use tauri::{AppHandle, WebviewWindow};

use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    fn bottom(self) -> f64 {
        self.y + self.height
    }

    fn right(self) -> f64 {
        self.x + self.width
    }
}

#[derive(PartialEq)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub bounds: Area,
    pub work_area: Area,
    pub primary: bool,
    pub scale: f64,
}

#[derive(Serialize)]
pub struct DisplayOption {
    id: String,
    name: String,
    label: String,
}

impl Display {
    pub fn option(&self, index: usize) -> DisplayOption {
        DisplayOption {
            id: self.id.clone(),
            name: self.name.clone(),
            label: format!(
                "{}: {} ({:.0}×{:.0})",
                index + 1,
                self.name,
                self.bounds.width / self.scale,
                self.bounds.height / self.scale
            ),
        }
    }
}

fn pick_display<'a>(displays: &'a [Display], preferred: &str) -> Option<&'a Display> {
    let chosen = (preferred != "auto")
        .then(|| {
            displays
                .iter()
                .find(|display| display.id == preferred || display.name == preferred)
        })
        .flatten();
    chosen
        .or_else(|| displays.iter().find(|display| !display.primary))
        .or_else(|| displays.first())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub strip: Area,
    pub qr: Area,
    pub scale: f64,
}

impl Layout {
    pub fn new(displays: &[Display], settings: &Settings) -> Option<Self> {
        let display = pick_display(displays, &settings.display)?;
        let area = if settings.avoid_bars {
            display.work_area
        } else {
            display.bounds
        };
        let scale = display.scale;
        let strip_height = f64::from(settings.height) * scale;
        let strip = Area {
            x: area.x,
            y: area.bottom() - strip_height,
            width: area.width,
            height: strip_height,
        };

        let work = display.work_area;
        let size = settings.qr_dimensions();
        let margin = 24.0 * scale;
        let width = size.width * scale;
        let height = size.height * scale;
        let top = work.y + margin;
        let qr = Area {
            x: if settings.qr_pos.ends_with('l') {
                work.x + margin
            } else {
                work.right() - width - margin
            },
            y: if settings.qr_pos.starts_with('b') {
                top.max(work.bottom().min(strip.y) - height - margin)
            } else {
                top
            },
            width,
            height,
        };
        Some(Self { strip, qr, scale })
    }
}

#[cfg(not(windows))]
pub fn gear_position(window: &WebviewWindow, layout: Layout) -> Option<(f64, f64)> {
    let cursor = cursor_position(window.app_handle())?;
    gear_in_strip(cursor, layout.strip, layout.scale)
}

fn gear_in_strip((x, y): (f64, f64), strip: Area, scale: f64) -> Option<(f64, f64)> {
    let x = (x - strip.x) / scale;
    let y = (y - strip.y) / scale;
    let from_right = strip.width / scale - x;
    let from_bottom = strip.height / scale - y;
    (x >= 0.0
        && y >= 0.0
        && (0.0..=70.0).contains(&from_right)
        && (0.0..=70.0).contains(&from_bottom))
    .then_some((x, y))
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{
        NSEvent, NSPopUpMenuWindowLevel, NSScreen, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior,
    };
    use objc2_foundation::{ns_string, NSNumber, NSPoint, NSRect, NSSize};

    impl From<NSRect> for Area {
        fn from(rect: NSRect) -> Self {
            Self {
                x: rect.origin.x,
                y: -(rect.origin.y + rect.size.height),
                width: rect.size.width,
                height: rect.size.height,
            }
        }
    }

    pub fn displays(_: &AppHandle) -> Vec<Display> {
        let mtm = MainThreadMarker::new().expect("画面情報はメインスレッドで読みます");
        let screens = NSScreen::screens(mtm);
        screens
            .iter()
            .enumerate()
            .map(|(index, screen)| {
                let bounds = Area::from(screen.frame());
                let visible = Area::from(screen.visibleFrame());
                let work_area = if visible.width > 0.0 && visible.height > 0.0 {
                    visible
                } else {
                    bounds
                };
                let name = screen.localizedName().to_string();
                let id = screen
                    .deviceDescription()
                    .objectForKey(ns_string!("NSScreenNumber"))
                    .and_then(|value| value.downcast::<NSNumber>().ok())
                    .map_or_else(|| name.clone(), |value| value.as_u32().to_string());
                // AppKit の先頭が主画面。座標はすべてポイント。
                Display {
                    id,
                    name,
                    bounds,
                    work_area,
                    primary: index == 0,
                    scale: 1.0,
                }
            })
            .collect()
    }

    fn native_window(window: &WebviewWindow) -> tauri::Result<Retained<NSWindow>> {
        assert!(
            MainThreadMarker::new().is_some(),
            "ウィンドウはメインスレッドで操作します"
        );
        // Tauri が所有する NSWindow をここで保持する。
        Ok(
            unsafe { Retained::retain(window.ns_window()?.cast::<NSWindow>()) }
                .expect("NSWindow がありません"),
        )
    }

    pub fn place(window: &WebviewWindow, area: Area) -> tauri::Result<()> {
        let rect = NSRect::new(
            NSPoint::new(area.x, -area.bottom()),
            NSSize::new(area.width, area.height),
        );
        native_window(window)?.setFrame_display(rect, false);
        Ok(())
    }

    pub fn show(window: &WebviewWindow, area: Area, click_through: bool) -> tauri::Result<()> {
        let native = native_window(window)?;
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        native.setLevel(NSScreenSaverWindowLevel);
        native.setMovable(false);
        native.setHidesOnDeactivate(false);
        native.setIgnoresMouseEvents(click_through);
        place(window, area)?;
        // スライドからフォーカスを奪わずに前へ出す。
        native.orderFrontRegardless();
        Ok(())
    }

    /// 歯車のメニュー（ポップアップ階層）が帯の裏に隠れないよう、出している間だけ帯を少し下げる。
    pub fn lower_for_menu(window: &WebviewWindow, lower: bool) -> tauri::Result<()> {
        let level = if lower {
            NSPopUpMenuWindowLevel - 1
        } else {
            NSScreenSaverWindowLevel
        };
        native_window(window)?.setLevel(level);
        Ok(())
    }

    /// 設定画面など、操作する窓を帯（スクリーンセーバー階層）より手前に出す。
    pub fn raise_above_overlay(window: &WebviewWindow) -> tauri::Result<()> {
        let native = native_window(window)?;
        native.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        native.setLevel(NSScreenSaverWindowLevel + 1);
        native.orderFrontRegardless();
        Ok(())
    }

    pub fn cursor_position(_: &AppHandle) -> Option<(f64, f64)> {
        let point = NSEvent::mouseLocation();
        Some((point.x, -point.y))
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::*;
    use tauri::{PhysicalPosition, PhysicalSize};

    pub fn displays(app: &AppHandle) -> Vec<Display> {
        // モニターの原点と作業領域は仮想デスクトップ上の物理ピクセル。
        let primary = app.primary_monitor().ok().flatten();
        app.available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|monitor| {
                let bounds = rect(monitor.position(), monitor.size());
                let work = monitor.work_area();
                let work_area = if work.size.width > 0 && work.size.height > 0 {
                    rect(&work.position, &work.size)
                } else {
                    bounds
                };
                Display {
                    id: format!("{},{}", bounds.x, bounds.y),
                    name: monitor
                        .name()
                        .cloned()
                        .unwrap_or_else(|| "ディスプレイ".into()),
                    bounds,
                    work_area,
                    primary: primary
                        .as_ref()
                        .is_some_and(|primary| primary.position() == monitor.position()),
                    scale: monitor.scale_factor(),
                }
            })
            .collect()
    }

    pub(super) fn rect(position: &PhysicalPosition<i32>, size: &PhysicalSize<u32>) -> Area {
        Area {
            x: position.x.into(),
            y: position.y.into(),
            width: size.width.into(),
            height: size.height.into(),
        }
    }

    #[cfg(not(windows))]
    pub fn place(window: &WebviewWindow, area: Area) -> tauri::Result<()> {
        window.set_position(PhysicalPosition::new(
            area.x.round() as i32,
            area.y.round() as i32,
        ))?;
        window.set_size(PhysicalSize::new(
            area.width.round() as u32,
            area.height.round() as u32,
        ))
    }

    #[cfg(not(windows))]
    pub fn show(window: &WebviewWindow, area: Area, click_through: bool) -> tauri::Result<()> {
        window.set_always_on_top(true)?;
        window.set_visible_on_all_workspaces(true)?;
        window.set_ignore_cursor_events(click_through)?;
        place(window, area)?;
        window.show()
    }

    #[cfg(not(windows))]
    pub fn raise_above_overlay(window: &WebviewWindow) -> tauri::Result<()> {
        window.set_always_on_top(true)
    }

    #[cfg(not(windows))]
    pub fn lower_for_menu(_: &WebviewWindow, _: bool) -> tauri::Result<()> {
        Ok(())
    }

    pub fn cursor_position(app: &AppHandle) -> Option<(f64, f64)> {
        app.cursor_position().ok().map(|point| (point.x, point.y))
    }
}

use platform::cursor_position;
pub use platform::displays;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    gear_position, hide, lower_for_menu, place, raise_above_overlay, set_ignore_cursor_events, show,
};

#[cfg(not(windows))]
pub use platform::{lower_for_menu, place, raise_above_overlay, show};

#[cfg(not(windows))]
pub fn hide(window: &WebviewWindow) -> tauri::Result<()> {
    window.hide()
}

#[cfg(not(windows))]
pub fn set_ignore_cursor_events(window: &WebviewWindow, ignore: bool) -> tauri::Result<()> {
    window.set_ignore_cursor_events(ignore)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_uses_client_pixels_on_a_scaled_monitor_with_a_negative_origin() {
        for scale in [1.25, 1.5] {
            let strip = Area {
                x: -1920.0,
                y: -100.0,
                width: 1920.0,
                height: 260.0 * scale,
            };
            let near_gear = (strip.right() - 30.0 * scale, strip.bottom() - 20.0 * scale);
            assert_eq!(
                gear_in_strip(near_gear, strip, scale),
                Some((strip.width / scale - 30.0, 240.0))
            );
            assert_eq!(
                gear_in_strip((strip.right() - 71.0 * scale, near_gear.1), strip, scale),
                None
            );
            assert_eq!(gear_in_strip((1.0, near_gear.1), strip, scale), None);
        }
    }

    #[test]
    fn external_screen_and_qr_use_the_selected_work_area() {
        let primary = Area {
            x: 0.0,
            y: 0.0,
            width: 1400.0,
            height: 900.0,
        };
        let external = Area {
            x: -1920.0,
            y: -100.0,
            width: 1920.0,
            height: 1080.0,
        };
        let external_work = Area {
            x: -1870.0,
            y: -76.0,
            width: 1870.0,
            height: 1016.0,
        };
        let displays = [
            Display {
                id: "1".into(),
                name: "Primary".into(),
                primary: true,
                scale: 1.0,
                bounds: primary,
                work_area: primary,
            },
            Display {
                id: "2".into(),
                name: "External".into(),
                primary: false,
                scale: 1.0,
                bounds: external,
                work_area: external_work,
            },
        ];
        let mut settings = Settings {
            qr_pos: "bl".into(),
            ..Settings::default()
        };
        let layout = Layout::new(&displays, &settings).unwrap();
        assert_eq!(
            layout.strip,
            Area {
                x: -1870.0,
                y: 680.0,
                width: 1870.0,
                height: 260.0
            }
        );
        assert_eq!(
            layout.qr,
            Area {
                x: -1846.0,
                y: 406.0,
                width: 200.0,
                height: 250.0
            }
        );

        settings.avoid_bars = false;
        settings.display = "External".into();
        let layout = Layout::new(&displays, &settings).unwrap();
        assert_eq!(layout.strip.bottom(), external.bottom());
        assert_eq!(layout.strip.width, external.width);

        settings.display = "1".into();
        assert_eq!(
            Layout::new(&displays, &settings).unwrap().strip.width,
            primary.width
        );
        settings.display = "missing".into();
        assert_eq!(
            Layout::new(&displays[..1], &settings).unwrap().strip.width,
            primary.width
        );
    }
}
