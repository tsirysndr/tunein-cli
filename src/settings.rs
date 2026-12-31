use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Error};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// Number of equalizer bands (matches `rockbox_dsp::EQ_NUM_BANDS`).
pub const EQ_BANDS: usize = 10;

/// One EQ band, in the exact on-disk format Rockbox's `[[eq_band_settings]]`
/// uses so presets round-trip losslessly between the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqBand {
    /// Cutoff frequency in Hz.
    pub cutoff: i32,
    /// Q × 10 (e.g. `7` = Q 0.7).
    pub q: i32,
    /// Gain × 10 in dB (e.g. `-125` = −12.5 dB).
    pub gain: i32,
}

/// Persisted user settings, stored as TOML next to `favorites.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Rockbox-style top-level equalizer on/off.
    #[serde(default)]
    pub eq_enabled: bool,
    /// 10 EQ bands. Band 0 is a low shelf, band 9 a high shelf, the rest
    /// are peaking filters.
    #[serde(default = "default_eq_band_settings")]
    pub eq_band_settings: Vec<EqBand>,
    /// Bass shelf gain in whole dB (matches Rockbox `bass`). Range −24…+24;
    /// active regardless of `eq_enabled`, 0 = stage off.
    #[serde(default)]
    pub bass: i32,
    /// Treble shelf gain in whole dB (matches Rockbox `treble`). Range −24…+24.
    #[serde(default)]
    pub treble: i32,
    /// Bass shelf cutoff in Hz. `0` = Rockbox default 200 Hz.
    #[serde(default)]
    pub bass_cutoff: i32,
    /// Treble shelf cutoff in Hz. `0` = Rockbox default 3500 Hz.
    #[serde(default)]
    pub treble_cutoff: i32,
    /// Radio Browser only: tell the API when a station starts to play, so
    /// that it counts for the public popularity lists (see
    /// `Provider::count_click`). On by default, `false` sends nothing.
    /// Not part of the Rockbox schema, so it is only written to the file
    /// when it is switched off.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub radiobrowser_clicks: bool,
}

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            eq_enabled: false,
            eq_band_settings: default_eq_band_settings(),
            bass: 0,
            treble: 0,
            bass_cutoff: 0,
            treble_cutoff: 0,
            radiobrowser_clicks: true,
        }
    }
}

/// The ISO-octave 10-band flat preset used when a fresh config has no
/// `[[eq_band_settings]]` section: standard ISO center frequencies,
/// Q 0.7 across the board, every gain at 0 dB, so the DSP output is
/// bit-identical to bypass until the user starts tweaking.
pub fn default_eq_band_settings() -> Vec<EqBand> {
    const CUTOFFS_HZ: [i32; EQ_BANDS] = [32, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    CUTOFFS_HZ
        .iter()
        .map(|&hz| EqBand {
            cutoff: hz,
            q: 7,
            gain: 0,
        })
        .collect()
}

impl Settings {
    /// Load settings from disk, falling back to defaults when the file does
    /// not exist or is corrupted.
    pub fn load() -> Self {
        let path = match settings_path() {
            Ok(path) => path,
            Err(err) => {
                eprintln!("warning: {}", err);
                return Self::default();
            }
        };
        let mut settings = match fs::read_to_string(&path) {
            Ok(content) => match toml::from_str::<Settings>(&content) {
                Ok(settings) => settings,
                Err(err) => {
                    eprintln!("warning: settings file corrupted ({}), using defaults", err);
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        };
        settings.ensure_eq_bands();
        settings
    }

    pub fn save(&self) -> Result<(), Error> {
        let path = settings_path()?;
        ensure_parent(&path)?;
        let serialized = toml::to_string_pretty(self).context("failed to serialize settings")?;
        fs::write(&path, serialized).context("failed to write settings file")
    }

    /// Guarantee the EQ always has the full 10 bands so the DSP has
    /// something to pass through and the TUI can render 10 sliders
    /// regardless of prior file state.
    fn ensure_eq_bands(&mut self) {
        let defaults = default_eq_band_settings();
        if self.eq_band_settings.len() < EQ_BANDS {
            for i in self.eq_band_settings.len()..EQ_BANDS {
                self.eq_band_settings.push(defaults[i]);
            }
        } else {
            self.eq_band_settings.truncate(EQ_BANDS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_toml() {
        let mut settings = Settings::default();
        settings.eq_enabled = true;
        settings.eq_band_settings[3].gain = -55;
        settings.bass = 6;
        settings.treble = -3;

        let text = toml::to_string_pretty(&settings).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert!(back.eq_enabled);
        assert_eq!(back.eq_band_settings, settings.eq_band_settings);
        assert_eq!(back.bass, 6);
        assert_eq!(back.treble, -3);
    }

    #[test]
    fn radiobrowser_clicks_are_on_by_default_and_not_written() {
        let settings: Settings = toml::from_str("eq_enabled = true\n").unwrap();
        assert!(settings.radiobrowser_clicks);
        assert!(Settings::default().radiobrowser_clicks);

        // The file keeps the Rockbox schema as long as the clicks are on.
        let text = toml::to_string_pretty(&settings).unwrap();
        assert!(!text.contains("radiobrowser_clicks"));
    }

    #[test]
    fn radiobrowser_clicks_can_be_switched_off() {
        let mut settings: Settings = toml::from_str("radiobrowser_clicks = false\n").unwrap();
        settings.ensure_eq_bands();
        assert!(!settings.radiobrowser_clicks);

        let text = toml::to_string_pretty(&settings).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert!(!back.radiobrowser_clicks);
    }

    #[test]
    fn short_band_lists_are_padded_to_ten() {
        let mut settings: Settings = toml::from_str(
            "eq_enabled = true\n[[eq_band_settings]]\ncutoff = 60\nq = 7\ngain = 30\n",
        )
        .unwrap();
        settings.ensure_eq_bands();
        assert_eq!(settings.eq_band_settings.len(), EQ_BANDS);
        assert_eq!(settings.eq_band_settings[0].cutoff, 60);
        assert_eq!(settings.eq_band_settings[9].cutoff, 16000);
    }
}

fn settings_path() -> Result<PathBuf, Error> {
    let dirs = ProjectDirs::from("io", "tunein-cli", "tunein-cli")
        .ok_or_else(|| Error::msg("unable to determine configuration directory"))?;
    Ok(dirs.config_dir().join("settings.toml"))
}

fn ensure_parent(path: &Path) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).context("failed to create settings directory")?;
    }
    Ok(())
}
