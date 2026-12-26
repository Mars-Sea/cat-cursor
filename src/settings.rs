//! What the user chose, kept between runs in a small text file.

use std::{env, fs, io, path::PathBuf};

pub const SMALLEST: u32 = 40;
pub const LARGEST: u32 = 300;

/// The pet there is before anybody chose one.
pub const PET: &str = "black";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// In percent.
    pub size: u32,
    /// The id of a pet that may be gone by now.
    pub pet: String,
    /// Whether the cat takes the arrow's place or runs after it.
    pub replace: bool,
    pub sound: bool,
    pub yarn: bool,
    pub swipe_to_nest: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: 100, pet: PET.into(), replace: true, sound: false, yarn: false, swipe_to_nest: false }
    }
}

pub fn size_from(text: &str) -> Option<u32> {
    text.parse().ok().filter(|size| (SMALLEST..=LARGEST).contains(size))
}

/// Where the app keeps what the user has.
pub fn folder() -> Option<PathBuf> {
    if cfg!(windows) {
        Some(PathBuf::from(env::var_os("APPDATA")?).join("Cat Cursor"))
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from(env::var_os("HOME")?).join("Library/Application Support/Cat Cursor"))
    } else {
        let base = env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))?;
        Some(base.join("pawcursor"))
    }
}

fn path() -> Option<PathBuf> {
    Some(folder()?.join("settings.txt"))
}

impl Settings {
    pub fn load() -> Self {
        path().and_then(|path| fs::read_to_string(path).ok()).map_or_else(Self::default, |text| Self::parse(&text))
    }

    pub fn save(&self) -> io::Result<()> {
        let path = path().ok_or(io::ErrorKind::NotFound)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, self.text())
    }

    /// Whatever it cannot read stays as it is by default.
    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("size", value) => settings.size = size_from(value).unwrap_or(settings.size),
                ("cat", value) if !value.is_empty() => settings.pet = value.into(),
                ("yarn", value) => settings.yarn = value.parse().unwrap_or(settings.yarn),
                ("sound", value) => settings.sound = value.parse().unwrap_or(settings.sound),
                ("swipe_to_nest", value) => settings.swipe_to_nest = value.parse().unwrap_or(settings.swipe_to_nest),
                ("replace", value) => settings.replace = value.parse().unwrap_or(settings.replace),
                _ => {}
            }
        }
        settings
    }

    fn text(&self) -> String {
        format!(
            "size={}\ncat={}\nreplace={}\nsound={}\nswipe_to_nest={}\nyarn={}\n",
            self.size, self.pet, self.replace, self.sound, self.swipe_to_nest, self.yarn
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote() {
        let settings =
            Settings { size: 160, pet: "小 虎".into(), replace: false, sound: true, yarn: true, swipe_to_nest: true };
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn a_broken_file_does_no_harm() {
        assert_eq!(Settings::parse("size=9000\ncat=\nreplace\n\u{0}"), Settings::default());
        assert_eq!(Settings::parse("size = 80\r\nwhat=1\r\n"), Settings { size: 80, ..Default::default() });
    }
}
