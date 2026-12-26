# Rustybin -- Brand Guidelines (v2)

Status: v2 final iteration, ready for a pull request. Direction: **A -- Field Guide** (evolve the docs theme and the rust logo; replace the grey and blue console look).
Applies to both repositories:
- `coldbathcode/rustybin` (public, Rust single binary): web console `ui/`, landing page `src/landing.rs`, mdBook docs `docs/` published at docs.rustybin.dev.
- `coldbathcode/rustybin-platform` (private, Rustybin Cloud): SvelteKit site `web/site`, customer portal `web/customer`, admin portal `web/admin`, shared `web/ui-kit`, and n8n email templates in `orchestrator/email-templates/`.

House of brands: Rustybin has its own identity. It does not borrow the Cold Bath Code look.

---

## 1. Brand idea

**Field Guide.** Rustybin is a technical manual for the things a gateway talks to. Warm archival paper, iron ink, oxidised rust, careful labels and specimen-style diagrams. It reads like a well-made reference book that happens to be software: literate, exact, and clearly not another grey-and-blue developer console.

Why this direction: the docs already use a cream "field guide" theme with rust links and a serif display, and the logo is already rust `#B7410E`. The console (`ui/styles.css`), the landing page (`src/landing.rs`) and Cloud (`web/ui-kit/src/styles/tokens.css`) use neutral greys with a generic blue accent `#2858D6`. v2 promotes the docs theme to the whole product.

## 2. What Rustybin is (for copy)

A single-binary mocking and testing service for API gateway, AI gateway and agent gateway demos. Describe an API and your own AI writes the mock; explore it in a dev portal, MCP inspector and live traffic view; manage it from the console, CLI, MCP or `rustybin.yaml`. Rustybin Cloud is the hosted version, currently a waitlist at rustybin.dev.

Audience: solution engineers, platform and API teams, developer advocates.

## 3. Name and marks

- **Rustybin**: one word, capital R only. Never "RustyBin" or "Rusty Bin" in customer-facing copy. (The internal project registry page name "RustyBin" is not customer-facing.)
- **Rustybin Cloud** for the hosted platform. Product suffix shown lighter after the wordmark, as `Logo.svelte` already does.
- The marks are protected by `TRADEMARKS.md`; do not alter the name in forks or hosted offerings.

## 4. Logo

The existing mark is kept and refined: a rust rounded tile with three white "lines of a manual" and a pale dot where the middle line ends. v2 squares the tile corners slightly less (radius 6 of 32) and aligns the lines to a consistent rhythm.

```svg
<!-- rustybin-mark.svg -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" role="img" aria-label="Rustybin">
  <rect width="32" height="32" rx="6" fill="#B7410E"/>
  <path d="M8 10.5h16M8 16h10M8 21.5h13" stroke="#FAF7F0" stroke-width="2.6" stroke-linecap="round"/>
  <circle cx="22.5" cy="16" r="2.2" fill="#F3D9C6"/>
</svg>
```

Wordmark: "Rustybin" set in Source Serif 4, weight 600, iron ink, next to the mark with a gap of one third of the mark width.

Files to update: `ui/favicon.svg`, `docs/theme/favicon.svg`, `docs/theme/favicon.png`, `web/*/static/favicon.svg`, `web/ui-kit/src/components/Logo.svelte`.

Rules: minimum 16px; clear space equal to the tile's corner radius × 2; monochrome versions use iron ink on light and archival paper on dark, with the lines knocked out.

## 5. Colour

### Light (default for docs, site, console and portals)

| Token | HEX | Role |
|---|---|---|
| Archival paper | `#FAF7F0` | Page background |
| Card | `#F3EDE0` | Cards, sidebars, table stripes |
| Card raised | `#FFFDF8` | Inputs, popovers |
| Rule | `#DED6C6` | Hairline borders |
| Rule strong | `#C6BCA9` | Input borders, table edges |
| Iron ink | `#1A1917` | Headings, body (16.4:1 on paper) |
| Ink 2 | `#55594F` | Secondary text (6.7:1) |
| Ink 3 | `#666A5E` | Captions, metadata |
| Oxidised rust | `#B7410E` | Brand, primary action, links (5.2:1 on paper, 4.8:1 on card) |
| Rust hover | `#9A360B` | Hover and pressed |
| Rust soft | `#F6E8DE` | Selected rows, callouts |
| Moss | `#5B684B` | Labels, specimen captions (5.6:1) |

### Dark (console, portals; optional for docs)

| Token | HEX | Role |
|---|---|---|
| Night paper | `#171512` | Background |
| Night card | `#211E1A` | Cards, sidebar |
| Night raised | `#2A2621` | Inputs, hover |
| Night rule | `#3A342C` | Borders |
| Night ink | `#F1EBDD` | Text (15.3:1) |
| Night ink 2 | `#B8AFA0` | Secondary text (8.4:1) |
| Ember rust | `#E2703F` | Brand, links, primary (5.7:1); text on ember is `#171512` |
| Ember soft | `#3A2218` | Selected rows |

### Status (both themes)

| Role | Light | Dark |
|---|---|---|
| Success | `#2F6B3A` | `#7CC48A` |
| Warning | `#8A5A00` | `#E0B15A` |
| Error | `#A32D26` | `#F08A80` |
| Info | `#3D5A73` | `#9DB8CF` |

Info is a desaturated slate blue, used only for informational states, never as a brand or action colour.

### Deprecated

- Accent blue `#2858D6` and its hover `#1F47B3`, soft `#E8EEFC`, and dark variants `#5B8CFF`, `#7AA2FF`.
- GitHub-like landing colours in `src/landing.rs` (`#0969da`, `#1f2328`, `#f6f8fa`).
- Cool greys `#F4F5F7`, `#EEF0F4`, `#DDE1E7`.

## 6. Typography

| Role | Family | Notes |
|---|---|---|
| Display, wordmark, docs headings | Source Serif 4 | Stands in for Iowan Old Style used by the docs theme; self-host. |
| UI and body | Public Sans | Replaces system-ui in console and Cloud. |
| Code, requests, payloads, CLI | JetBrains Mono | Tabular figures for latency and counts. |

Self-host fonts in every surface (the docs theme already says "no remote fonts"). Include OFL files.

Scale: display 40/32/24, body 15 (console) or 17 (docs and site), small 13, label 12 uppercase with 0.08em tracking.

## 7. Voice

- Direct, technical, second person. "Make any route fail." "See what the gateway sent."
- Use the product verbs from the README: Describe, Explore, Manage, Lock.
- No hype, no emoji, no invented adoption numbers.

## 8. Imagery and iconography

- Specimen plates: labelled diagrams of request paths, protocol cards, annotated traffic captures.
- Icons: fine line icons, 1.5px stroke, slightly engraved feel, 20 or 24px grid.
- Code samples are first-class imagery: set on card background with a rust left rule for the active example.
- Motion: annotations draw in like pencil lines, 160-200ms. No glows, no gradients.

## 9. Acceptance criteria

- Docs, console, landing page, dev portal, Cloud site, customer portal and admin portal share the same palette, type and logo.
- `#2858D6` no longer appears as an accent in `ui/styles.css`, `src/landing.rs` or `web/ui-kit/src/styles/tokens.css`.
- Light and dark console themes both pass WCAG AA for text and controls.
- Emails in `orchestrator/email-templates/` use the paper background, iron ink and rust buttons.
