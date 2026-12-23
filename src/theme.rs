//! Color themes, by name or as inline JSON.

use anyhow::{Result, anyhow, bail};
use serde_json::Value;

const THEMES: &str = include_str!("../assets/themes.json");

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub background: String,
    pub foreground: String,
    pub cursor: String,
    /// The 16 ANSI colors.
    pub ansi: [String; 16],
}

const KEYS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightMagenta",
    "brightCyan",
    "brightWhite",
];

impl Default for Theme {
    /// The default theme of VHS.
    fn default() -> Self {
        Theme {
            background: "#171717".into(),
            foreground: "#dddddd".into(),
            cursor: "#dddddd".into(),
            ansi: [
                "#282a2e", "#d74e6f", "#31bb71", "#d3e561", "#8056ff", "#ed61d7", "#04d7d7", "#bfbfbf",
                "#4d4d4d", "#fe5f86", "#00d787", "#ebff71", "#9b79ff", "#ff7aea", "#00fefe", "#e6e6e6",
            ]
            .map(String::from),
        }
    }
}

/// `#rgb` or `#rrggbb`, and nothing else: these strings go into the SVG.
pub fn color(s: &str) -> Result<String> {
    let hex = s.strip_prefix('#').unwrap_or("");
    if matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Ok(s.to_ascii_lowercase());
    }
    bail!("{s:?} is not a color like #1a2b3c")
}

fn from_json(v: &Value) -> Result<Theme> {
    let mut t = Theme::default();
    let get = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
    if let Some(c) = get("background") {
        t.background = color(c)?;
    }
    if let Some(c) = get("foreground") {
        t.foreground = color(c)?;
        t.cursor = t.foreground.clone();
    }
    if let Some(c) = get("cursor") {
        t.cursor = color(c)?;
    }
    for (slot, key) in t.ansi.iter_mut().zip(KEYS) {
        if let Some(c) = get(key) {
            *slot = color(c)?;
        }
    }
    Ok(t)
}

fn all() -> Vec<Value> {
    serde_json::from_str(THEMES).expect("bundled themes are valid")
}

pub fn names() -> Vec<String> {
    all().iter().filter_map(|t| t["name"].as_str().map(String::from)).collect()
}

pub fn find(spec: &str) -> Result<Theme> {
    if spec.trim_start().starts_with('{') {
        let v = serde_json::from_str(spec).map_err(|e| anyhow!("invalid theme JSON: {e}"))?;
        return from_json(&v);
    }
    if spec.is_empty() {
        return Ok(Theme::default());
    }
    let fold = |s: &str| s.to_lowercase().replace(['-', '_', ' '], "");
    let want = fold(spec);
    let themes = all();
    if let Some(t) = themes.iter().find(|t| t["name"].as_str().is_some_and(|n| fold(n) == want)) {
        return from_json(t);
    }
    let word = want.chars().take(4).collect::<String>();
    let close: Vec<_> = names().into_iter().filter(|n| fold(n).contains(&word)).take(5).collect();
    if close.is_empty() {
        bail!("no theme named {spec:?}; run `svhs themes` for the list");
    }
    bail!("no theme named {spec:?}; did you mean {}?", close.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_theme_loads() {
        let names = names();
        assert!(names.len() > 300);
        for n in names {
            find(&n).unwrap_or_else(|e| panic!("{n}: {e}"));
        }
    }

    #[test]
    fn lookup_is_forgiving_and_suggests() {
        assert_eq!(find("catppuccin-mocha").unwrap(), find("Catppuccin Mocha").unwrap());
        assert!(find("Catppuccin Moca").unwrap_err().to_string().contains("Catppuccin Mocha"));
    }

    #[test]
    fn json_colors_are_validated() {
        assert_eq!(find(r##"{"background":"#ABCDEF"}"##).unwrap().background, "#abcdef");
        assert!(find(r#"{"background":"red;}</style>"}"#).is_err());
    }
}
