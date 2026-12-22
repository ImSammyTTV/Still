# Still brand

How Still looks and sounds, in one page. The design tokens that implement this are in [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md).

## Name

**Still.** One word, capitalised, always with the period when it stands alone as a signature (the Floating Preview header). In sentences it is simply Still. Never "Still App", "StillShot" or "still" in lowercase.

## Logo

A screen whose bottom-right corner lifts, like a sticker you can peel off and take with you, with a sunset underneath. White capture corners mark the other three corners. It says what Still does: pick up a piece of the screen, and find there's more to it.

`scripts/make_icons.py` holds the drawing and makes every file below from it, so all platforms match. Change the drawing there and run it; don't edit the pictures.

| Where | File |
| :--- | :--- |
| Vector, for anything new | `assets/brand/icon.svg`; `icon-small.svg` is drawn bolder, for 48px and below |
| README and website | `assets/brand/icon.png` |
| Windows and Linux: app, taskbar, launcher | `Desktop/src-tauri/icons/` (`icon.ico` holds nine sizes) |
| Windows and Linux: tray | `Desktop/src-tauri/icons/tray.png` and `64x64.png`, in colour |
| Mac: Dock and Finder | `Resources/AppIcon.png`, and `AppIconSmall.png` for small sizes. They fill the whole square: macOS rounds icons itself, and puts one that's already rounded on a grey tile |
| Mac: menu bar | `Resources/MenuBarIcon.png`, one colour, so macOS draws it black or white |
| One colour, anywhere | `assets/brand/mark.svg` |

Keep the lifted corner at the bottom-right and the sunset under it. Don't put the logo in another colour, tilt it, add text inside it or draw a second outline around it.

## Tagline and voice

**A screenshot is only the beginning.** Secondary line: *Capture a moment, make your point, and keep moving.*

Still speaks plainly and briefly, like a knowledgeable friend. Verbs lead: Capture Area, Copy, Save, Pin to screen, Upload and copy link. Settings explain consequences in one sentence ("Screenshots stay on your computer unless you upload them"). Privacy is stated as fact, never as a boast. No exclamation marks, no jargon, no "powerful" or "seamless".

Product names are consistent on every platform: Capture Bar, Capture Area, Capture Window, Capture Fullscreen, Floating Preview, Capture History, Annotate, Record.

## Colour

Two gradients, both from the logo, and one blue made from them.

| Name | Value | Role |
| :--- | :--- | :--- |
| Screen | `#2BD0FF` → `#2478FF` → `#5A2CF2` | The logo's front. Progress, artwork, large backgrounds |
| Sunset | `#FF3D77` → `#FF7A45` → `#FFC53D` | What's under the corner. A highlight, never a large surface in the app |
| Still blue | `#2563FF` (light) / `#2E6AFF` (dark) | The accent: main buttons, selection, focus. White text on it |
| Daylight | `#F4F7FE` | Light mode background |
| Midnight | `#151925` | Dark mode background |
| Ink | `#131A2C` | Text in light mode |
| Signal red | `#FF453A` | Recording and destructive actions only |

In the app, colour marks what you can press and what's selected; the captures carry the rest. In the README and on a website, be generous: give each feature its own colour.

## Type

The system font of each platform (SF Pro, Segoe UI Variable, the Linux desktop font). Headlines are semibold with slightly tight tracking; body text is regular. Monospace (Cascadia Mono, JetBrains Mono or the system monospace) appears only for pixel dimensions.

## Imagery

Product imagery shows the capture, not the chrome: a screenshot with one clear arrow, a highlight or a numbered step, on a bright gradient with a rounded corner and a soft shadow. Each feature has a tile with a colour of its own. The app in the pictures is the real one, drawn from its own pages by `scripts/readme_artwork.py`; the README's pictures in `assets/readme` are the reference. Line icons (Lucide, 1.8 stroke) replace emoji everywhere.

## Surfaces

Light mode is white with a hint of blue, with translucent white panels over the window material. Dark mode is midnight blue with panels a little lighter. Floating chrome (the Capture Bar, the recording HUD, the Floating Preview) is always dark. Corners are soft: 8px controls, 12px cards, 16px floating panels, capsules for bars.

## Don't

- Don't use the sunset for anything the user has to read or press.
- Don't use emoji in the interface or documentation; use line icons.
- Don't shrink type below 11px to make metadata fit.
- Don't give a screen its own name; reuse the product's names.
- Don't put small text on either gradient.
