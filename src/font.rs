//! Fonts embedded in the SVG, cut down to the characters it uses.

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use font_subset::Font;
use std::collections::BTreeSet;
use std::path::PathBuf;

const REGULAR: &[u8] = include_bytes!("../assets/JetBrainsMonoNL-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/JetBrainsMonoNL-Bold.ttf");

/// Advance width of the bundled font, in em.
pub const ADVANCE: f64 = 0.6;
pub const ASCENT: f64 = 1.02;
pub const HEIGHT: f64 = 1.32;

pub struct Fonts {
    /// Fonts named in the tape, tried before the bundled one.
    extra: Vec<(PathBuf, Vec<u8>)>,
    base: BTreeSet<char>,
}

fn open(bytes: &[u8]) -> Result<Font<'_>> {
    Font::opentype(bytes).map_err(|e| anyhow!("{e}"))
}

fn covered(font: &Font<'_>) -> BTreeSet<char> {
    font.char_ranges().flatten().collect()
}

fn subset(bytes: &[u8], chars: &BTreeSet<char>) -> Result<String> {
    let font = open(bytes)?;
    let small = font.subset(chars).map_err(|e| anyhow!("{e}"))?;
    Ok(STANDARD.encode(small.to_woff2()))
}

impl Fonts {
    pub fn load(paths: &[PathBuf]) -> Result<Fonts> {
        let mut extra = Vec::new();
        for p in paths {
            let bytes = std::fs::read(p).with_context(|| format!("could not read {}", p.display()))?;
            let font = open(&bytes).with_context(|| format!("could not use {}", p.display()))?;
            let allowed = font.permissions();
            if !allowed.embedding.is_lenient() || !allowed.allow_subsetting {
                bail!("the license of {} does not allow embedding it", p.display());
            }
            extra.push((p.clone(), bytes));
        }
        Ok(Fonts { extra, base: covered(&open(REGULAR)?) })
    }

    /// Whether `c` comes from the bundled font, so it is exactly one cell wide.
    pub fn is_bundled(&self, c: char) -> bool {
        self.base.contains(&c)
    }

    /// The `@font-face` rules and the names to use, for the given characters.
    pub fn css(&self, regular: &BTreeSet<char>, bold: &BTreeSet<char>) -> Result<(String, String)> {
        let mut css = String::new();
        let mut names = String::new();
        let mut face = |name: &str, weight: &str, data: String| {
            css +=
                &format!("@font-face{{font-family:{name};{weight}src:url(data:font/woff2;base64,{data})}}");
        };
        let has = |font: &Font<'_>, set: &BTreeSet<char>| -> BTreeSet<char> {
            set.iter().copied().filter(|c| font.contains_char(*c)).collect()
        };
        for weight in ["", "font-weight:700;"] {
            let (bytes, set) = if weight.is_empty() { (REGULAR, regular) } else { (BOLD, bold) };
            let mut chars = has(&open(bytes)?, set);
            if !chars.is_empty() {
                // A space from a fallback font would push the rest of the line off the grid.
                chars.insert(' ');
                face("svhs", weight, subset(bytes, &chars)?);
            }
        }
        names += "svhs";
        // What the bundled font has stays in the bundled font, on the grid.
        let rest: BTreeSet<char> = regular.union(bold).copied().filter(|c| !self.is_bundled(*c)).collect();
        for (i, (path, bytes)) in self.extra.iter().enumerate() {
            let chars = has(&open(bytes)?, &rest);
            if !chars.is_empty() {
                let data =
                    subset(bytes, &chars).with_context(|| format!("could not subset {}", path.display()))?;
                face(&format!("svhs{i}"), "", data);
                names += &format!(",svhs{i}");
            }
        }
        Ok((css, names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_only_what_is_used() {
        let f = Fonts::load(&[]).unwrap();
        let set = |s: &str| s.chars().collect::<BTreeSet<_>>();
        let (small, names) = f.css(&set("abc"), &set("")).unwrap();
        let (large, _) = f.css(&set("abcdefghijklmnopqrstuvwxyz"), &set("bold")).unwrap();
        assert_eq!(small.matches("@font-face").count(), 1);
        assert_eq!(large.matches("@font-face").count(), 2);
        assert!(small.len() < 2500, "{}", small.len());
        assert!(large.len() < 9000, "{}", large.len());
        assert_eq!(names, "svhs");
    }

    #[test]
    fn coverage() {
        let f = Fonts::load(&[]).unwrap();
        assert!(f.is_bundled('a') && f.is_bundled('é') && f.is_bundled('Ж'));
        assert!(!f.is_bundled('界') && !f.is_bundled('🎉'));
    }
}
