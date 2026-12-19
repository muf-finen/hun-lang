# HUN design system (draft)

Status: proposal for the owner's review. Nothing on the website, README or assets uses this yet. The direction comes from the owner's brief of 2026-12-19: dark graphite base, electric violet as the main accent, silver neutrals, restrained and precise.

## 1. The idea

HUN's whole product is one boundary: a value from an AI model is untrusted until `guard()` checks it for one joint. The design makes that boundary the visual system. Colour carries trust state, and the brand colour is the colour of a guarded value.

| Meaning | Colour | Where it appears |
|---|---|---|
| Guarded, checked, HUN itself | violet | links, focus, the logo's centre, the line a value crosses at `guard()`, "Implemented" |
| Untrusted (AI output) | amber | `propose`, `ai()`, `Untrusted` in code, "Experimental" |
| Rejected, trap, hold | red | REJECT, TRAP, compile errors, "Not implemented" |
| Plain value, structure | silver | body text, rules, code that is neither |

A reader who learns this on the home page can read every diagram, code sample and status table on the site without a legend. The rest of the design stays quiet so this stands out.

## 2. Colour tokens

Contrast ratios are measured against `--g-950` (and `--g-900` where it matters) with the WCAG 2.1 formula.

| Token | Hex | Use | Contrast on g-950 |
|---|---|---|---|
| `--g-950` graphite | `#0F1014` | page background | |
| `--g-900` | `#17181E` | panels, code blocks | |
| `--g-800` | `#1F2129` | raised panels, table header | |
| `--g-line` | `#2E3140` | rules and borders | 1.48 (decorative only) |
| `--s-50` silver | `#ECEDF2` | headings, body text | 16.26 |
| `--s-300` | `#B4B7C5` | secondary text | 9.52 |
| `--s-500` | `#8A8E9E` | captions, metadata | 5.83 (4.93 on g-800) |
| `--v-400` violet | `#A98BFF` | links, focus ring, accent text | 7.08 |
| `--v-500` | `#8B6CFF` | large accent shapes, logo centre | 5.15 (large text and graphics only) |
| `--v-600` | `#7048F0` | filled button background, with white text | white on it: 5.42 |
| `--amber` | `#F2B544` | Untrusted | 10.38 |
| `--red` | `#FF6B6B` | reject, trap | 6.85 |

Rules: body text is never below `--s-500`. Violet text uses `--v-400`; `--v-500` is for shapes and text of 24 px or more. No gradients on text. One gradient is allowed: a faint violet-to-transparent wash behind the hero diagram, under 8 % opacity.

The current site uses cyan `#3FD6E8` for "guard". Moving to violet changes the logo's accent, the README badges, the hero banner, the social preview and the three diagrams. They change together in one PR (ENGINEERING_ROADMAP W-4) so the old and new colour never appear side by side.

## 3. Type

| Role | Face | Why |
|---|---|---|
| Text and headings | IBM Plex Sans (variable, OFL) | an engineering face with clear numerals, and it has a matching Thai family (IBM Plex Sans Thai) for หุ่น, the word the name comes from |
| Code | IBM Plex Mono (OFL) | same family, so code and prose sit together; distinct `0`/`O`, `1`/`l` |
| Fallback | `system-ui, -apple-system, "Segoe UI", sans-serif` and `ui-monospace, Menlo, Consolas, monospace` | the page must read well before fonts load |

Self-host two weights of Plex Sans (400, 600) and one of Plex Mono (400) as WOFF2 subsets, about 90 KB total, `font-display: swap`. No font CDN.

Scale (1.25 ratio, 17 px base): 13.6 / 17 / 21 / 26.5 / 33 / 41.5 / 52 px. Body line height 1.6, headings 1.15. Text measure at most 68 characters. Headings in sentence case. Mono is for code only, not for labels or metadata.

## 4. Layout

Left-aligned throughout. A 12-column grid, 1,180 px max width, 24 px gutters; text columns span 7 columns so lines stay short, and code or diagrams may span 12.

Home:

```
+--------------------------------------------------------------+
| HUN mark   Get started  Guides  Reference  Evidence  Status  GitHub |
+--------------------------------------------------------------+
| AI can suggest the motion.            |  ai("pick")  amber   |
| Only the guard can command it.        |      |               |
|                                       |  ----guard()---- violet line
| One-paragraph what-it-is              |      |               |
| [Get started]  [Read the safety contract]  set shoulder      |
+--------------------------------------------------------------+
| The trust boundary: propose -> present -> unwrap -> guard -> set
| (one diagram, labelled with the four colours)                |
+--------------------------------------------------------------+
| Three ways in:  Rust typed API | C ABI | ROS 2 bridge        |
| (each: 6-line code sample + link to its guide)              |
+--------------------------------------------------------------+
| Evidence: each claim -> the test or benchmark behind it      |
+--------------------------------------------------------------+
| Status table: Implemented / Experimental / Planned / Not     |
+--------------------------------------------------------------+
| footer: version, licence, links, "simulation only"           |
+--------------------------------------------------------------+
```

Reference and guide pages:

```
+------------------------------------------------------+
| shared header                                         |
+-----------+------------------------------------------+
| section   | H1                                        |
| nav       | text column (68ch)                        |
| (sticky,  | code blocks full width of the column      |
| collapses | "Edit this page" -> source .md on GitHub  |
| on mobile)|                                           |
+-----------+------------------------------------------+
| shared footer                                         |
+------------------------------------------------------+
```

Breakpoints: 360, 768, 1,080 px. Below 768 px the section nav becomes a disclosure button at the top of the page.

## 5. Components

| Component | Rules |
|---|---|
| Header | mark, five links, GitHub link with the current release number read at build time. Active page marked with `aria-current` and a 2 px violet underline. |
| Code block | `--g-900`, 1 px `--g-line` border, 6 px radius, Plex Mono 14.5 px. Syntax colours follow section 1: `propose`, `ai`, `Untrusted` amber; `guard`, `set` violet; numbers and units silver-300; comments s-500. A small "Copy" button that says "Copied" for 2 s. |
| Status tag | text plus a 8 px dot in the state colour. Never colour alone. |
| Claim row (Evidence page) | claim in words, the test or command that proves it, the result, the date checked. A claim without a test is not shown. |
| Callout | left border 3 px in the state colour, no icon, no background fill beyond `--g-900`. Used for "simulation only", "not hard real-time" and "does not replace an e-stop". |
| Table | header row `--g-800`, rows separated by `--g-line`, numbers right-aligned in tabular figures. |
| Buttons | primary: `--v-600` fill, white text; secondary: 1 px `--g-line` border, silver text. 8 px radius. Verb-first labels: "Get started", "Download v0.11.0". |

Radius scale: 4 px (tags, inline code), 6 px (code blocks, inputs), 8 px (buttons), 12 px (diagram frames only). Cards are not the default container; most content sits directly on the page.

## 6. Motion

One moment, on the home page only: on load, a value dot travels from `ai("pick")` to the guard line and stops there in red with "REJECT", then a second dot passes in violet. About 1.6 s, once, never looped. With `prefers-reduced-motion` it shows the end state. No scroll-triggered fades, no hover lifts.

## 7. Accessibility floor

- WCAG 2.1 AA contrast for all text (table in section 2).
- Visible focus: 2 px `--v-400` outline, 3 px offset, on every interactive element.
- Skip link, landmarks, one H1 per page, heading levels in order.
- Every diagram has a text alternative that states the rule, not the picture.
- Works without JavaScript; JS only adds the copy button and the mobile nav toggle.
- Status and trust state never shown by colour alone.

## 8. Performance and metadata

- No framework. Static HTML, one shared CSS file (under 20 KB), fonts under 120 KB, no third-party requests.
- Each page: title, description, canonical URL, Open Graph image, `lang="en"`.
- `sitemap.xml`, `robots.txt`, `404.html`.

## 9. What this plan avoids, and why

I checked the plan against the defaults a generated developer site tends to produce and changed three things:

1. A near-black page with one bright accent is the generic dark template. The brief asks for that base, so I kept it, but the accent is tied to a meaning (guarded) and shares the page with two other meaning colours, which a template does not do.
2. I had planned an uppercase eyebrow label above each section and monospace metadata. Both are template chrome. Sections now open with a plain sentence-case heading, and mono is only for code.
3. I had planned a grid of identical feature cards for "Three ways in". It is now three code samples, since a developer judges an API by its code.
