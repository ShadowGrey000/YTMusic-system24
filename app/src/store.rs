use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

type Files = &'static [(&'static str, &'static str)];

macro_rules! files {
    ($folder:literal: $($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!($folder, $name)))),*]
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
        if fs::read(&path).ok().as_deref() != Some(content.as_bytes()) {
            fs::write(path, content)?;
        }
    }
    Ok(dir)
}

pub struct State {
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

    pub fn save(&self, data: &Path) {
        // A failed write only means these choices are forgotten at the next launch.
        let _ = fs::write(data.join("state.txt"), self.text());
    }

    fn text(&self) -> String {
        let Self {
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
    fn reads_state_and_ignores_damage() {
        let state =
            State::parse("performance=true\nclose_to_tray=false\nwidth=900\nheight=NaN\njunk");
        assert!(state.performance && !state.close_to_tray && !state.maximized);
        assert!(state.auto_performance && state.ad_blocker, "missing options use their defaults");
        assert_eq!((state.width, state.height), (900.0, 800.0));
        assert_eq!(State::parse(&state.text()).text(), state.text());
    }
}
