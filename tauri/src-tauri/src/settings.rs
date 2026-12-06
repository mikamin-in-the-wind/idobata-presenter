use std::{fs, io, io::Write, path::Path};

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::Serialize;
use serde_json::Value;
use tauri::Url;

pub const DEFAULT_SERVER: &str = "https://idobata.pleasure-lab.workers.dev";
pub const FLOORS: [(&str, &str); 5] = [
    ("wood", "木"),
    ("tatami", "たたみ"),
    ("grass", "しばふ"),
    ("stone", "石"),
    ("none", "なし（透明）"),
];
pub const QR_POSITIONS: [(&str, &str); 4] = [
    ("tr", "右上"),
    ("tl", "左上"),
    ("br", "右下"),
    ("bl", "左下"),
];

pub struct QrSize {
    pub id: &'static str,
    pub label: &'static str,
    pub width: f64,
    pub height: f64,
    pub image_width: u32,
}

pub const QR_SIZES: [QrSize; 3] = [
    QrSize {
        id: "small",
        label: "小",
        width: 132.0,
        height: 132.0,
        image_width: 120,
    },
    QrSize {
        id: "medium",
        label: "中",
        width: 200.0,
        height: 250.0,
        image_width: 160,
    },
    QrSize {
        id: "large",
        label: "大",
        width: 260.0,
        height: 320.0,
        image_width: 220,
    },
];

const URI_COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub server: String,
    pub key: String,
    pub floor: String,
    pub height: u32,
    pub display: String,
    pub avoid_bars: bool,
    pub qr_size: String,
    pub qr_pos: String,
    pub qr_visible: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            server: DEFAULT_SERVER.into(),
            key: String::new(),
            floor: "wood".into(),
            height: 260,
            display: "auto".into(),
            avoid_bars: true,
            qr_size: "medium".into(),
            qr_pos: "tr".into(),
            qr_visible: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .map_or_else(Self::default, |next| Self::from_input(&next))
    }

    pub fn from_input(next: &Value) -> Self {
        let defaults = Self::default();
        let server = next.get("server").filter(|value| match value {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Number(value) => value.as_f64() != Some(0.0),
            Value::String(value) => !value.is_empty(),
            _ => true,
        });
        let height = match next.get("height") {
            None => None,
            Some(Value::Null) => Some(0.0),
            Some(Value::Bool(value)) => Some(u8::from(*value).into()),
            Some(Value::Number(value)) => value.as_f64(),
            Some(value) => {
                let value = as_text(value);
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    Some(0.0)
                } else {
                    parse_number(trimmed)
                }
            }
        };
        let valid_choice = |field: &str, choices: &[(&str, &str)]| {
            next[field]
                .as_str()
                .filter(|value| choices.iter().any(|(id, _)| id == value))
                .map(str::to_owned)
        };
        let qr_size = next["qrSize"]
            .as_str()
            .filter(|value| QR_SIZES.iter().any(|size| size.id == *value))
            .map(str::to_owned);
        Self {
            server: server
                .map(as_text)
                .unwrap_or(defaults.server)
                .trim()
                .trim_end_matches('/')
                .to_owned(),
            key: next
                .get("key")
                .filter(|value| !value.is_null())
                .map(|value| as_text(value).trim().to_owned())
                .unwrap_or_default(),
            floor: valid_choice("floor", &FLOORS).unwrap_or(defaults.floor),
            height: height
                .filter(|value| value.is_finite())
                .map_or(defaults.height, |value| {
                    value.round().clamp(120.0, 600.0) as u32
                }),
            display: next
                .get("display")
                .filter(|value| !value.is_null())
                .map(as_text)
                .unwrap_or(defaults.display),
            avoid_bars: next["avoidBars"].as_bool() != Some(false),
            qr_size: qr_size.unwrap_or(defaults.qr_size),
            qr_pos: valid_choice("qrPos", &QR_POSITIONS).unwrap_or(defaults.qr_pos),
            qr_visible: next["qrVisible"].as_bool() == Some(true),
        }
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }

    pub fn overlay_url(&self) -> Option<Url> {
        let key = utf8_percent_encode(&self.key, URI_COMPONENT);
        Url::parse(&format!(
            "{}/overlay.html?room=stage&floor={}#key={key}",
            self.server, self.floor
        ))
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
    }

    pub fn qr_url(&self) -> String {
        let key = utf8_percent_encode(&self.key, URI_COMPONENT);
        format!("{}/#key={key}", self.server)
    }

    pub fn qr_dimensions(&self) -> &QrSize {
        QR_SIZES
            .iter()
            .find(|size| size.id == self.qr_size)
            .unwrap_or(&QR_SIZES[1])
    }
}

fn parse_number(value: &str) -> Option<f64> {
    let (radix, digits) = match value.get(..2) {
        Some("0x" | "0X") => (16, &value[2..]),
        Some("0o" | "0O") => (8, &value[2..]),
        Some("0b" | "0B") => (2, &value[2..]),
        _ => return value.parse().ok(),
    };
    if digits.is_empty() {
        return None;
    }
    digits.chars().try_fold(0.0, |total, digit| {
        digit
            .to_digit(radix)
            .map(|digit| total * f64::from(radix) + f64::from(digit))
    })
}

fn as_text(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Object(_) => "[object Object]".into(),
        Value::Array(values) => values
            .iter()
            .map(|value| {
                if value.is_null() {
                    String::new()
                } else {
                    as_text(value)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_and_restores_electron_settings() {
        let input = json!({
            "server": " http://localhost:5173/// ",
            "key": " 井戸端 +#?&! ",
            "floor": "invalid",
            "height": "601.5",
            "display": 42,
            "avoidBars": false,
            "qrSize": "small",
            "qrPos": "bl",
            "qrVisible": true
        });
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config/settings.json");
        Settings::from_input(&input).write(&path).unwrap();
        let settings = Settings::load(&path);
        assert_eq!(settings.height, 600);
        assert_eq!(settings.display, "42");
        assert!(!settings.avoid_bars);
        assert!(settings.qr_visible);
        assert_eq!(settings.qr_dimensions().width, 132.0);
        assert_eq!(settings.qr_pos, "bl");
        assert_eq!(
            settings.overlay_url().unwrap().as_str(),
            "http://localhost:5173/overlay.html?room=stage&floor=wood#key=%E4%BA%95%E6%88%B8%E7%AB%AF%20%2B%23%3F%26!"
        );
        assert_eq!(
            settings.qr_url(),
            "http://localhost:5173/#key=%E4%BA%95%E6%88%B8%E7%AB%AF%20%2B%23%3F%26!"
        );
    }

    #[test]
    fn invalid_choices_fall_back_and_height_is_rounded_and_clamped() {
        let settings = Settings::from_input(&json!({
            "server": "",
            "height": "invalid",
            "qrSize": "invalid",
            "qrPos": 4,
            "avoidBars": 0,
            "qrVisible": "true"
        }));
        assert_eq!(settings.height, 260);
        assert_eq!(settings.server, DEFAULT_SERVER);
        assert!(settings.avoid_bars);
        assert_eq!(settings.qr_size, "medium");
        assert_eq!(settings.qr_pos, "tr");
        assert!(!settings.qr_visible);
        assert_eq!(
            Settings::from_input(&json!({ "height": 261.5 })).height,
            262
        );
        assert_eq!(Settings::from_input(&json!({ "height": 80 })).height, 120);
    }
}
