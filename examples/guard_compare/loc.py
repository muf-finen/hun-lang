"""Count lines of code for the guards compared in issue #53.

A counted line is non-blank and is not only a comment. For Python,
docstrings don't count either. rust_guard.rs also holds the one-line
mistakes of the side experiment; it is counted as is and with the
mistake-only code removed (--show prints that version so the rule can be
checked by eye).

Usage: python3 -I examples/guard_compare/loc.py [--show]
"""
import ast
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def path(*p):
    return os.path.join(ROOT, *p)


def count_slashes(lines):
    return sum(1 for ln in lines if ln.strip() and not ln.strip().startswith("//"))


def count_python(text):
    docstring_lines = set()
    for node in ast.walk(ast.parse(text)):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            body = node.body
            if body and isinstance(body[0], ast.Expr) and isinstance(getattr(body[0], "value", None), ast.Constant) and isinstance(body[0].value.value, str):
                docstring_lines.update(range(body[0].lineno, body[0].end_lineno + 1))
    n = 0
    for i, ln in enumerate(text.splitlines(), 1):
        s = ln.strip()
        if s and not s.startswith("#") and i not in docstring_lines:
            n += 1
    return n


def block_end(lines, i):
    """Index of the line that closes the brace block opened on line i."""
    depth = 0
    for j in range(i, len(lines)):
        depth += lines[j].count("{") - lines[j].count("}")
        if depth == 0:
            return j
    raise ValueError(f"unclosed block at line {i + 1}")


def rust_guard_without_mutants(lines):
    """rust_guard.rs as it would read with only Variant::Correct."""
    out = []
    i = 0
    while i < len(lines):
        ln = lines[i]
        s = ln.strip()
        if s.startswith("#[derive") and i + 1 < len(lines) and lines[i + 1].strip().startswith("pub enum Variant"):
            i = block_end(lines, i + 1) + 1  # the enum of mistakes
            continue
        if s == "variant: Variant,":
            i += 1
            continue
        if re.match(r"if self\.variant == Variant::\w+.*\{$", s):
            i = block_end(lines, i) + 1  # code that only a mistake runs
            continue
        if s.endswith("match self.variant {"):
            end = block_end(lines, i)
            arm = next(x for x in lines[i + 1 : end] if x.strip().startswith(("_ =>", "Variant::Correct =>")))
            expr = arm.split("=>", 1)[1].strip().rstrip(",")
            head = ln[: ln.index("match self.variant {")]
            tail = lines[end].strip()[1:]  # "};" -> ";"
            out.append(f"{head}{expr}{tail}")
            i = end + 1
            continue
        m = re.match(r"(\s*)let (\w+) = if self\.variant == Variant::\w+ \{ .* \} else \{ (.*) \};$", ln)
        if m:
            out.append(f"{m.group(1)}let {m.group(2)} = {m.group(3)};")
            i += 1
            continue
        out.append(ln)
        i += 1
    return out


def main():
    show = "--show" in sys.argv
    rust_lines = open(path("examples", "cube_robot", "rust_guard.rs"), encoding="utf-8").read().splitlines()
    plain = rust_guard_without_mutants(rust_lines)
    rows = [
        ("HUN program", "examples/cube_robot/cube6.hun", count_slashes(open(path("examples", "cube_robot", "cube6.hun"), encoding="utf-8").read().splitlines())),
        ("Rust guard, as shipped (with mistake variants)", "examples/cube_robot/rust_guard.rs", count_slashes(rust_lines)),
        ("Rust guard, mistake-only code removed", "examples/cube_robot/rust_guard.rs", count_slashes(plain)),
        ("Python guard", "examples/guard_compare/guard.py", count_python(open(path("examples", "guard_compare", "guard.py"), encoding="utf-8").read())),
        ("Glue: HUN from Rust (typed API)", "examples/cube_robot/hun_guard.rs", count_slashes(open(path("examples", "cube_robot", "hun_guard.rs"), encoding="utf-8").read().splitlines())),
        ("Glue: HUN from Python (C ABI, ctypes)", "examples/guard_compare/hun_c_abi.py", count_python(open(path("examples", "guard_compare", "hun_c_abi.py"), encoding="utf-8").read())),
    ]
    print("| what | file | lines |")
    print("|---|---|---:|")
    for what, f, n in rows:
        print(f"| {what} | `{f}` | {n} |")
    if show:
        print("\n--- rust_guard.rs with mistake-only code removed ---")
        print("\n".join(plain))


if __name__ == "__main__":
    main()
