//! The Field Guide look (DESIGN.md) for the pages rendered in Rust: the
//! landing page, the small sign-in and error pages, and the two third-party
//! viewers (the API reference and GraphiQL). The console and the dev portal
//! have the same tokens in `ui/styles.css`; `page_tests.rs` keeps the two
//! equal and checks the contrast.

use crate::landing::html_escape;

/// The light tokens (the values of `ui/styles.css`).
pub const LIGHT: &str =
    "color-scheme:light;--bg:#faf7f0;--surface:#fffdf8;--surface-2:#f3ede0;--surface-3:#eae2d2;\
--border:#ded6c6;--border-strong:#c6bca9;--border-input:#8c8270;\
--text:#1a1917;--text-2:#55594f;--text-3:#666a5e;--label:#5b684b;\
--accent:#b7410e;--accent-hover:#9a360b;--accent-soft:#f6e8de;--accent-text:#fffdf8;\
--ok:#2f6b3a;--warn:#8a5a00;--err:#a32d26;--err-soft:#f6e0db;--info:#3d5a73;--violet:#72465f;\
--code-bg:#f3ede0;--j-num:#9a360b;";

/// The dark tokens.
pub const DARK: &str =
    "color-scheme:dark;--bg:#171512;--surface:#211e1a;--surface-2:#2a2621;--surface-3:#332e28;\
--border:#3a342c;--border-strong:#4c453b;--border-input:#857a6b;\
--text:#f1ebdd;--text-2:#b8afa0;--text-3:#9e9587;--label:#a9b39a;\
--accent:#e2703f;--accent-hover:#ee8a5e;--accent-soft:#3a2218;--accent-text:#171512;\
--ok:#7cc48a;--warn:#e0b15a;--err:#f08a80;--err-soft:#3a1c19;--info:#9db8cf;--violet:#cfa6bc;\
--code-bg:#1d1a17;--j-num:#ee8a5e;";

const FAMILIES: &str = "--font:\"Public Sans\",system-ui,-apple-system,\"Segoe UI\",sans-serif;\
--font-display:\"Source Serif 4\",\"Iowan Old Style\",Georgia,serif;\
--mono:\"JetBrains Mono\",ui-monospace,SFMono-Regular,Menlo,monospace;";

/// The mark of `ui/favicon.svg`, inline: a page shows it without a request.
pub const MARK: &str = "<svg class=\"mark\" xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 32 32\" aria-hidden=\"true\">\
<rect width=\"32\" height=\"32\" rx=\"6\" fill=\"#B7410E\"/>\
<path d=\"M8 10.5h16M8 16h10M8 21.5h13\" stroke=\"#FAF7F0\" stroke-width=\"2.6\" stroke-linecap=\"round\"/>\
<circle cx=\"22.5\" cy=\"16\" r=\"2.2\" fill=\"#F3D9C6\"/></svg>";

/// The Content-Security-Policy of a small page: no script, and nothing but
/// the instance's own fonts and icon.
macro_rules! small_page_csp {
    ($($more:literal)?) => {
        concat!(
            "default-src 'none'; style-src 'unsafe-inline'; font-src 'self'; img-src 'self'",
            $($more)?
        )
    };
}
pub(crate) use small_page_csp;

/// The `@font-face` rules. `ui` is where the console's files are, relative to
/// the page (`ui/`, `../ui/`), so a gateway's path prefix keeps working.
fn font_faces(ui: &str) -> String {
    [
        ("Public Sans", "100 900", "public-sans"),
        ("Source Serif 4", "200 900", "source-serif-4"),
        ("JetBrains Mono", "100 800", "jetbrains-mono"),
    ]
    .iter()
    .map(|(family, weight, file)| {
        format!(
            "@font-face{{font-family:\"{family}\";font-style:normal;font-weight:{weight};\
             font-display:swap;src:url(\"{ui}fonts/{file}.woff2\") format(\"woff2\")}}\n"
        )
    })
    .collect()
}

/// Fonts and tokens of a page that follows the reader's light or dark
/// setting. Without `ui` (a page served by something else than the instance)
/// the fonts are the reader's own.
pub fn base_css(ui: Option<&str>) -> String {
    format!(
        "{}:root{{{LIGHT}{FAMILIES}}}\n@media (prefers-color-scheme:dark){{:root{{{DARK}}}}}\n",
        ui.map(font_faces).unwrap_or_default()
    )
}

/// The icon and the colour scheme, for the `<head>`.
pub fn head_links(ui: Option<&str>) -> String {
    let icon = ui
        .map(|ui| format!("<link rel=\"icon\" href=\"{ui}favicon.svg\" type=\"image/svg+xml\">"))
        .unwrap_or_default();
    format!("<meta name=\"color-scheme\" content=\"light dark\">{icon}")
}

const SMALL_STYLE: &str = "*{box-sizing:border-box}\
body{margin:0;padding:clamp(24px,10vh,96px) 16px 32px;background:var(--bg);color:var(--text);font:15px/1.5 var(--font)}\
.sheet{max-width:440px;margin:0 auto}\
.brand{display:flex;align-items:center;gap:9px;margin:0 0 14px;font:600 20px/1.25 var(--font-display)}\
.mark{width:28px;height:28px;flex:none}\
main{padding:24px;border:1px solid var(--border);border-radius:4px;background:var(--surface);overflow-wrap:anywhere}\
h1{margin:0 0 12px;font:600 26px/1.25 var(--font-display);letter-spacing:-.01em}\
p{margin:0 0 14px}main>:last-child{margin-bottom:0}\
a{color:var(--accent);text-decoration:none}a:hover{text-decoration:underline}\
:focus-visible{outline:2px solid var(--accent);outline-offset:2px;border-radius:3px}\
label{display:block;margin:0 0 4px;color:var(--label);font-size:12px;font-weight:600;letter-spacing:.08em;text-transform:uppercase}\
input{display:block;width:100%;height:38px;margin:0 0 14px;padding:0 10px;border:1px solid var(--border-input);border-radius:3px;background:var(--surface);color:var(--text);font:15px var(--font)}\
.actions{display:flex;gap:10px;margin:20px 0}\
button,.btn{display:inline-block;padding:8px 16px;border:1px solid var(--border-strong);border-radius:3px;background:transparent;color:var(--text);font:550 14px/20px var(--font);cursor:pointer}\
button:hover{background:var(--surface-3)}.btn:hover{text-decoration:none}\
.primary{border-color:var(--accent);background:var(--accent);color:var(--accent-text)}\
.primary:hover{border-color:var(--accent-hover);background:var(--accent-hover)}\
.err{padding:10px 12px;border-radius:3px;background:var(--err-soft);color:var(--err)}\
.meta{color:var(--text-2);font-size:14px}\
code{padding:1px 4px;border-radius:3px;background:var(--code-bg);font:13px var(--mono);font-variant-ligatures:none}";

/// A small page: the brand and one sheet with a heading. `title` and
/// `heading` are escaped here; `body` is HTML the caller has escaped.
pub fn small(ui: Option<&str>, title: &str, heading: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         {}<title>{}</title>\
         <style>{}{SMALL_STYLE}</style></head><body><div class=\"sheet\">\
         <div class=\"brand\">{MARK}Rustybin</div>\
         <main><h1>{}</h1>{body}</main></div></body></html>",
        head_links(ui),
        html_escape(title),
        base_css(ui),
        html_escape(heading),
    )
}

/// The API reference viewer (Scalar) in the tokens. The viewer has its own
/// light and dark switch, a class on the body.
pub fn reference_css(ui: &str) -> String {
    format!(
        "{}body.light-mode{{{LIGHT}}}\nbody.dark-mode{{{DARK}}}\n\
         body.light-mode,body.dark-mode{{{FAMILIES}\
         --scalar-font:var(--font);--scalar-font-code:var(--mono);\
         --scalar-radius:3px;--scalar-radius-lg:4px;--scalar-radius-xl:4px;\
         --scalar-background-1:var(--bg);--scalar-background-2:var(--surface-2);--scalar-background-3:var(--surface-3);\
         --scalar-background-accent:var(--accent-soft);--scalar-border-color:var(--border);\
         --scalar-color-1:var(--text);--scalar-color-2:var(--text-2);--scalar-color-3:var(--text-3);\
         --scalar-color-accent:var(--accent);--scalar-link-color:var(--accent);\
         --scalar-color-green:var(--ok);--scalar-color-red:var(--err);--scalar-color-yellow:var(--warn);\
         --scalar-color-orange:var(--warn);--scalar-color-blue:var(--info);--scalar-color-purple:var(--violet);\
         --scalar-button-1:var(--accent);--scalar-button-1-hover:var(--accent-hover);--scalar-button-1-color:var(--accent-text);\
         --scalar-sidebar-background-1:var(--surface-2);--scalar-sidebar-border-color:var(--border);\
         --scalar-sidebar-color-1:var(--text);--scalar-sidebar-color-2:var(--text-2);\
         --scalar-sidebar-color-active:var(--accent);--scalar-sidebar-item-active-background:var(--accent-soft);\
         --scalar-sidebar-item-hover-background:var(--surface-3);--scalar-sidebar-search-background:var(--surface);\
         --scalar-sidebar-search-border-color:var(--border-input);--scalar-sidebar-search-color:var(--text-3)}}\n\
         h1.section-header,h2.section-header,.section-header-label{{font-family:var(--font-display)}}\n",
        font_faces(ui)
    )
}

/// GraphiQL's colours are parts of `hsl()`: (its name, the token, light, dark).
const GRAPHIQL: &[(&str, &str, &str, &str)] = &[
    ("primary", "accent", "18, 86%, 39%", "18, 74%, 57%"),
    ("secondary", "label", "87, 16%, 35%", "84, 14%, 65%"),
    ("tertiary", "violet", "326, 24%, 36%", "328, 30%, 73%"),
    ("info", "info", "208, 31%, 35%", "208, 34%, 71%"),
    ("success", "ok", "131, 39%, 30%", "132, 38%, 63%"),
    ("warning", "warn", "39, 100%, 27%", "39, 68%, 62%"),
    ("error", "err", "3, 62%, 39%", "5, 79%, 72%"),
    ("neutral", "text", "40, 6%, 10%", "42, 42%, 91%"),
    ("base", "surface", "43, 100%, 99%", "34, 12%, 12%"),
];

/// GraphiQL in the tokens, after its own stylesheet. It sets its variables on
/// each of its roots, so this does too.
pub fn graphiql_css(ui: &str) -> String {
    let on = |body: &str, declarations: &str| {
        let roots: Vec<String> = [
            ".graphiql-container",
            ".CodeMirror-info",
            ".CodeMirror-lint-tooltip",
            ".graphiql-dialog",
            ".graphiql-dialog-overlay",
            ".graphiql-tooltip",
            "[data-radix-popper-content-wrapper]",
        ]
        .iter()
        .map(|root| format!("{body}{root}"))
        .collect();
        format!("{}{{{declarations}}}", roots.join(","))
    };
    let colours = |dark: bool| -> String {
        GRAPHIQL
            .iter()
            .map(|(name, _, light, night)| {
                format!("--color-{name}:{};", if dark { night } else { light })
            })
            .collect()
    };
    let shared = "--font-family:\"Public Sans\",system-ui,sans-serif;\
        --font-family-mono:\"JetBrains Mono\",ui-monospace,monospace;--alpha-tertiary:.7;--alpha-background-light:.04;\
        --border-radius-8:4px;--border-radius-12:4px;";
    format!(
        "{}{}\n@media (prefers-color-scheme:dark){{{}}}\n{}\n.graphiql-logo em{{font-style:normal}}\n",
        font_faces(ui),
        on("", &format!("{shared}{}", colours(false))),
        on("body:not(.graphiql-light) ", &colours(true)),
        on("body.graphiql-dark ", &colours(true)),
    )
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
