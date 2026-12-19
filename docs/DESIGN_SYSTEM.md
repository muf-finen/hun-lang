# HUN design system

Status: **documents what exists.** No restyle has been applied. A restyle to the requested direction is waiting on one owner decision (below).

## What the live site uses (from `docs/index.html`, one inline stylesheet, no build step)
| Token | Value | Meaning |
|---|---|---|
| `--bg` | `#0E1116` | near-black graphite page |
| `--panel`, `--panel-2`, `--line` | `#151A21`, `#1A2029`, `#273040` | surfaces and borders |
| `--text`, `--muted`, `--dim`, `--num` | `#E6EBF1`, `#8B97A6`, `#6B7685`, `#A9BCCF` | text and silver neutrals |
| `--guard` | `#3FD6E8` (cyan) | the guard, links, focus ring |
| `--ai` | `#F2B544` (amber) | AI / Untrusted values |
| `--reject` | `#F0565C` (red) | a rejected command |
| type | system UI stack (Segoe UI Variable, Inter fallback) and a ligature-free monospace stack | no webfonts, so no extra requests |
| layout | 1120 px wrap, sticky header, below 860 px the section nav becomes a sideways-scrolling second row | |

Already present: skip link, `:focus-visible` ring, `prefers-reduced-motion`, `aria-label`s, canonical and Open Graph metadata, SVG logo (`assets/logo/`, `docs/assets/hun-mark.svg`).

## The requested direction versus this
The request asks for graphite plus **electric violet** as the primary accent. The existing graphite foundation and silver neutrals already match. The accent does not: cyan carries meaning here (cyan = guard, amber = AI, red = reject) and the same colors appear in the README banner, diagrams and badges. Switching the primary accent to violet means either (a) recolouring the guard role, which breaks that mapping in every diagram and in `assets/`, or (b) keeping the three semantic colours and using violet only for brand chrome (logo mark, headings rule, buttons). Option (b) is lower risk and is what I would do. **Owner decided 2026-12-19: keep the current semantic colours (cyan, amber, red); violet is for brand chrome only (logo mark, buttons, rules). Not yet applied.**

## Rules whichever option is chosen
- One token file shared by `docs/index.html` and any new page; no second stylesheet that redefines colours.
- Contrast: body text at least 4.5:1, measured and recorded here, not assumed.
- Every feature shown on a page carries a status: Implemented, Experimental, Planned, Not implemented (taken from `ROADMAP.md` and `KNOWN_ISSUES.md`).
- No invented metrics, badges or testimonials. The only dynamic badges are CI and latest release.
- Only one website exists. A docs portal or playground does not exist; none will be presented as existing.
