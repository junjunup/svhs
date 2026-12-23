//! Detects demos whose output no longer matches what the program prints.
//!
//! Every SVG carries the text of the screens it shows. `svhs check` plays the
//! tape again and compares.

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{Value, json};
use similar::TextDiff;

type Screens = Vec<Vec<String>>;

/// Stores each screen as the lines that differ from the one before.
pub fn pack(screens: &[Vec<String>]) -> String {
    let mut last: &[String] = &[];
    let mut out = Vec::new();
    for s in screens {
        let changed: Vec<Value> =
            (0..s.len()).filter(|&y| last.get(y) != Some(&s[y])).map(|y| json!([y, s[y]])).collect();
        out.push(json!([s.len(), changed]));
        last = s;
    }
    json!({"v": 1, "screens": out}).to_string()
}

fn unpack(text: &str) -> Option<Screens> {
    let v: Value = serde_json::from_str(text).ok()?;
    let mut screen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for s in v["screens"].as_array()? {
        screen.resize(usize::try_from(s[0].as_u64()?).ok().filter(|n| *n <= 10_000)?, String::new());
        for change in s[1].as_array()? {
            *screen.get_mut(change[0].as_u64()? as usize)? = change[1].as_str()?.to_string();
        }
        out.push(screen.clone());
    }
    Some(out)
}

fn stored(svg: &str) -> Option<Screens> {
    let (_, rest) = svg.split_once("<metadata id=\"svhs\">")?;
    let (text, _) = rest.split_once("</metadata>")?;
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
    unpack(&text)
}

fn flatten(screens: &[Vec<String>], ignore: &[Regex]) -> String {
    let mut out: Vec<String> = Vec::new();
    for s in screens {
        let mut text = s.join("\n");
        for re in ignore {
            text = re.replace_all(&text, "…").into_owned();
        }
        if out.last() != Some(&text) {
            out.push(text);
        }
    }
    out.join("\n────\n") + "\n"
}

/// The difference between the stored and the new screens, or `None` if they agree.
pub fn compare(svg: &str, new: &[Vec<String>], ignore: &[String]) -> Result<Option<String>> {
    let old = stored(svg).context("it was not made by svhs, or by a version without `check`")?;
    let ignore = ignore.iter().map(|p| Regex::new(p)).collect::<Result<Vec<_>, _>>()?;
    let (old, new) = (flatten(&old, &ignore), flatten(new, &ignore));
    if old == new {
        return Ok(None);
    }
    let diff = TextDiff::from_lines(&old, &new);
    Ok(Some(diff.unified_diff().context_radius(2).header("in the SVG", "now").to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens(s: &[&str]) -> Screens {
        s.iter().map(|s| s.lines().map(String::from).collect()).collect()
    }
    fn svg(s: &Screens) -> String {
        let t = pack(s).replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
        format!("<svg><metadata id=\"svhs\">{t}</metadata></svg>")
    }

    #[test]
    fn packing_round_trips() {
        let s = screens(&["> a", "> a\n<b> & \"c\"", "> x", "1\n2\n3"]);
        assert_eq!(unpack(&pack(&s)), Some(s.clone()));
        assert_eq!(compare(&svg(&s), &s, &[]).unwrap(), None);
    }

    #[test]
    fn differences_are_shown_unless_ignored() {
        let (old, new) = (screens(&["done in 12ms"]), screens(&["done in 9ms"]));
        let d = compare(&svg(&old), &new, &[]).unwrap().unwrap();
        assert!(d.contains("-done in 12ms") && d.contains("+done in 9ms"), "{d}");
        assert_eq!(compare(&svg(&old), &new, &[r"\d+ms".into()]).unwrap(), None);
    }

    #[test]
    fn foreign_files_are_an_error() {
        assert!(compare("<svg/>", &[], &[]).is_err());
    }
}
