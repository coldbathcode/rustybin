//! The pages rendered in Rust: their tokens are the console's, every pairing
//! passes WCAG AA in both themes, no page names a colour of its own, and
//! nothing but the two third-party viewers comes from another site.

use super::*;
use crate::test_support::{body_string, get_request, module_app, test_config};
use crate::ui::console_theme::{
    asset, contrast, dark, declarations, light, no_old_palette, no_own_colours, rgb, Tokens,
};
use tower::ServiceExt;

fn themes() -> [(&'static str, Tokens); 2] {
    let light = declarations(LIGHT);
    let mut night = light.clone();
    night.extend(declarations(DARK));
    [("light", light), ("dark", night)]
}

#[test]
fn the_tokens_are_the_consoles() {
    let [(_, ours_light), (_, ours_dark)] = themes();
    assert_eq!(
        ours_light.keys().collect::<Vec<_>>(),
        declarations(DARK).keys().collect::<Vec<_>>(),
        "a token without a light or a dark value"
    );
    for (theme, ours, console) in [("light", ours_light, light()), ("dark", ours_dark, dark())] {
        for (name, value) in &ours {
            assert_eq!(Some(value), console.get(name), "{theme}: --{name}");
        }
    }
    let console = light();
    for (name, value) in declarations(FAMILIES) {
        let spaced = console[&name].replace(", ", ",");
        assert_eq!(value, spaced, "--{name}");
    }
}

/// (foreground, grounds, least contrast) of the landing page and the small
/// pages.
const PAIRS: &[(&str, &[&str], f64)] = &[
    (
        "text",
        &["bg", "surface", "surface-2", "surface-3", "code-bg"],
        7.0,
    ),
    ("text-2", &["bg", "surface", "surface-2"], 4.5),
    ("text-3", &["bg", "surface", "surface-2"], 4.5),
    ("label", &["bg", "surface", "surface-2"], 4.5),
    (
        "accent",
        &["bg", "surface", "surface-2", "accent-soft"],
        4.5,
    ),
    ("accent-text", &["accent", "accent-hover"], 4.5),
    ("err", &["err-soft"], 4.5),
    // Method labels and paths, on a row and on the row under the pointer.
    ("ok", &["bg", "surface-2"], 4.5),
    ("warn", &["bg", "surface-2"], 4.5),
    ("err", &["bg", "surface-2"], 4.5),
    ("info", &["bg", "surface-2"], 4.5),
    ("violet", &["bg", "surface-2"], 4.5),
    ("j-num", &["bg", "surface-2"], 4.5),
    ("border-input", &["bg", "surface", "surface-2"], 3.0),
];

#[test]
fn every_pairing_passes_in_both_themes() {
    for (theme, tokens) in themes() {
        for (fg, grounds, least) in PAIRS {
            for bg in *grounds {
                let got = contrast(&tokens[*fg], &tokens[*bg]);
                assert!(got >= *least, "{theme}: --{fg} on --{bg} is {got:.2}");
            }
        }
    }
}

/// Every token a style uses is one the page has.
fn uses_known_tokens(css: &str) {
    let known = declarations(&css.replace(['{', '}'], ";"));
    for part in css.split("var(--").skip(1) {
        let name = part.split([')', ',']).next().unwrap_or("");
        assert!(known.contains_key(name), "--{name} is not defined");
    }
}

fn style_of(html: &str) -> &str {
    let from = html.find("<style>").expect("a style") + "<style>".len();
    &html[from..from + html[from..].find("</style>").expect("an end")]
}

/// A page of the instance: tokens only, its fonts and icon from `ui`.
fn check_page(name: &str, html: &str, ui: &str) {
    let css = style_of(html);
    uses_known_tokens(css);
    no_old_palette(name, html);
    let rules = css.replace(LIGHT, "").replace(DARK, "").replace('}', "}\n");
    no_own_colours(&rules);
    for part in css.split("url(\"").skip(1) {
        let url = part.split('"').next().unwrap_or("");
        let file = url
            .strip_prefix(ui)
            .unwrap_or_else(|| panic!("{name}: {url}"));
        assert!(asset(file).starts_with(b"wOF2"), "{name}: {url}");
    }
    assert!(
        html.contains(&format!("<link rel=\"icon\" href=\"{ui}favicon.svg\"")),
        "{name}: the icon"
    );
    for remote in [
        "src=\"http",
        "url(http",
        "url(\"http",
        "@import",
        "<link rel=\"stylesheet\"",
    ] {
        assert!(!html.contains(remote), "{name}: {remote}");
    }
}

#[tokio::test]
async fn every_page_has_the_one_look() {
    check_page("landing", &crate::landing::render(&test_config()), "ui/");
    let login = "/oauth/authorize?response_type=code&client_id=rustybin\
                 &redirect_uri=http%3A%2F%2Flocalhost%3A3000%2Fcb&scope=openid";
    for uri in [login, "/oauth/authorize?client_id=nobody"] {
        let resp = module_app(crate::oidc::router)
            .oneshot(get_request(uri))
            .await
            .expect("response");
        let csp = resp.headers()["content-security-policy"].clone();
        assert_eq!(
            csp,
            "default-src 'none'; style-src 'unsafe-inline'; font-src 'self'; \
             img-src 'self'; frame-ancestors 'none'"
        );
        check_page(uri, &body_string(resp).await, "../ui/");
    }
    let page = small(Some("../../ui/"), "T", "H", "<p>b</p>");
    check_page("small", &page, "../../ui/");
}

/// The command line's page comes from the command line: no address in it.
#[test]
fn a_page_without_the_instance_asks_for_nothing() {
    let page = small(None, "<T>", "<H>", "<p>b</p>");
    assert!(!page.contains("url(") && !page.contains("href="));
    assert!(page.contains("<title>&lt;T&gt;</title>"));
    assert!(page.contains("<h1>&lt;H&gt;</h1>"));
    uses_known_tokens(style_of(&page));
}

#[test]
fn the_mark_is_the_favicon() {
    let icon = String::from_utf8_lossy(asset("favicon.svg"));
    let shapes = |svg: &str| svg[svg.find("<rect").expect("a tile")..].trim().to_string();
    assert_eq!(shapes(MARK), shapes(&icon));
}

#[test]
fn the_viewers_follow_the_tokens() {
    uses_known_tokens(&reference_css("ui/"));
    // GraphiQL takes hue, saturation and lightness, rounded: the same colour
    // within three steps of 255.
    let hsl = |parts: &str| -> [f64; 3] {
        let n: Vec<f64> = parts
            .split(", ")
            .map(|p| p.trim_end_matches('%').parse().expect("a number"))
            .collect();
        let (h, s, l) = (n[0], n[1] / 100.0, n[2] / 100.0);
        let a = s * l.min(1.0 - l);
        [0.0, 8.0, 4.0].map(|k: f64| {
            let k = (k + h / 30.0) % 12.0;
            l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        })
    };
    for (i, (theme, tokens)) in themes().iter().enumerate() {
        for (name, token, day, night) in GRAPHIQL {
            let ours = hsl([day, night][i]);
            let want = rgb(&tokens[*token]);
            for (a, b) in ours.iter().zip(want) {
                assert!(
                    (a - b).abs() * 255.0 < 3.5,
                    "{theme}: {name} is not --{token}"
                );
            }
        }
    }
}
