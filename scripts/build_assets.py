#!/usr/bin/env python3
"""Build the brand assets from their sources. Standard library only.

    python3 scripts/build_assets.py           # write the files
    python3 scripts/build_assets.py --check   # exit 1 if a file is stale

Each file in assets/src/ is one SVG with colour tokens such as {{ink}}. This
script writes a light and a dark version of it, because GitHub shows an SVG
as an image and an image cannot see GitHub's theme. The README picks one with
<picture>. The colours are described in assets/README.md.

The website needs its own copy of a few files, since GitHub Pages serves only
docs/. This script makes those copies too.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "src"

# Keep in step with the custom properties at the top of docs/index.html.
SHARED = {
    "yellow": "#FFC400",     # caution: an Untrusted value
    "on-yellow": "#17191C",
    "blue": "#0B62B0",       # mandatory: guard() and what passed it
    "on-blue": "#FFFFFF",
    "red": "#C3202B",        # stop: reject, trap, compile error
    "on-red": "#FFFFFF",
}
THEMES = {
    "light": {
        "bg": "#FFFFFF", "panel": "#F0F2F3", "line": "#CDD2D6",
        "ink": "#17191C", "ink-2": "#4A5157",
        "blue-ink": "#0B5CA6", "red-ink": "#B3151F",
        "blue-line": "#0B62B0", "red-line": "#C3202B",
        "yellow-wash": "#FFF6D6", "blue-wash": "#E6F0FA",
    },
    "dark": {
        "bg": "#111315", "panel": "#1F2326", "line": "#3A4147",
        "ink": "#F2F4F5", "ink-2": "#B3BAC0",
        "blue-ink": "#74B8F2", "red-ink": "#FF8A80",
        "blue-line": "#3D97E8", "red-line": "#E5484D",
        "yellow-wash": "#2A2410", "blue-wash": "#10243A",
    },
}

# source name -> folder of the built files
SOURCES = {
    "hero": "assets/banners",
    "wordmark": "assets/logo",
    "trust-boundary": "assets/diagrams",
    "policy-file": "assets/diagrams",
    "toolchain": "assets/diagrams",
    "control-round": "assets/diagrams",
}
COPIES = {
    "assets/logo/hun-mark.svg": "docs/assets/hun-mark.svg",
    "assets/banners/social-preview.png": "docs/assets/og.png",
}


def fill(text, tokens, name):
    def one(match):
        key = match.group(1)
        if key not in tokens:
            raise SystemExit(f"build_assets FAIL: {name}: unknown token {key}")
        return tokens[key]
    return re.sub(r"\{\{([a-z0-9-]+)\}\}", one, text)


def lf(data):
    """Windows checkouts may have CRLF; the built files always use LF."""
    return data.replace(b"\r\n", b"\n")


def outputs():
    for name, folder in SOURCES.items():
        text = lf((SRC / f"{name}.svg").read_bytes()).decode("utf-8")
        for theme, colours in THEMES.items():
            built = fill(text, {**SHARED, **colours}, f"{name}.svg")
            yield ROOT / folder / f"{name}-{theme}.svg", built.encode("utf-8")
    for source, target in COPIES.items():
        data = (ROOT / source).read_bytes()
        yield ROOT / target, lf(data) if source.endswith(".svg") else data


def same(path, data):
    if not path.exists():
        return False
    old = path.read_bytes()
    return (lf(old) if path.suffix == ".svg" else old) == data


def main(argv):
    stale = [(path, data) for path, data in outputs() if not same(path, data)]
    if "--check" in argv:
        for path, _ in stale:
            print(f"build_assets FAIL: {path.relative_to(ROOT).as_posix()} is stale; "
                  "run python3 scripts/build_assets.py")
        print("build_assets FAIL" if stale else "build_assets PASS")
        return 1 if stale else 0
    for path, data in stale:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        print(f"wrote {path.relative_to(ROOT).as_posix()}")
    print(f"build_assets: {len(stale)} file(s) written")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
