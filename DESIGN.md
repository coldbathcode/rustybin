# Rustybin (open-source core) -- Design Specification (v2)

Companion to `BRAND.md`. Direction: **Field Guide v2**. Repository: `coldbathcode/rustybin`.

## 1. Surfaces in this repository

| Surface | Files | Today |
|---|---|---|
| Web console | `ui/index.html`, `ui/styles.css`, `ui/app.js`, `ui/views/*`, `ui/favicon.svg` | Neutral greys, blue `#2858D6` accent, system fonts, 8px radius |
| Landing page `/` | `src/landing.rs` (inline `STYLE`) | GitHub-like palette, blue `#0969da` |
| Docs | `docs/theme/rustybin.css`, `docs/theme/rustybin.js`, `docs/theme/fonts/`, `docs/book.toml`, `docs/theme/favicon.*` | The same tokens and fonts, light and dark. **This is the source of the identity.** |
| Dev portal `/portal` | `ui-portal/portal.css` over `ui/styles.css` | Console tokens; the owner picks the accent (rust by default) |
| Small sign-in and error pages | `src/page.rs`, used by `src/oidc.rs`, `src/sso/api.rs`, `src/control_oauth.rs` and `src/cli/commands.rs` | One sheet with the mark, console tokens |
| API reference and GraphiQL | `src/page.rs`, used by `src/openapi.rs` and `src/graphql.rs` | Third-party viewers with their variables set to the tokens |

## 2. Tokens

Use these names in `ui/styles.css`. They match the existing console token names so components keep working; only values change.

```css
/* Field Guide tokens -- light */
:root {
  color-scheme: light;
  --bg: #FAF7F0;
  --surface: #FFFDF8;
  --surface-2: #F3EDE0;
  --surface-3: #EAE2D2;
  --border: #DED6C6;
  --border-strong: #C6BCA9;
  --text: #1A1917;
  --text-2: #55594F;
  --text-3: #666A5E;
  --label: #5B684B;
  --border-input: #8C8270;    /* edge of a field or switch: 3:1 on every ground */

  --accent: #B7410E;          /* oxidised rust: primary action and links */
  --accent-hover: #9A360B;
  --accent-soft: #F6E8DE;
  --accent-text: #FFFDF8;
  --brand: #B7410E;
  --brand-soft: #F6E8DE;

  --ok: #2F6B3A;   --ok-soft: #E4EEDD;
  --warn: #8A5A00; --warn-soft: #F6EBCF;
  --err: #A32D26;  --err-soft: #F6E0DB;
  --info: #3D5A73; --info-soft: #E4EAEF;
  --violet: #72465F; --violet-soft: #F0E4EA; /* plum, between error and info */

  --hl: #F8EBC0;   --hl-border: #C08A2E;  /* highlighted and changed rows */
  --diff-add: #E0ECD8; --diff-del: #F6DDD7;

  --code-bg: #F3EDE0;
  --j-key: #3D5A73; --j-str: #2F6B3A; --j-num: #9A360B;
  --j-bool: #72465F; --j-null: #666A5E;   /* JSON and XML in payloads */

  --status-good: #4C8A58;     /* chart marks only, never text */
  --status-warning: #B07D22;
  --status-critical: #A32D26;
  --status-none: #55594F;     /* no answer */

  --focus: var(--accent);     /* follows the dev portal's chosen accent */
  --overlay: rgba(26, 25, 23, 0.45);

  --series-1: #B7410E;
  --series-2: #C08A2E;
  --series-3: #5B684B;
  --series-4: #6E6A60;
  --series-5: #3D5A73;
  --series-6: #8A5A3B;

  --radius: 4px;
  --radius-sm: 3px;
  --radius-lg: 6px;
  --shadow: none;             /* Field Guide uses rules, not shadows */
  --shadow-lg: 0 8px 24px rgba(26, 25, 23, 0.14); /* overlays only */

  --font: 'Public Sans', system-ui, -apple-system, 'Segoe UI', sans-serif;
  --font-display: 'Source Serif 4', 'Iowan Old Style', Georgia, serif;
  --mono: 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace;
}

/* Field Guide tokens -- dark */
@media (prefers-color-scheme: dark) {
  :root:not([data-theme='light']) {
    color-scheme: dark;
    --bg: #171512;
    --surface: #211E1A;
    --surface-2: #2A2621;
    --surface-3: #332E28;
    --border: #3A342C;
    --border-strong: #4C453B;
    --text: #F1EBDD;
    --text-2: #B8AFA0;
    --text-3: #9E9587;
    --label: #A9B39A;
    --border-input: #857A6B;
    --accent: #E2703F;
    --accent-hover: #EE8A5E;
    --accent-soft: #3A2218;
    --accent-text: #171512;
    --brand: #E2703F;
    --brand-soft: #3A2218;
    --ok: #7CC48A;   --ok-soft: #1B2E1F;
    --warn: #E0B15A; --warn-soft: #332912;
    --err: #F08A80;  --err-soft: #3A1C19;
    --info: #9DB8CF; --info-soft: #1C2833;
    --violet: #CFA6BC; --violet-soft: #33222C;
    --hl: #3D3212;   --hl-border: #A87F34;
    --diff-add: #1B2E1F; --diff-del: #3A1C19;
    --code-bg: #1D1A17;
    --j-key: #9DB8CF; --j-str: #7CC48A; --j-num: #EE8A5E;
    --j-bool: #CFA6BC; --j-null: #9E9587;
    --overlay: rgba(0, 0, 0, 0.55);
    --shadow-lg: 0 8px 24px rgba(0, 0, 0, 0.5);
    --status-good: #7CC48A; --status-warning: #E0B15A;
    --status-critical: #D9574B; --status-none: #B8AFA0;
    --series-1: #E2703F; --series-2: #E0B15A; --series-3: #A9B39A;
    --series-4: #9E9587; --series-5: #9DB8CF; --series-6: #C9A184;
  }
}
```

The console has a theme toggle, so the dark block is repeated under `:root[data-theme="dark"]`. `cargo test console_theme` (`src/ui/console_theme.rs`) fails when the two dark blocks differ, when a pairing the console uses drops below WCAG AA in either theme, or when a rule names a colour of its own.

Rules for using them:

- `--text-3` is for paper, cards and the sidebar. On `--surface-3` or a tint (`--err-soft`, `--info-soft` and the rest) secondary text is `--text-2`.
- The six series colours are close in lightness (their order keeps neighbours at least 1.1 to 1 apart), so a chart also gives each series its own dash and a legend, or a label next to the mark.
- `--border-strong` is for buttons and dividers; anything typed into or switched uses `--border-input`.

## 3. Console (`ui/`)

- Background `--bg`, sidebar `--surface-2`, content cards `--surface`.
- Primary buttons: rust fill, `--accent-text` label. Secondary: 1px `--border-strong`, transparent fill. Destructive: `--err`.
- Links: rust, underline on hover only.
- Active navigation item: rust text with a 2px rust left rule, `--accent-soft` background.
- Tables: header row in `--surface-2`, 1px `--border` rules, mono for paths, methods and timings. HTTP method colours map to status tokens, not brand colours.
- Code and payload viewers: `--code-bg`, JetBrains Mono 13px, rust left rule on the selected example.
- Radius reduced from 8px to 4px for a more manual, printed feel. Pills (version badges) may stay fully rounded.
- Remove shadows from cards; keep a single overlay shadow for dialogs.
- Focus: 2px `--focus` outline, 2px offset.
- Assist bar (AI): same surfaces; cost and token counts in mono.

## 4. Landing page (`src/landing.rs`)

The page takes its fonts and tokens from `src/page.rs`. Keep the endpoint catalogue, export links and runnable examples exactly as they are; this page must still return 200 because it is the liveness check. Its styles are inline and it needs no file to be readable: the fonts come from `/ui/fonts/`, with system fonts until they arrive.

Method labels use the status tokens:

```css
:root{--get:var(--ok);--post:var(--accent);--put:var(--warn);--patch:var(--label);--delete:var(--err);--any:var(--text-3)}
```

Set the `h1` in `--font-display` (Source Serif 4) and body in Public Sans.

### Pages rendered in Rust (`src/page.rs`)

- `LIGHT` and `DARK` repeat the values of `ui/styles.css`; `cargo test page::` fails when they differ, when a pairing drops below WCAG AA in either theme, or when a page names a colour of its own.
- A new small page is `page::small(...)`: the mark, one sheet, one heading. It runs no script and loads only the instance's own fonts and icon.
- The page the command line shows after a sign-in comes from the command line itself, so it uses the reader's own fonts.

### Dev portal accents (`ui-portal/portal.css`)

Rust is the tokens' own accent. Blue, green, purple, teal and slate stay for owners who chose them; `cargo test portal_theme` checks each one in both themes.

## 5. Docs (`docs/theme/`)

- `rustybin.css` holds the tokens of section 2 twice, once per look: light (mdBook's `light` and `rust` themes) and dark (`navy`, `coal` and `ayu`). mdBook's own variables are set from them in one block, so a new colour goes in the tokens and nowhere else. `cargo test docs_theme` (`src/ui/docs_theme.rs`) fails when a value differs from `ui/styles.css`, when a pairing drops below WCAG AA in either theme, or when a rule names a colour of its own.
- A reader gets the look their system asks for; the brush in the top bar pins one.
- Fonts: `fonts/` holds copies of the console's files with their licences, because mdBook publishes only what is in its theme folder. `fonts.css` there replaces mdBook's own fonts. The test compares the copies with `ui/fonts/`.
- Headings in Source Serif 4, body in Public Sans at 17px (16px on a phone), code in JetBrains Mono at 13px, labels at 12px.
- Links in running text are underlined; navigation is not. Inline code is ink, so that rust always means a link.
- Code uses the payload viewer's colours (`--j-*`) on `--code-bg`.
- Nothing loads from another site: `docs/tools/check_links.py` fails when a page or a stylesheet of the built book does.

## 6. Logo and favicons

The refined mark from BRAND.md section 4 is `ui/favicon.svg`; `docs/theme/favicon.svg` is the same file and `docs/theme/favicon.png` the same drawing at 64 pixels. The docs sidebar shows the icon next to the name.

## 7. Legacy removal checklist

- [x] `#2858D6`, `#1F47B3`, `#E8EEFC` removed from `ui/styles.css`.
- [x] `#0969da`, `#4493f8` removed from `src/landing.rs`.
- [x] Cool greys `#F4F5F7`, `#EEF0F4`, `#DDE1E7`, `#C5CCD6` replaced.
- [x] `system-ui` replaced by Public Sans where fonts are self-hosted.
- [x] Card shadows removed.
- [x] Favicons updated.

Verify:

```sh
rg -n -i "2858d6|1f47b3|0969da|4493f8" ui src docs   # only the test that forbids them
```

## 8. Accessibility

- WCAG 2.2 AA. Rust on paper 5.2:1, rust on card 4.8:1, ember on night paper 5.7:1.
- Keyboard focus visible everywhere; console views reachable by keyboard.
- Respect `prefers-reduced-motion` and `prefers-color-scheme`.
- Status never conveyed by colour alone: pair with text or icon.

## 9. Acceptance criteria

- `cargo test` passes; docs build with `mdbook build docs`.
- Screenshots of console, landing, portal and docs show one palette and one logo.
- Dark console readable for long sessions: body text at least 7:1.
- Checklist in section 7 complete.
