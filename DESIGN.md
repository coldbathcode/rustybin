# Rustybin (open-source core) -- Design Specification (v2)

Companion to `BRAND.md`. Direction: **Field Guide v2**. Repository: `coldbathcode/rustybin`.

## 1. Surfaces in this repository

| Surface | Files | Today |
|---|---|---|
| Web console | `ui/index.html`, `ui/styles.css`, `ui/app.js`, `ui/views/*`, `ui/favicon.svg` | Neutral greys, blue `#2858D6` accent, system fonts, 8px radius |
| Landing page `/` | `src/landing.rs` (inline `STYLE`) | GitHub-like palette, blue `#0969da` |
| Docs | `docs/theme/rustybin.css`, `docs/theme/rustybin.js`, `docs/book.toml`, `docs/theme/favicon.*` | Cream field guide, rust links, serif display. **This is the source of the identity.** |
| Dev portal `/portal` | served by the binary | Should match the console |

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

  --code-bg: #F3EDE0;
  --focus: #B7410E;
  --overlay: rgba(26, 25, 23, 0.45);

  --series-1: #B7410E;
  --series-2: #5B684B;
  --series-3: #C08A2E;
  --series-4: #3D5A73;
  --series-5: #8A5A3B;
  --series-6: #6E6A60;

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
    --code-bg: #1D1A17;
    --focus: #E2703F;
    --series-1: #E2703F; --series-2: #A9B39A; --series-3: #E0B15A;
    --series-4: #9DB8CF; --series-5: #C9A184; --series-6: #9E9587;
  }
}
```

For the pinned dark theme, repeat the dark block under `:root[data-theme='dark']` if the console supports a theme toggle.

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

Replace the inline palette with Field Guide values. Keep the endpoint catalogue, export links and runnable examples exactly as they are; this page must still return 200 because it is the liveness check.

```css
:root{--bg:#FAF7F0;--fg:#1A1917;--muted:#55594F;--card:#F3EDE0;--border:#DED6C6;--accent:#B7410E;--accent-fg:#FFFDF8;--code:#9A360B;
--get:#2F6B3A;--post:#B7410E;--put:#8A5A00;--patch:#5B684B;--delete:#A32D26;--any:#666A5E}
@media (prefers-color-scheme: dark){:root{--bg:#171512;--fg:#F1EBDD;--muted:#B8AFA0;--card:#211E1A;--border:#3A342C;--accent:#E2703F;--accent-fg:#171512;--code:#EE8A5E;
--get:#7CC48A;--post:#E2703F;--put:#E0B15A;--patch:#A9B39A;--delete:#F08A80;--any:#9E9587}}
```

Set the `h1` in `--font-display` (Source Serif 4) and body in Public Sans.

## 5. Docs (`docs/theme/rustybin.css`)

Keep the structure. Align values:
- `--bg` `#FDFCF9` → `#FAF7F0`; `--sidebar-bg` `#F3F1EA` → `#F3EDE0`; borders `#DEDED3` → `#DED6C6`.
- `--links`, `--sidebar-active` stay rust `#B7410E` (currently `#A43D22`; align to the brand rust).
- Display font: add self-hosted Source Serif 4 ahead of Iowan Old Style in `--rb-display`.
- Body: Public Sans ahead of Avenir Next in `--rb-font`.
- Dark "navy" mdBook theme, if enabled: use the dark tokens above.

## 6. Logo and favicons

Use the refined mark from BRAND.md section 4 in `ui/favicon.svg` and `docs/theme/favicon.svg`; regenerate `docs/theme/favicon.png`.

## 7. Legacy removal checklist

- [ ] `#2858D6`, `#1F47B3`, `#E8EEFC` removed from `ui/styles.css`.
- [ ] `#0969da`, `#4493f8` removed from `src/landing.rs`.
- [ ] Cool greys `#F4F5F7`, `#EEF0F4`, `#DDE1E7`, `#C5CCD6` replaced.
- [ ] `system-ui` replaced by Public Sans where fonts are self-hosted.
- [ ] Card shadows removed.
- [ ] Favicons updated.

Verify:

```sh
rg -n -i "2858d6|1f47b3|0969da|4493f8" ui src docs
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
