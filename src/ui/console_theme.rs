//! The console's look (`ui/styles.css`, DESIGN.md section 2): both dark blocks
//! agree, every pairing of text and ground the console uses passes WCAG AA in
//! both themes, the old blue and cool greys stay out, and the fonts are
//! embedded with their licences and come from nowhere else.

use std::collections::BTreeMap;

use super::UI_ASSETS;

pub(crate) type Tokens = BTreeMap<String, String>;

pub(crate) fn asset(path: &str) -> &'static [u8] {
    UI_ASSETS
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, bytes)| *bytes)
        .unwrap_or_else(|| panic!("ui/{path} is not embedded"))
}

fn css() -> &'static str {
    std::str::from_utf8(asset("styles.css")).expect("UTF-8")
}

/// The custom properties of the first rule that follows `selector`.
fn block(selector: &str) -> Tokens {
    block_of(css(), selector)
}

pub(crate) fn block_of(css: &str, selector: &str) -> Tokens {
    let at = css.find(selector).unwrap_or_else(|| panic!("{selector}"));
    let body = &css[at + selector.len()..];
    let body = &body[..body.find('}').expect("a closed block")];
    declarations(body)
}

/// The custom properties of a rule's body.
pub(crate) fn declarations(body: &str) -> Tokens {
    body.split(';')
        .filter_map(|line| line.trim().strip_prefix("--")?.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect()
}

pub(crate) fn light() -> Tokens {
    block("\n:root {")
}

fn dark_system() -> Tokens {
    block("\n  :root:not([data-theme=\"light\"]) {")
}

fn dark_pinned() -> Tokens {
    block("\n:root[data-theme=\"dark\"] {")
}

/// The light tokens with the dark ones over them, as the browser resolves them.
pub(crate) fn dark() -> Tokens {
    let mut tokens = light();
    tokens.extend(dark_pinned());
    tokens
}

pub(crate) fn rgb(hex: &str) -> [f64; 3] {
    let digits = hex.strip_prefix('#').unwrap_or_else(|| panic!("{hex}"));
    assert_eq!(digits.len(), 6, "{hex}");
    [0, 2, 4].map(|i| {
        let part = u8::from_str_radix(&digits[i..i + 2], 16).expect("hex digits");
        f64::from(part) / 255.0
    })
}

/// WCAG 2.2 relative luminance.
fn luminance(hex: &str) -> f64 {
    let [r, g, b] = rgb(hex).map(|c| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(crate) fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The grounds text sits on: the page, cards, the sidebar and table heads.
pub(crate) const GROUNDS: &[&str] = &["bg", "surface", "surface-2"];

/// (foreground, grounds, least contrast): 4.5 for text, 3 for the edge of a
/// field and for marks, 7 for body text.
const PAIRS: &[(&str, &[&str], f64)] = &[
    ("text", GROUNDS, 7.0),
    (
        "text",
        &[
            "surface-3",
            "code-bg",
            "accent-soft",
            "ok-soft",
            "warn-soft",
            "err-soft",
            "info-soft",
            "violet-soft",
            "hl",
            "diff-add",
            "diff-del",
        ],
        7.0,
    ),
    ("text-2", GROUNDS, 4.5),
    (
        "text-2",
        &[
            "surface-3",
            "accent-soft",
            "ok-soft",
            "warn-soft",
            "err-soft",
            "info-soft",
            "violet-soft",
            "hl",
            "diff-add",
            "diff-del",
        ],
        4.5,
    ),
    ("text-3", GROUNDS, 4.5),
    ("text-3", &["accent-soft"], 4.5),
    ("label", GROUNDS, 4.5),
    ("accent", GROUNDS, 4.5),
    ("accent", &["accent-soft"], 4.5),
    ("accent-text", &["accent", "accent-hover"], 4.5),
    ("ok", GROUNDS, 4.5),
    ("ok", &["ok-soft"], 4.5),
    ("warn", GROUNDS, 4.5),
    ("warn", &["warn-soft", "hl"], 4.5),
    ("err", GROUNDS, 4.5),
    ("err", &["err-soft"], 4.5),
    ("info", GROUNDS, 4.5),
    ("info", &["info-soft"], 4.5),
    ("violet", GROUNDS, 4.5),
    ("violet", &["violet-soft"], 4.5),
    // An error toast, and any toast or chart tip.
    ("surface", &["err"], 4.5),
    ("bg", &["text"], 4.5),
    // JSON and XML in a payload viewer.
    ("j-key", &["code-bg"], 4.5),
    ("j-str", &["code-bg"], 4.5),
    ("j-num", &["code-bg"], 4.5),
    ("j-bool", &["code-bg"], 4.5),
    ("j-null", &["code-bg"], 4.5),
    // The edge of a field, a switch that is on, and the marks of a chart.
    ("border-input", GROUNDS, 3.0),
    ("surface", &["ok"], 3.0),
    ("status-good", &["surface"], 3.0),
    ("status-warning", &["surface"], 3.0),
    ("status-critical", &["surface"], 3.0),
    ("status-none", &["surface"], 3.0),
];

#[test]
fn both_dark_blocks_hold_the_same_values() {
    let dark = dark_pinned();
    assert_eq!(dark_system(), dark);
    let light = light();
    for name in dark.keys() {
        assert!(light.contains_key(name), "--{name} has no light value");
    }
    // Every colour of the light theme has a dark one.
    for (name, value) in &light {
        assert!(
            !value.starts_with('#') || dark.contains_key(name),
            "--{name} has no dark value"
        );
    }
}

#[test]
fn every_pairing_passes_in_both_themes() {
    let mut failures = Vec::new();
    for (theme, tokens) in [("light", light()), ("dark", dark())] {
        for (fg, grounds, least) in PAIRS {
            for bg in *grounds {
                let got = contrast(&tokens[*fg], &tokens[*bg]);
                if got < *least {
                    failures.push(format!(
                        "{theme}: --{fg} on --{bg} is {got:.2}, not {least}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The palette's colours are close in lightness, so the order keeps
/// neighbours apart as far as it can; charts also give each series a dash.
#[test]
fn neighbouring_chart_series_differ() {
    for tokens in [light(), dark()] {
        for i in 1..6 {
            let (a, b) = (format!("series-{i}"), format!("series-{}", i + 1));
            let got = contrast(&tokens[&a], &tokens[&b]);
            assert!(got >= 1.1, "--{a} and --{b}: {got:.2}");
        }
    }
}

/// Fails when a rule names a colour instead of a token.
pub(crate) fn no_own_colours(rules: &str) {
    for (n, line) in rules.lines().enumerate() {
        let own = line.contains("rgb(")
            || line.contains("rgba(")
            || line.contains("hsl(")
            || line.split('#').skip(1).any(|after| {
                let hex = after.chars().take_while(char::is_ascii_hexdigit).count();
                let next = after.chars().nth(hex);
                matches!(hex, 3 | 4 | 6 | 8) && matches!(next, Some(';' | ' ' | ',' | ')') | None)
            });
        assert!(!own, "rule line {}: {line}", n + 1);
    }
}

#[test]
fn colours_are_tokens_and_the_old_palette_is_gone() {
    let css = css();
    // After the token blocks no rule names a colour of its own.
    no_own_colours(&css[css.find("* { box-sizing").expect("the first rule")..]);
    for (path, bytes) in UI_ASSETS.iter().filter(|(p, _)| !p.ends_with(".woff2")) {
        no_old_palette(&format!("ui/{path}"), &String::from_utf8_lossy(bytes));
    }
}

/// The old blue and cool greys, of the console and of the landing page.
pub(crate) fn no_old_palette(name: &str, text: &str) {
    let old = [
        "2858d6", "1f47b3", "e8eefc", "5b8cff", "7aa2ff", "1d2a48", // blue
        "f4f5f7", "eef0f4", "dde1e7", "c5ccd6", "f8f9fb", "f6f7f9", // light greys
        "0e1116", "161a21", "1b2029", "232935", "2c3340", "3a4352", // dark greys
        "0969da", "4493f8", "1f2328", "f6f8fa", "0d1117", "151b23", // the landing page's
    ];
    let text = text.to_lowercase();
    for hex in old {
        assert!(!text.contains(&format!("#{hex}")), "{name}: #{hex}");
    }
}

#[test]
fn fonts_are_embedded_with_their_licences() {
    let css = css();
    for (family, file, licence) in [
        ("Public Sans", "public-sans", "OFL-PublicSans.txt"),
        ("Source Serif 4", "source-serif-4", "OFL-SourceSerif4.txt"),
        ("JetBrains Mono", "jetbrains-mono", "OFL-JetBrainsMono.txt"),
    ] {
        let path = format!("fonts/{file}.woff2");
        assert!(css.contains(&format!("font-family: \"{family}\"")));
        assert!(css.contains(&format!("url(\"{path}\")")));
        assert!(asset(&path).starts_with(b"wOF2"), "{path}");
        let text = String::from_utf8_lossy(asset(&format!("fonts/{licence}")));
        assert!(text.contains("SIL Open Font License, Version 1.1"));
    }
    // Every address in the stylesheet is a file of the console.
    for part in css.split("url(").skip(1) {
        let url = part.split(')').next().unwrap_or("").trim_matches('"');
        asset(url);
    }
    assert!(!css.contains("@import"));
}
