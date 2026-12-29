//! The documentation's look (`docs/theme/`): its tokens are the console's,
//! every pairing it uses passes WCAG AA in both themes, no rule names a colour
//! of its own, and the fonts and the icon are the console's files.

use super::console_theme::{
    asset, block_of, contrast, dark, light, no_old_palette, no_own_colours, Tokens, GROUNDS,
};
use std::path::{Path, PathBuf};

const CSS: &str = include_str!("../../docs/theme/rustybin.css");
const JS: &str = include_str!("../../docs/theme/rustybin.js");
const FONTS: &str = include_str!("../../docs/theme/fonts/fonts.css");

const LIGHT: &str = "\n.light, .rust {";
const DARK: &str = "\n.navy, .coal, .ayu {";
const MDBOOK: &str = "\n.light, .rust, .navy, .coal, .ayu {";

fn theme_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/theme")
}

/// A theme's block without the filters of mdBook's copy icon, which are no
/// token of the console.
fn tokens(selector: &str) -> Tokens {
    let mut tokens = block_of(CSS, selector);
    tokens.retain(|name, _| !name.starts_with("copy-button-filter"));
    tokens
}

#[test]
fn the_tokens_are_the_consoles() {
    let (day, night) = (tokens(LIGHT), tokens(DARK));
    assert_eq!(
        day.keys().collect::<Vec<_>>(),
        night.keys().collect::<Vec<_>>(),
        "a token without a light or a dark value"
    );
    assert!(day.len() > 20, "{day:?}");
    for (theme, ours, console) in [("light", day, light()), ("dark", night, dark())] {
        for (name, value) in &ours {
            assert_eq!(Some(value), console.get(name), "{theme}: --{name}");
        }
    }
    let (root, console) = (block_of(CSS, "\n:root {"), light());
    for name in [
        "font",
        "font-display",
        "mono",
        "radius",
        "radius-sm",
        "radius-lg",
    ] {
        assert_eq!(root[name], console[name], "--{name}");
    }
}

/// (foreground, grounds, least contrast): 4.5 for text, 3 for the edge of a
/// field, 7 for body text.
const PAIRS: &[(&str, &[&str], f64)] = &[
    ("text", GROUNDS, 7.0),
    // A menu row under the pointer, code, a search hit, a selection, a diff.
    (
        "text",
        &[
            "surface-3",
            "code-bg",
            "hl",
            "accent-soft",
            "diff-add",
            "diff-del",
        ],
        7.0,
    ),
    ("text-2", GROUNDS, 4.5),
    ("text-3", GROUNDS, 4.5),
    ("text-3", &["code-bg"], 4.5),
    ("label", GROUNDS, 4.5),
    ("warn", GROUNDS, 4.5),
    ("accent", GROUNDS, 4.5),
    // A link that holds code, and the page the sidebar marks.
    ("accent", &["code-bg", "accent-soft"], 4.5),
    ("accent-hover", GROUNDS, 4.5),
    ("accent-text", &["accent", "accent-hover"], 4.5),
    ("bg", &["text"], 4.5),
    ("j-key", &["code-bg"], 4.5),
    ("j-str", &["code-bg"], 4.5),
    ("j-num", &["code-bg"], 4.5),
    ("j-bool", &["code-bg"], 4.5),
    ("j-null", &["code-bg"], 4.5),
    ("border-input", GROUNDS, 3.0),
];

#[test]
fn every_pairing_passes_in_both_themes() {
    for (theme, tokens) in [("light", tokens(LIGHT)), ("dark", tokens(DARK))] {
        for (fg, grounds, least) in PAIRS {
            for bg in *grounds {
                let got = contrast(&tokens[*fg], &tokens[*bg]);
                assert!(got >= *least, "{theme}: --{fg} on --{bg} is {got:.2}");
            }
        }
    }
}

#[test]
fn only_the_tokens_name_a_colour() {
    // mdBook's variables and every rule after them use the tokens.
    no_own_colours(&CSS[CSS.find(MDBOOK).expect("mdBook's variables")..]);
    let mut known = block_of(CSS, "\n:root {");
    for selector in [LIGHT, DARK, MDBOOK] {
        known.extend(block_of(CSS, selector));
    }
    for part in CSS.split("var(--").skip(1) {
        let name = part.split([')', ',']).next().unwrap_or("");
        assert!(known.contains_key(name), "--{name} has no value");
    }
    no_old_palette("docs/theme/rustybin.css", CSS);
    // The docs' own reds, greens and greys from before the shared palette.
    for hex in [
        "a43d22", "f4ac88", "181c19", "121612", "fdfcf9", "f3f1ea", "deded3",
    ] {
        assert!(!CSS.contains(hex), "#{hex}");
    }
}

#[test]
fn the_fonts_and_the_icon_are_the_consoles() {
    for (family, file, licence) in [
        ("Public Sans", "public-sans", "OFL-PublicSans.txt"),
        ("Source Serif 4", "source-serif-4", "OFL-SourceSerif4.txt"),
        ("JetBrains Mono", "jetbrains-mono", "OFL-JetBrainsMono.txt"),
    ] {
        assert!(FONTS.contains(&format!("font-family: \"{family}\"")));
        let address = format!("url('{{{{ resource \"fonts/{file}.woff2\" }}}}')");
        assert!(FONTS.contains(&address), "{address}");
        for name in [format!("fonts/{file}.woff2"), format!("fonts/{licence}")] {
            let ours = std::fs::read(theme_dir().join(&name)).expect("a file of the docs' theme");
            assert!(
                ours == asset(&name),
                "docs/theme/{name} differs from ui/{name}"
            );
        }
    }
    let icon = std::fs::read(theme_dir().join("favicon.svg")).expect("the docs' icon");
    assert!(
        icon == asset("favicon.svg"),
        "docs/theme/favicon.svg differs"
    );
}

/// The built book is checked by `docs/tools/check_links.py`; this is the part
/// that is ours.
#[test]
fn nothing_comes_from_another_site() {
    for (name, text) in [
        ("rustybin.css", CSS),
        ("rustybin.js", JS),
        ("fonts.css", FONTS),
    ] {
        for found in [
            "http:", "https:", "@import", "url(//", "url('//", "url(\"//",
        ] {
            assert!(!text.contains(found), "docs/theme/{name}: {found}");
        }
    }
}
