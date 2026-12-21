# Brand and visual assets

How HUN looks in this repository and on the website, and how to change it.

[Idea](#the-idea) · [Colour](#colour) · [Shape](#shape) · [Type](#type) · [Layout](#layout) · [Logo](#logo) · [Files](#files) · [Rebuild](#rebuild)

## The idea

HUN has one rule that matters most: a value from an AI must pass `guard()` before it reaches a motor. The visual system shows that rule. A yellow lane (untrusted) meets a guard and leaves as a blue lane (guarded). The logo is the same picture: the crossbar of the H is the engineering symbol for a valve, yellow on the way in and blue on the way out.

The colours follow the convention of machine-safety signs, which robotics engineers already read without a legend: yellow warns, blue marks a mandatory action, and red means stop.

## Colour

Colour carries meaning. Do not use yellow, blue or red as decoration.

| Token | Light | Dark | Meaning |
|---|---|---|---|
| `yellow` | `#FFC400` | `#FFC400` | Untrusted: an AI value before the guard |
| `blue` | `#0B62B0` | `#0B62B0` | Guarded: passed, allowed, the action to take |
| `red` | `#C3202B` | `#C3202B` | Stopped: REJECT, TRAP or COMPILE_ERROR |
| `bg` | `#FFFFFF` | `#111315` | Page |
| `panel` | `#F0F2F3` | `#1F2326` | Code and grouped content |
| `line` | `#CDD2D6` | `#3A4147` | Rules and borders |
| `ink` | `#17191C` | `#F2F4F5` | Main text |
| `ink-2` | `#4A5157` | `#B3BAC0` | Secondary text |
| `yellow-ink` | `#7A5600` | `#FFD04D` | AI values in code |
| `blue-ink` | `#0B5CA6` | `#74B8F2` | Links, PASS and OK as text |
| `red-ink` | `#B3151F` | `#FF8A80` | REJECT and errors as text |
| `blue-line` | `#0B62B0` | `#3D97E8` | Thin blue lines |
| `red-line` | `#C3202B` | `#E5484D` | Thin red lines |
| `yellow-wash` | `#FFF6D6` | `#2A2410` | Background of the untrusted zone |
| `blue-wash` | `#E6F0FA` | `#10243A` | Background of the guarded zone |

Text on yellow is `#17191C`. Text on blue or red is white. The blue in the logo is `#1C7ED6`, so that one file reads on both light and dark pages. Text must reach a contrast of at least 4.5:1.

HUN's colours are a presentation choice. They do not mean that the software meets a machine-safety standard, and nothing here should suggest that it does.

## Shape

Every state also has its own shape and word, so nothing depends on colour alone.

| State | Shape | Word |
|---|---|---|
| Passed | Circle with a check | PASS, OK |
| Stopped | Octagon with a cross | REJECT, TRAP, COMPILE_ERROR |
| Held | Square with two bars | HOLD |
| No answer | Square outline with a dash | NONE |
| Untrusted value on its way | Dashed line, or an arrow-ended lane | Untrusted |

## Type

| Use | Typeface | Weights |
|---|---|---|
| Headings and text | National Park | 400, 700 |
| Code, commands and values | Red Hat Mono | 400, 700 |

National Park comes from routed park signs, so it is legible and slightly industrial. Both typefaces use the SIL Open Font License 1.1. The website serves its own Latin subsets from `docs/assets/fonts/`, next to the two licence files, and requests nothing from another host. Diagrams for GitHub use the reader's system font, because GitHub does not load fonts inside an SVG. The headline in the README banner is drawn as outlines.

Body text is 17 px with a line height of 1.6, and lines stay under about 75 characters. No text on the website is smaller than 15 px.

## Layout

- Square corners and flat fills. No gradients, glows, shadows or stock imagery.
- Spacing on a scale of 8, 14, 20, 28, 40, 64 and 104 px. Sections are 104 px apart (72 px on a phone).
- Related blocks sit 8 px apart, like cells in a drawing frame. Unrelated ones get 28 px or more.
- Lists with short entries use ruled rows, not cards.
- Motion appears only in the website's recorded run, and follows the reader's reduced-motion setting.

## Logo

| File | Use |
|---|---|
| `logo/hun-mark.svg` | The H alone. Follows the reader's light or dark setting. Also the website's icon |
| `logo/hun-logo.svg` | The mark on a charcoal tile, for avatars |
| `logo/wordmark-light.svg`, `logo/wordmark-dark.svg` | The full name, for light and dark pages |

Keep clear space around the logo at least as wide as one stem of the H. Do not recolour the valve, and do not swap its sides: the yellow side is always where the value enters.

## Files

| Path | What it is |
|---|---|
| `src/*.svg` | Sources with `{{token}}` placeholders. Edit these |
| `banners/hero-*.svg` | README banner |
| `banners/social-preview.svg`, `.png` | Link preview, 1280 × 640. The website uses a copy as `docs/assets/og.png` |
| `diagrams/trust-boundary-*.svg` | The path from an AI value to a motor |
| `diagrams/policy-file-*.svg` | How a policy file is compiled and enforced |
| `diagrams/toolchain-*.svg` | From source to the interpreter and the transpiler |
| `diagrams/control-round-*.svg` | `main`, then `think` and `reflex` in each round |

Diagrams state technical facts. When behaviour changes, check them against [SPEC.md](../SPEC.md) as you would any other document.

## Rebuild

```bash
python scripts/build_assets.py           # write the light and dark files
python scripts/build_assets.py --check   # fail if a built file is out of date
```

CI runs the check on every pull request, so commit the built files together with their source. The script uses only the Python standard library. The colour values live in it and in the custom properties at the top of `docs/index.html`; change both together.

The script does not render `social-preview.png`. After editing `social-preview.svg`, export it at 1280 × 640 with a browser or a vector editor, then run the script to update the website's copy.

In Markdown, show the pair with `<picture>` so that GitHub picks the right one:

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/diagrams/toolchain-dark.svg">
  <img src="assets/diagrams/toolchain-light.svg" alt="Describe what the diagram says" width="100%">
</picture>
```
