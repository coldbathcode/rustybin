//! The dev portal's look (`ui-portal/portal.css` over `ui/styles.css`): both
//! dark blocks agree, and each accent an owner can choose passes WCAG AA on
//! the paper grounds in both themes. Rust, the default, is the tokens' own.

use super::api::PORTAL_ASSETS;
use super::ACCENTS;
use crate::ui::console_theme::{block_of, contrast, dark, light, no_own_colours, GROUNDS};

fn css() -> &'static str {
    let (_, bytes) = PORTAL_ASSETS
        .iter()
        .find(|(p, _)| *p == "portal.css")
        .expect("portal.css is embedded");
    std::str::from_utf8(bytes).expect("UTF-8")
}

#[test]
fn every_accent_passes_in_both_themes() {
    let css = css();
    assert!(!css.contains("data-accent=\"rust\""), "rust is the tokens'");
    for accent in ACCENTS {
        let mut themes = [("light", light()), ("dark", dark())];
        if *accent != "rust" {
            let day = block_of(css, &format!("\n:root[data-accent=\"{accent}\"] {{"));
            let system = block_of(
                css,
                &format!("\n  :root[data-accent=\"{accent}\"]:not([data-theme=\"light\"]) {{"),
            );
            let pinned = block_of(
                css,
                &format!("\n:root[data-theme=\"dark\"][data-accent=\"{accent}\"] {{"),
            );
            assert_eq!(system, pinned, "{accent}: the two dark blocks");
            assert_eq!((day.len(), pinned.len()), (3, 4), "{accent}");
            themes[0].1.extend(day);
            themes[1].1.extend(pinned);
        }
        for (theme, t) in &themes {
            let check = |fg: &str, bg: &str, least: f64| {
                let got = contrast(&t[fg], &t[bg]);
                assert!(
                    got >= least,
                    "{accent}, {theme}: --{fg} on --{bg} is {got:.2}"
                );
            };
            for ground in GROUNDS {
                check("accent", ground, 4.5);
            }
            check("accent", "accent-soft", 4.5);
            check("accent-text", "accent", 4.5);
            check("accent-text", "accent-hover", 4.5);
            check("text", "accent-soft", 7.0);
            check("text-2", "accent-soft", 4.5);
            check("text-3", "accent-soft", 4.5);
        }
    }
}

#[test]
fn only_the_accents_name_a_colour() {
    let css = css();
    no_own_colours(&css[css.find("body { background").expect("the first rule")..]);
    assert!(!css.contains("@import") && !css.contains("url("));
}
