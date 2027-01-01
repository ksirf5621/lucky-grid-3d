//! Persistent preferences stored in the platform's standard per-user config
//! directory:
//!
//! * Linux / other Unix: `$XDG_CONFIG_HOME/lucky-grid-3d/config.toml`
//!   (default `~/.config/lucky-grid-3d/config.toml`)
//! * Windows: `%APPDATA%\lucky-grid-3d\config.toml`
//!   (default `C:\Users\<name>\AppData\Roaming\lucky-grid-3d\config.toml`)
//! * macOS: `~/Library/Application Support/lucky-grid-3d/config.toml`
//!
//! `LUCKY_GRID_CONFIG` overrides the file location (useful for portable setups
//! and tests). The file is a tiny flat `key = value` document parsed by hand so
//! it needs no extra dependencies; unknown keys and malformed lines are
//! ignored, and the app rewrites the file whenever a preference changes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::wheel::{normalize_label, WheelOption, MAX_OPTIONS, MAX_WEIGHT, WHEEL_COLORS};
use crate::{Range, DEFAULT_RANGE};

const APP_DIR: &str = "lucky-grid-3d";
const FILE_NAME: &str = "config.toml";
const HISTORY_LIMIT: usize = 8;

/// Every preference the desktop app remembers between runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    /// Inclusive draw range (min, max).
    pub range: (usize, usize),
    /// Never draw the same number twice in one round.
    pub no_repeat: bool,
    /// Calm roll without the intro grow / strobe / camera throw.
    pub reduced_motion: bool,
    /// Material You style accent: when on, the accent colour is picked from the
    /// seed colour below instead of the classic warm amber.
    pub accent_on: bool,
    /// Seed colour (0xRRGGBB) the accent is derived from (Monet-style tonal
    /// derivation). `None` means "pick a seed automatically" — on Linux the
    /// seed is taken from the desktop's `GNOME accent-color` preference when
    /// it is available, otherwise a rotating default seed is used.
    pub accent_seed: Option<u32>,
    /// Accent preset index (0 = amber, 1 = blue, 2 = green, 3 = purple, 4 = rose,
    /// 5 = auto/monet). Kept alongside the seed so the UI can show the choice.
    pub accent_preset: u8,
    /// Recent winning numbers (values), newest first.
    pub history: Vec<usize>,
    /// The draw mode the app opens in: 0 = number board (default), 1 = wheel.
    pub mode: u8,
    /// Wheel options (label, weight, optional palette colour). Empty means
    /// the default numbers 1..=8 wheel (see `wheel::default_options`).
    pub wheel: Vec<WheelOption>,
    /// Recent wheel winners (option labels), newest first. Kept separately
    /// from `history` (which holds board numbers).
    pub wheel_history: Vec<String>,
    /// Pointer style of the wheel: 0 = fade (vinnete, default), 1 = cone.
    pub pointer_style: u8,
    /// Theme mode (FlClash-style light/dark switch): 0 = follow system
    /// (default, dark unless LUCKY_THEME=light), 1 = dark, 2 = light.
    pub theme_mode: u8,
    /// prism_ui `ColorStyle`: 0 = vivid (default), 1 = tinted, 2 = soft,
    /// 3 = monochrome. The seeded HCT scheme turns the seed into every role.
    pub color_style: u8,
    /// prism_ui `toPureBlack`: dark surfaces drop to black (dark mode only).
    pub pure_black: bool,
    /// prism_ui `LiquidGlassMode`: 0 = none, 1 = standard (default),
    /// 2 = ultra. Standard runs the real Liquid Glass shader on the floating
    /// surfaces; none keeps the flat tonal fills.
    pub liquid_glass: u8,
}

/// Number of accent presets offered in Preferences (and in the config file).
pub const ACCENT_PRESETS: usize = 6;

impl Default for Preferences {
    fn default() -> Self {
        Self {
            range: DEFAULT_RANGE,
            no_repeat: true,
            reduced_motion: false,
            accent_on: true,
            accent_seed: None,
            accent_preset: 0,
            history: Vec::new(),
            mode: 0,
            wheel: Vec::new(),
            wheel_history: Vec::new(),
            pointer_style: 0,
            theme_mode: 0,
            color_style: 0,
            pure_black: false,
            liquid_glass: 1,
        }
    }
}

/// Standard per-user config file path, or `None` when no home directory can
/// be determined (the app then runs with defaults and does not persist).
pub fn default_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LUCKY_GRID_CONFIG") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join("AppData").join("Roaming"))
            })
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config"))
            })
    }?;
    Some(base.join(APP_DIR).join(FILE_NAME))
}

/// Load preferences from `path`; a missing or unreadable file yields defaults.
pub fn load(path: &Path) -> Preferences {
    match fs::read_to_string(path) {
        Ok(text) => parse(&text),
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                log::warn!("failed to read config {}: {err}", path.display());
            }
            Preferences::default()
        }
    }
}

/// Parse the flat `key = value` config format.
pub fn parse(text: &str) -> Preferences {
    let mut prefs = Preferences::default();
    let (mut min, mut max) = prefs.range;
    let mut history: Option<Vec<usize>> = None;
    let mut wheel_history: Option<Vec<String>> = None;
    let mut wheel_names: Option<Vec<(String, u32, Option<u8>)>> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase().replace('-', "_");
        let value = unquote(value.trim());
        match key.as_str() {
            "min" => {
                if let Ok(v) = value.parse::<usize>() {
                    min = v;
                }
            }
            "max" => {
                if let Ok(v) = value.parse::<usize>() {
                    max = v;
                }
            }
            "no_repeat" | "norepeat" => {
                if let Some(b) = parse_bool(value) {
                    prefs.no_repeat = b;
                }
            }
            "reduced_motion" | "reducedmotion" => {
                if let Some(b) = parse_bool(value) {
                    prefs.reduced_motion = b;
                }
            }
            "accent_on" | "accent" | "monet" | "monet_accent" => {
                if let Some(b) = parse_bool(value) {
                    prefs.accent_on = b;
                }
            }
            "accent_seed" | "seed_color" | "accent_color" => {
                let v = value.trim();
                // `0xRRGGBB` is 24-bit hex; `#RRGGBB` is CSS hex (same value)
                let v = if let Some(rest) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                    rest
                } else if let Some(rest) = v.strip_prefix('#') {
                    rest
                } else {
                    v
                };
                if v.is_empty() || v.eq_ignore_ascii_case("auto") {
                    prefs.accent_seed = None;
                } else if let Ok(c) = u32::from_str_radix(v, 16) {
                    prefs.accent_seed = Some(c & 0x00ff_ffff);
                }
            }
            "accent_preset" | "preset" => {
                if let Ok(v) = value.parse::<usize>() {
                    prefs.accent_preset = (v as u8).min(ACCENT_PRESETS as u8 - 1);
                }
            }
            "mode" => {
                if let Some(v) = value.trim().parse::<usize>().ok() {
                    prefs.mode = (v as u8).min(1);
                }
            }
            "pointer_style" | "pointer" => {
                if let Some(v) = value.trim().parse::<usize>().ok() {
                    prefs.pointer_style = (v as u8).min(1);
                }
            }
            "theme_mode" | "theme" => {
                let v = value.trim().trim_matches('"').to_ascii_lowercase();
                match v.as_str() {
                    "dark" | "1" => prefs.theme_mode = 1,
                    "light" | "2" => prefs.theme_mode = 2,
                    "system" | "auto" | "0" => prefs.theme_mode = 0,
                    _ => {}
                }
            }
            "color_style" | "colorstyle" => {
                let v = value.trim().trim_matches('"').to_ascii_lowercase();
                if let Some(style) = match v.as_str() {
                    "tinted" | "1" => Some(1),
                    "soft" | "2" => Some(2),
                    "monochrome" | "mono" | "3" => Some(3),
                    "vivid" | "0" => Some(0),
                    _ => None,
                } {
                    prefs.color_style = style;
                }
            }
            "pure_black" | "pureblack" => {
                if let Some(b) = parse_bool(value) {
                    prefs.pure_black = b;
                }
            }
            "liquid_glass" | "liquidglass" | "glass" => {
                let v = value.trim().trim_matches('"').to_ascii_lowercase();
                if let Some(mode) = match v.as_str() {
                    "none" | "off" | "0" => Some(0),
                    "ultra" | "2" => Some(2),
                    "standard" | "on" | "1" => Some(1),
                    _ => None,
                } {
                    prefs.liquid_glass = mode;
                }
            }
            "wheel" => {
                // each option is `label*weight#colour` separated by `;`
                let mut list: Vec<(String, u32, Option<u8>)> = Vec::new();
                for part in value.split(';') {
                    let part = part.trim();
                    if part.is_empty() {
                        continue;
                    }
                    let (body, color) = match part.rsplit_once('#') {
                        Some((b, c)) => {
                            let c = c.trim().parse::<usize>().ok().map(|v| (v % WHEEL_COLORS) as u8);
                            (b, c)
                        }
                        None => (part, None),
                    };
                    let (label, weight) = match body.rsplit_once('*') {
                        Some((l, w)) => (l.trim(), w.trim().parse::<u32>().unwrap_or(1).clamp(1, MAX_WEIGHT)),
                        None => (body.trim(), 1),
                    };
                    let label = normalize_label(&unescape_list_item(label));
                    if label.is_empty() {
                        continue;
                    }
                    list.push((label, weight, color));
                    if list.len() >= MAX_OPTIONS {
                        break;
                    }
                }
                if list.len() >= 2 {
                    wheel_names = Some(list);
                }
            }
            "wheel_history" => {
                wheel_history = Some(
                    value
                        .split(';')
                        .map(|s| normalize_label(&unescape_list_item(s)))
                        .filter(|s| !s.is_empty())
                        .collect(),
                );
            }
            "history" => {
                history = Some(
                    value
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| s.parse::<usize>().ok())
                        .collect(),
                );
            }
            _ => {}
        }
    }
    let range = Range::normalized(min, max);
    prefs.range = (range.min, range.max);
    if let Some(h) = history {
        prefs.history = normalize_history(h, range);
    }
    if let Some(list) = wheel_names {
        prefs.wheel = list
            .into_iter()
            .map(|(label, weight, color)| WheelOption { label, weight, color })
            .collect();
    }
    if let Some(wh) = wheel_history {
        prefs.wheel_history = normalize_wheel_history(wh);
    }
    prefs
}

/// Clean a wheel history: drop empty labels, keep the newest occurrence of
/// each label and cap the log.
pub fn normalize_wheel_history(history: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in history {
        let label = normalize_label(&raw);
        if label.is_empty() || out.contains(&label) {
            continue;
        }
        out.push(label);
        if out.len() >= HISTORY_LIMIT {
            break;
        }
    }
    out
}

/// Escape a label for the `key = value` format (no quotes, semicolons, `*`,
/// `#` or newlines inside a label).
fn escape_list_item(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            ';' => out.push_str("%3B"),
            '*' => out.push_str("%2A"),
            '#' => out.push_str("%23"),
            '=' => out.push_str("%3D"),
            '\'' => out.push_str("%27"),
            '\"' => out.push_str("%22"),
            '%' => out.push_str("%25"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_list_item(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let hex: String = chars.clone().take(2).collect();
            if hex.len() == 2 {
                if let Ok(v) = u8::from_str_radix(&hex, 16) {
                    chars.next();
                    chars.next();
                    out.push(v as char);
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

fn unquote(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &s[1..s.len() - 1]
    } else {
        s
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Drop values outside `range`, remove duplicates keeping the first (newest)
/// occurrence and cap the log to the most recent entries.
pub fn normalize_history(history: impl IntoIterator<Item = usize>, range: Range) -> Vec<usize> {
    let mut out = Vec::new();
    for v in history {
        if range.contains(v) && !out.contains(&v) {
            out.push(v);
            if out.len() >= HISTORY_LIMIT {
                break;
            }
        }
    }
    out
}

impl Preferences {
    /// Render the preferences in the on-disk config format.
    pub fn serialize(&self) -> String {
        let hist = self
            .history
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            concat!(
                "# Lucky Grid 3D preferences\n",
                "# Updated by the app; you can also edit this file while it is closed.\n",
                "# Inclusive draw range (values 1..=32768, at least 2 numbers).\n",
                "min = {}\n",
                "max = {}\n",
                "# Never draw the same number twice in one round.\n",
                "no_repeat = {}\n",
                "# Calm roll without the intro grow, strobe or camera throw\n",
                "# (the LUCKY_REDUCED_MOTION environment variable overrides this).\n",
                "reduced_motion = {}\n",
                "# Material You style accent: derive the accent colour from a seed\n",
                "# colour (the Monet / FLClash approach). 'true' enables it.\n",
                "accent_on = {}\n",
                "# Seed colour the accent is derived from: 0xRRGGBB, or auto.\n",
                "accent_seed = {}\n",
                "# Accent preset index (0 amber, 1 blue, 2 green, 3 purple, 4 rose, 5 auto).\n",
                "accent_preset = {}\n",
                "# Recent winning numbers, newest first.\n",
                "history = {}\n",
                "# Draw mode: 0 = number board, 1 = wheel.\n",
                "mode = {}\n",
                "# Wheel options: label*weight#colour;... (colour 0-5 is optional, weight 1-20).\n",
                "wheel = {}\n",
                "# Recent wheel winners, newest first.\n",
                "wheel_history = {}\n",
                "# Wheel pointer style: 0 = fade (vinnete), 1 = cone.\n",
                "pointer_style = {}\n",
                "# Theme mode: 0 = follow system, 1 = dark, 2 = light (FlClash-style switch).\n",
                "theme_mode = {}\n",
                "# prism_ui color style: 0 = vivid, 1 = tinted, 2 = soft, 3 = monochrome.\n",
                "color_style = {}\n",
                "# Pure black dark surfaces (prism_ui toPureBlack).\n",
                "pure_black = {}\n",
                "# Liquid Glass: 0 = none, 1 = standard, 2 = ultra.\n",
                "liquid_glass = {}\n",
            ),
            self.range.0,
            self.range.1,
            self.no_repeat,
            self.reduced_motion,
            self.accent_on,
            self.accent_seed
                .map(|c| format!("0x{c:06x}"))
                .unwrap_or_else(|| "auto".to_string()),
            self.accent_preset,
            hist,
            self.mode.min(1),
            self.wheel
                .iter()
                .take(MAX_OPTIONS)
                .map(|o| format!(
                    "{}*{}{}",
                    escape_list_item(&o.label),
                    o.weight.clamp(1, MAX_WEIGHT),
                    o.color.map(|c| format!("#{}", c % WHEEL_COLORS as u8)).unwrap_or_default()
                ))
                .collect::<Vec<_>>()
                .join("; "),
            self.wheel_history
                .iter()
                .take(HISTORY_LIMIT)
                .map(|s| escape_list_item(s))
                .collect::<Vec<_>>()
                .join("; "),
            self.pointer_style.min(1),
            self.theme_mode.min(2),
            self.color_style.min(3),
            self.pure_black,
            self.liquid_glass.min(2),
        )
    }

    /// Write the config atomically (temp file + rename), creating the directory.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let text = self.serialize();
        let tmp = path.with_extension("toml.tmp");
        if fs::write(&tmp, &text).is_ok() && fs::rename(&tmp, path).is_ok() {
            return Ok(());
        }
        let _ = fs::remove_file(&tmp);
        fs::write(path, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_serialize_roundtrips() {
        let prefs = Preferences {
            range: (2, 99),
            no_repeat: false,
            reduced_motion: true,
            accent_on: true,
            accent_seed: Some(0x3a86ff),
            accent_preset: 2,
            history: vec![42, 7, 99],
            mode: 1,
            wheel: vec![
                WheelOption { label: "吃火锅".into(), weight: 3, color: Some(4) },
                WheelOption { label: "a;b*c#d=e".into(), weight: 1, color: None },
                WheelOption { label: "100% 确定".into(), weight: 20, color: Some(0) },
            ],
            wheel_history: vec!["吃火锅".into(), "100% 确定".into()],
            pointer_style: 1,
            theme_mode: 2,
            color_style: 2,
            pure_black: true,
            liquid_glass: 2,
        };
        let text = prefs.serialize();
        assert_eq!(parse(&text), prefs);
        let defaults = parse(&Preferences::default().serialize());
        assert_eq!(defaults, Preferences::default());
    }

    #[test]
    fn theme_mode_accepts_words_and_numbers() {
        assert_eq!(parse("theme_mode = light").theme_mode, 2);
        assert_eq!(parse("theme = \"Dark\"").theme_mode, 1);
        assert_eq!(parse("theme_mode = system").theme_mode, 0);
        assert_eq!(parse("theme_mode = 2").theme_mode, 2);
        assert_eq!(parse("theme_mode = nonsense").theme_mode, 0);
    }

    #[test]
    fn parser_is_forgiving_about_shape_and_booleans() {
        let text = "\
            # comment\n\
            ; another comment\n\
            [preferences]\n\
            min=5\n\
            max = \"20\"\n\
            no-repeat = off\n\
            reduced_motion = YES\n\
            accent-on = on\n\
            accent_seed = #c43a86\n\
            accent_preset = 9\n\
            unknown_key = whatever\n\
            malformed line without equals\n\
            history = 5, 20, 5, 99, nope, 12\n";
        let p = parse(text);
        assert_eq!(p.range, (5, 20));
        assert!(!p.no_repeat);
        assert!(p.reduced_motion);
        assert!(p.accent_on);
        assert_eq!(p.accent_seed, Some(0xc43a86));
        assert_eq!(p.accent_preset as usize, ACCENT_PRESETS - 1);
        assert_eq!(p.history, vec![5, 20, 12]); // out of range / duplicate / junk dropped
    }

    #[test]
    fn wheel_parsing_is_forgiving() {
        let p = parse("mode = 1\nwheel = 红方*2#1; 蓝方 ; ; 绿方*999#9; 红方*1\nwheel_history = a;b;a;;c\n");
        assert_eq!(p.mode, 1);
        assert_eq!(
            p.wheel,
            vec![
                WheelOption { label: "红方".into(), weight: 2, color: Some(1) },
                WheelOption { label: "蓝方".into(), weight: 1, color: None },
                WheelOption { label: "绿方".into(), weight: 20, color: Some(9 % WHEEL_COLORS as u8) },
                WheelOption { label: "红方".into(), weight: 1, color: None },
            ]
        );
        assert_eq!(p.wheel_history, vec!["a".to_string(), "b".to_string(), "c".to_string()]);
        // a single option is not a valid wheel: the default is kept (empty)
        let p = parse("wheel = only\n");
        assert!(p.wheel.is_empty());
        assert_eq!(p.mode, 0);
        // mode is clamped to the two known values
        assert_eq!(parse("mode = 7\n").mode, 1);
    }

    #[test]
    fn parser_normalizes_bad_ranges_and_caps_history() {
        let p = parse("min = 0\nmax = 999999\nno_repeat = maybe\nhistory = 1, 2, 3, 4, 5, 6, 7, 8, 9, 10\n");
        let r = Range::normalized(0, 999999);
        assert_eq!(p.range, (r.min, r.max));
        assert!(p.no_repeat, "invalid boolean keeps the default");
        assert_eq!(p.history, vec![1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
