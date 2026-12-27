//! What the app remembers between runs: a small `key=value` file.

use std::path::Path;
use std::{fs, io};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub zoom: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { width: 1100, height: 800, maximized: false, zoom: 1.0 }
    }
}

const ZOOM_STEP: f64 = 0.1;
const ZOOM_MIN: f64 = 0.5;
const ZOOM_MAX: f64 = 3.0;

/// The next zoom level, in whole tenths and within limits.
pub fn zoomed(zoom: f64, steps: i32) -> f64 {
    let next = zoom + f64::from(steps) * ZOOM_STEP;
    ((next * 10.0).round() / 10.0).clamp(ZOOM_MIN, ZOOM_MAX)
}

impl Settings {
    /// Reads the file. Whatever is missing or makes no sense keeps its default.
    pub fn load(file: &Path) -> Settings {
        let mut s = Settings::default();
        for line in fs::read_to_string(file).unwrap_or_default().lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key {
                "width" => s.width = size(value).unwrap_or(s.width),
                "height" => s.height = size(value).unwrap_or(s.height),
                "maximized" => s.maximized = value == "true",
                "zoom" => {
                    let zoom = value.parse().ok().filter(|z: &f64| z.is_finite());
                    s.zoom = zoom.map_or(s.zoom, |z| zoomed(z, 0));
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let text =
            format!("width={}\nheight={}\nmaximized={}\nzoom={}\n", self.width, self.height, self.maximized, self.zoom);
        // Written next to the file first, so a crash never leaves half a file.
        let new = file.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(&new, file)
    }
}

fn size(value: &str) -> Option<i32> {
    value.parse().ok().filter(|n| (200..=20_000).contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("glaude-ai/settings");
        let s = Settings { width: 900, height: 700, maximized: true, zoom: 1.2 };
        s.save(&file).unwrap();
        assert_eq!(Settings::load(&file), s);
        assert!(!file.with_extension("new").exists());
    }

    #[test]
    fn missing_or_bad_values_keep_their_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings");
        let default = Settings { width: 1100, height: 800, maximized: false, zoom: 1.0 };
        assert_eq!(Settings::load(&file), default);
        fs::write(&file, "width=5\nheight=x\nzoom=NaN\nnonsense\nother=1\n").unwrap();
        assert_eq!(Settings::load(&file), default);
    }

    #[test]
    fn zoom_moves_in_tenths_within_limits() {
        assert_eq!(zoomed(1.0, 1), 1.1);
        assert_eq!(zoomed(1.1, -1), 1.0);
        assert_eq!(zoomed(0.5, -1), 0.5);
        assert_eq!(zoomed(3.0, 1), 3.0);
    }

    #[test]
    fn a_wild_zoom_is_brought_within_limits() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings");
        fs::write(&file, "zoom=50").unwrap();
        assert_eq!(Settings::load(&file).zoom, 3.0);
    }
}
