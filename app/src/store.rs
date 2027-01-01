use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

type Files = &'static [(&'static str, &'static [u8])];

macro_rules! files {
    ($folder:literal: $($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!($folder, $name)) as &[u8])),*]
    };
}

/// The same files the browser extension ships, built into the exe.
const THEME: Files = files!["../../extension/":
    "manifest.json",
    "settings.js",
    "theme.js",
    "media.js",
    "hud.js",
    "theme.css",
    "popup.html",
    "popup.css",
    "popup.js",
    "icon16.png",
    "icon48.png",
    "icon128.png",
];

const AD_BLOCKER: Files = files!["../adblock/":
    "manifest.json",
    "rules.json",
    "block.css",
    "block.js",
];

pub fn data_dir() -> io::Result<PathBuf> {
    let base = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is not set"))?;
    let dir = PathBuf::from(base).join("YTMusic-system24");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn unpack_theme(data: &Path) -> io::Result<PathBuf> {
    unpack(data.join("extension"), THEME)
}

pub fn unpack_ad_blocker(data: &Path) -> io::Result<PathBuf> {
    unpack(data.join("adblock"), AD_BLOCKER)
}

/// WebView2 only loads extensions from a folder. Its path must stay the same,
/// because the extension id, and with it the saved settings, comes from the path.
fn unpack(dir: PathBuf, files: Files) -> io::Result<PathBuf> {
    fs::create_dir_all(&dir)?;
    for (name, content) in files {
        let path = dir.join(name);
        if fs::read(&path).ok().as_deref() != Some(*content) {
            fs::write(path, content)?;
        }
    }
    Ok(dir)
}

/// Replaces a file in one step, so a crash or power cut leaves the old or the new version.
pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::other("Missing parent folder"))?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// Reads saved JSON settings. A damaged file is kept beside the new one for recovery, and the
/// second value says so.
pub fn read_settings(path: &Path) -> (Value, Option<String>) {
    let Ok(bytes) = fs::read(path) else { return (json!({}), None) };
    if let Some(value) = serde_json::from_slice(&bytes).ok().filter(Value::is_object) {
        return (value, None);
    }
    let copy = path.with_extension("damaged.json");
    let note = match fs::rename(path, &copy) {
        Ok(()) => {
            format!("Your settings were damaged and have been reset. Copy: {}", copy.display())
        }
        Err(_) => "Your settings were damaged and have been reset.".into(),
    };
    (json!({}), Some(note))
}

pub struct State {
    pub cache: u64,
    pub performance: bool,
    pub auto_performance: bool,
    pub max_memory_saving: bool,
    pub audio_only: bool,
    pub close_to_tray: bool,
    pub ad_blocker: bool,
    pub maximized: bool,
    pub width: f64,
    pub height: f64,
}

impl State {
    pub fn load(data: &Path) -> Self {
        Self::parse(&fs::read_to_string(data.join("state.txt")).unwrap_or_default())
    }

    pub fn save(&self, data: &Path) -> io::Result<()> {
        write(&data.join("state.txt"), self.text().as_bytes())
    }

    fn text(&self) -> String {
        let Self {
            cache: _,
            performance,
            auto_performance,
            max_memory_saving,
            audio_only,
            close_to_tray,
            ad_blocker,
            maximized,
            width,
            height,
        } = self;
        format!(
            "performance={performance}\nauto_performance={auto_performance}\nmax_memory_saving={max_memory_saving}\naudio_only={audio_only}\nclose_to_tray={close_to_tray}\nad_blocker={ad_blocker}\nmaximized={maximized}\nwidth={width:.0}\nheight={height:.0}\n"
        )
    }

    fn parse(text: &str) -> Self {
        let value = |key: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value)
        };
        let switch = |key, default| value(key).map_or(default, |value| value == "true");
        let size = |key, default: f64| {
            value(key)
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|size| (400.0..=10000.0).contains(size))
                .unwrap_or(default)
        };
        Self {
            cache: 0,
            performance: switch("performance", false),
            auto_performance: switch("auto_performance", true),
            max_memory_saving: switch("max_memory_saving", false),
            audio_only: switch("audio_only", false),
            close_to_tray: switch("close_to_tray", true),
            ad_blocker: switch("ad_blocker", true),
            maximized: switch("maximized", false),
            width: size("width", 1200.0),
            height: size("height", 800.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_settings_and_keeps_a_damaged_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        assert_eq!(read_settings(&path), (json!({}), None));
        write(&path, br#"{"a":1}"#).unwrap();
        write(&path, br#"{"a":2}"#).unwrap();
        assert_eq!(read_settings(&path), (json!({"a": 2}), None));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no temporary file is left");

        fs::write(&path, br#"{"a":"#).unwrap();
        let (value, note) = read_settings(&path);
        assert!(value == json!({}) && note.is_some());
        assert_eq!(fs::read(dir.path().join("desktop.damaged.json")).unwrap(), br#"{"a":"#);
    }

    #[test]
    fn reads_state_and_ignores_damage() {
        let state =
            State::parse("performance=true\nclose_to_tray=false\nwidth=900\nheight=NaN\njunk");
        assert!(state.performance && !state.close_to_tray && !state.maximized);
        assert!(state.auto_performance && state.ad_blocker, "missing options use their defaults");
        assert_eq!((state.width, state.height), (900.0, 800.0));
        assert_eq!(State::parse(&state.text()).text(), state.text());
    }
}
