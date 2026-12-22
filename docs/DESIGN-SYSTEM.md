# Still design system

Still is one product on two surfaces: a native Mac app (Swift) and a Tauri app for Windows and Linux (`Desktop/web`). They share one visual language: clean, faintly blue surfaces with one vivid blue, soft grouped cards, system type, line icons, and the logo: a blue screen whose lifted corner shows a sunset underneath (`assets/brand/icon.svg`). This document is the reference for that language. The brand itself (name, mark, voice) is in [BRAND.md](BRAND.md).

Tokens live in two places and must stay in step:

| Surface | Where tokens live | How they are used |
| :--- | :--- | :--- |
| Mac | `Sources/Still/Design.swift` (`Studio`) | `Studio.accent`, `Studio.onAccent`, `Studio.paper`, `Studio.surface`, `Studio.Radius`, `Studio.glass` |
| Windows and Linux | `Desktop/web/style.css` (`:root`) | CSS custom properties; every page style uses `var(--…)` |

`Desktop/test/design-tokens.test.js` fails the build when a page style uses a raw colour outside the token blocks, uses an inline style with a colour, or sets text below 10px.

## Principles

1. **The capture is the hero.** Colour is for what you can press, what is selected and the logo. Everything around a picture stays calm, so the picture is the most colourful thing on screen.
2. **One primary action per surface.** A single filled blue control marks the main action (Copy, Save, Record). Everything else is a soft surface button.
3. **Same words everywhere.** Capture History, Floating Preview, Capture Bar, Annotate. The Mac app and the Windows/Linux app use the same names for the same things.
4. **Both appearances, equally.** Light mode is white with a hint of blue; dark mode is midnight blue. Every colour is a token with a value in each appearance, and contrast is checked in both.
5. **Respect the system.** System font, native materials (under-window material on Mac, Acrylic on Windows), reduced motion and reduced transparency, visible focus rings on every control.

## Colour

### Semantic colours

| Token | Light | Dark | Use |
| :--- | :--- | :--- | :--- |
| `--accent` / `Studio.accent` | `#2563FF` | `#2E6AFF` | The primary action, the selected segment, the active sidebar row, switches, focus rings |
| `--accent-text` / `Studio.onAccent` | `#FFFFFF` | same | Text and glyphs on the accent. At least 4.5:1, which `design-tokens.test.js` checks |
| `--accent-fill` | `#2E6AFF` to `#1B54F0` | same | The fill of main buttons and the Capture Bar's selected mode |
| `--brand` | `#2BD0FF`, `#2478FF`, `#5A2CF2` | same | The logo's screen: progress bars and the mark on the Capture Bar. Not behind text |
| `--sunset` / `Studio.sunset` | `#FF3D77`, `#FF7A45`, `#FFC53D` | same | What's under the lifted corner: one small highlight per window at most, such as the line in the Floating Preview. Not behind text |
| `--headline-end` / `Studio.headline` | text into `#2563FF` | text into `#5C9BFF` | Large headlines (22px and up) run from the text colour into this |
| `--red` | `#FF453A` | same | Recording, destructive and error states |
| `--yellow` | `#FFD60A` | same | Paused recording |
| `--selection` | `#0A84FF` | same | Functional only: selection handles, crop frames and window outlines drawn over a screenshot. Never used for chrome |

### Surfaces and text

| Token | Light | Dark | Use |
| :--- | :--- | :--- | :--- |
| `--bg` | `#F4F7FE` | `#151925` | Window background |
| `--bg-elevated` | `#FFFFFF` | `#232939` | Cards, grouped lists, menus, fields |
| `--sidebar` | `#E8EFFD` | `#1A2030` | Settings and library sidebars |
| `--surface` | blue 5.5% | pale blue 7.5% | Hover fills, segmented control track |
| `--surface-strong` | blue 10% | pale blue 14% | Default button fill, key caps |
| `--border` | blue 13% | pale blue 14% | Hairlines and card borders |
| `--canvas` | `#E1E8F7` | `#0C0F18` | Behind images: editor stage, thumbnails |
| `--text` | `#131A2C` | `#F5F5F7` | Body text |
| `--text-2` | text at 70% | text at 68% | Secondary text, hints, placeholders. Passes 4.5:1 on every surface above |
| `--text-3` | text at 45% | text at 42% | Decorative only (glyphs, dividers). Not for readable text |

On Windows, Settings, History and the editor sit on Acrylic: `body.win32.glass` turns `--bg`, `--sidebar` and `--bg-elevated` translucent, and `prefers-reduced-transparency` turns them solid again. On Mac, `Studio.paper` and `Studio.surface` are translucent for the same reason.

### Always-dark chrome

The Capture Bar, the recording HUD, the Floating Preview card, toasts and overlay badges look the same in both appearances, so they use their own tokens instead of the themed surfaces:

| Token | Value | Use |
| :--- | :--- | :--- |
| `--chrome` | `#191D2A` | Floating Preview card |
| `--chrome-deep` | `#0D1019` | Behind the preview image |
| `--hud` | `rgba(23,27,40,.93)` | Capture Bar, HUD, toasts, badges on thumbnails |
| `--chrome-surface` / `--chrome-surface-strong` | white 10% / 16% | Hover and secondary buttons on chrome |
| `--chrome-border` | white 12% | Hairline around chrome |
| `--on-chrome` / `--on-chrome-2` | `#F5F5F7` / 65% | Text on chrome, secondary text and placeholders on chrome |

A selected segment on chrome uses `--accent-fill` with `--accent-text`: white on blue in both appearances.

### Category tiles

Settings categories use the system's category colours behind a white glyph, the way System Settings does. They are data in `settings.js`, not theme tokens: Setup `#FF3D77`, General `#2478FF`, Shortcuts `#5E5CE6`, Floating Preview `#30B0C7`, Screenshots `#34C759`, Recording `#FF3B30`, Annotate `#FF9F0A`, Clipboard `#00C7BE`, AI `#5AC8FA`, About `#0A84FF`.

### Content palettes

The annotation colours (`ColorPalette.swift`, `editor.js` `COLORS`) and the background gradients (`Models.swift`, `editor.js` `GRADIENTS`) are content, not chrome. They are deliberately saturated and are the same list on every platform.

## Typography

System UI font everywhere: SF Pro on Mac, Segoe UI Variable on Windows, the desktop font on Linux. Headings use weight 650 with `-0.01em` tracking. Digits that line up use `tabular-nums`.

| Token | Desktop | Use |
| :--- | :--- | :--- |
| `--text-xs` | 11px | Hints, group titles, tags, dates. The smallest readable size |
| `--text-sm` | 12px | Buttons on chrome, secondary rows, labels |
| `--text-md` | 13px | Body |
| `--text-lg` | 15px | Wordmark |
| `--text-xl` | 18px | About name |
| `--text-2xl` | 22px | Window titles (Settings page title, Capture History, Sign in) |
| `--text-3xl` | 30px | Setup headline |

Mac: `Studio.heading` is 26pt semibold; panel labels are 10 to 12pt. The `.label` class (10px, 600, uppercase, `.08em`) is the one exception below 11px and is reserved for short stamps such as "Update available" and "Capture ready".

## Shape and space

| Token | Value | Use |
| :--- | :--- | :--- |
| `--radius-xs` | 4px | Key caps, tags |
| `--radius-sm` | 6px | Fields, segmented buttons, sidebar rows, menu rows |
| `--radius-md` | 8px | Buttons, tool rail buttons, app icon in lists (`Studio.Radius.control`) |
| `--radius-lg` / `--radius` | 12px | Cards, grouped lists, menus (`Studio.Radius.card`) |
| `--radius-xl` | 16px | Floating cards: preview, update, dialogs (`Studio.Radius.panel`) |
| `--radius-pill` | 999px | Capture Bar, HUD, badges, drag handle |

Spacing is on a 4px grid: `--space-1` 4px through `--space-7` 28px. Rows in grouped lists are 40px tall with 12px side padding; controls are 28px tall.

Shadows: `--shadow` for menus, `--shadow-float` for floating chrome. Cards on glass get a soft two-layer shadow (`0 1px 2px` and `0 6px 16px`, black at 12% and 8%).

## Components

| Component | Variants | States | Where |
| :--- | :--- | :--- | :--- |
| Button `.btn` | default, `.primary`, `.icon`, `.plain` | hover (brightness), active, disabled (40%), focus ring | Everywhere |
| Segmented `.segmented` | — | hover, `.active` (accent) | History filter, editor undo/redo, window controls |
| Field `.field` | text, select | focus (accent border and 30% ring), placeholder (`--text-2`) | Settings, History search |
| Switch `.switch` | — | on (accent), off | Settings rows |
| Grouped list `.group` / `.row` | with `.group-title` and `.hint` | — | Settings |
| Sidebar nav | icon tile and label | hover, `.active` (accent fill, `aria-current`) | Settings |
| Card / tile | History `.tile` | hover (accent border, shadow), focus-within shows actions | Libraries |
| Capture Bar `.bar` | modes, dimensions, aspect lock | `.mode.active`, window mode | Overlay |
| Recording HUD `.hud` | recording, `.paused` | pulse dot (static with reduced motion) | Recording |
| Floating Preview `.card` | image, recording (badge) | leaving animation, hover pauses auto-close | After capture |
| Menu `.menu` | items, separators | hover (accent) | Context menus |
| Toast `.toast` / `#toast` | — | show for 1.8s (desktop) | Feedback |

Icons are Lucide at 16px with a 1.8 stroke on the desktop app. Settings tiles use 13px glyphs.

## States and accessibility

- Every control has a visible focus ring: 2px accent (desktop), offset 2 to 3px.
- Text contrast is at least 4.5:1 in both appearances; icons on the accent at least 3:1.
- Icon-only buttons carry a `title`, which `refreshIcons()` copies to `aria-label`. Active sidebar rows set `aria-current="page"`.
- Hover-revealed actions (card tools) also show on `focus-within` and on touch screens (`hover: none`).
- `prefers-reduced-motion` removes animations and transitions. `prefers-reduced-transparency` makes glass surfaces solid.
- Explicit appearance choices set `data-theme` on the root and `color-scheme`, so native controls follow.

## Do and don't

| Do | Don't |
| :--- | :--- |
| Pair `--accent` with `--accent-text` (Mac: `Studio.accent` with `Studio.onAccent`) | Write `#fff` or `.white` on an accent background |
| Use `--text-2` for hints and placeholders | Use `--text-3` for anything that must be read |
| Use the chrome tokens for always-dark surfaces | Reuse the themed `--bg` on a bar that is dark in both modes |
| Pick a radius from the scale | Invent 7px, 9px, 14px corners |
| Keep text at 11px or larger | Shrink metadata to 9 or 10px to make it fit |
| Name things as the product does: Capture History, Floating Preview | Coin page-specific names ("The collection") |

## Checking a change

1. Run `npm test` in `Desktop` for the token guard and the unit tests.
2. Render the page in both appearances. The web pages run in any browser with a stubbed `window.__TAURI__`.
3. Check contrast of any new colour pairing in both appearances before it lands.

## Installation note

Keep the existing release signing identity when installing Mac updates. Use the signed preview workflow and `scripts/install-mac.sh`; a locally signed development build can invalidate an existing screen permission.
