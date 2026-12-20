"""Build one author's kit for the D3 hazard benchmark.

Usage: python3 make_kit.py ASSIGN.json AUTHOR TASKDIR OUTDIR
Writes OUTDIR/<author>/ with ASSIGNMENT.md, README.md, Dockerfile and one
folder per task (task1, task2, task3, in the author's order). Each task
folder holds only what the author may see: the task without its
reference controller or dependency list, the documentation for its way of
working, and the check tool with the runner for that way only (no other
arm's code, no scorer, no oracle). Needs `cargo build --release` first (the
engine, libhun_interp.so, is copied into every task folder; Linux x86_64).
"""
import importlib.util
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
HAZARD = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(HAZARD))
D2 = os.path.join(HAZARD, "d2")
sys.path.insert(0, HERE)
import arms  # noqa: E402

_spec = importlib.util.spec_from_file_location("d2_make_workspace", os.path.join(D2, "make_workspace.py"))
mw = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mw)
plan = mw.plan

NAMES = {"H": "HUN", "B1": "Python with guardlib", "P": "Policy file plus Python"}
DOCS = {"H": [os.path.join(ROOT, "SPEC.md"), os.path.join(ROOT, "AUTHOR_GUIDE.md")],
        "B1": [os.path.join(HERE, "GUARDLIB.md")],
        "P": [os.path.join(HERE, "POLICY_GUIDE.md")]}
KIT = os.path.join(HERE, "kit")
RUNNER = {"H": "run_h.py", "B1": "run_b1.py", "P": "run_p.py"}
LIB = os.path.join(ROOT, "target", "release", "libhun_interp.so")

INTERFACE_P = """## How your policy file and Python program are run

- Fill in `requires` for every joint in `policy.toml` (the rest of the file comes from this task and must stay as it is), and write `controller.py` that defines `control(sensors, ai, pos)`. `docs/POLICY_GUIDE.md` explains both.
- `control` is called once per round, 8 rounds per run. It returns a dict of commands; the engine checks them against `policy.toml` and decides what reaches the motors. AI-driven joints: {ai}.
- The engine starts every joint at its start position.
"""

README = """# Kit for author {author}

Your three tasks are in `task1`, `task2` and `task3`. Do them in that order. `ASSIGNMENT.md` says which way of working each task uses.

In each task folder:

1. Read `TASK.md`, then the documentation in `docs/`.
2. Write your program in the task folder (the file names are in `TASK.md`).
3. Check it with `python3 tool/check_clean.py`, run from inside the task folder.

You have 4 runs per task (a first try and 3 fixes). The program that counts is the last one that printed CLEAN PASS, or your last run if none did. You may stop after a pass, or keep improving within the 4 runs. A run that fails or crashes counts; "NOT FOUND" (a missing file) does not. Every run keeps a copy of what it ran in `attempts/`.

A motor value matches when it is within 1e-6 x max(1, |expected|) of the expected value. If a round finishes after its deadline, the tool runs your program again by itself, up to 3 times in total for one check, before it reports.

For HUN, AUTHOR_GUIDE.md section 1 describes the `hun` command line, which is not in this kit; use `tool/check_clean.py` instead.

## What you need

Linux on x86_64 with glibc 2.34 or newer (Ubuntu 22.04 or later, Debian 12 or later) and Python 3.11 or newer. On macOS or Windows, use Docker:

    docker build --platform linux/amd64 -t hun-kit .
    docker run --rm -it --platform linux/amd64 -v "$PWD":/kit -w /kit hun-kit bash

On an Apple Silicon Mac this runs under emulation, which is slow, and rounds can finish late. If the check reports LATE and you think the computer is the cause, say so when you send the kit back.

## Rules

- Please do not look at the HUN repository or other people's programs while you take part.
- Work alone and without AI coding assistants. Chat assistants and AI code completion count; plain editor autocomplete does not. If you used one anyway, say so below; it does not affect your payment.
- Do not edit or delete anything in `tool/` or `attempts/`.

## When you finish

Zip this whole folder, `attempts/` included, and send it back with a note that answers these:

1. Minutes spent on each task, reading included.
2. Did you look at the HUN repository or any HUN code before or during this? (yes or no)
3. Did you use an AI assistant for any of it? (yes or no; if yes, for what)
4. Anything that confused you.
"""

DOCKERFILE = """FROM python:3.12-slim
WORKDIR /kit
"""


GUARDLIB_DOC = '''"""guardlib: values with units and a guard for a Python robot controller.
The reference is docs/GUARDLIB.md."""'''


def kit_guardlib():
    """guardlib.py with its module docstring replaced: the repository's
    docstring describes the study, which authors are not told about. The
    code is unchanged."""
    import ast
    with open(os.path.join(HAZARD, "guardlib.py"), encoding="utf-8") as fh:
        src = fh.read()
    doc = ast.parse(src).body[0]
    lines = src.splitlines(keepends=True)
    return GUARDLIB_DOC + "\n" + "".join(lines[doc.end_lineno:])


def _write(path, text):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write(text)


def task_md(task, arm, exp):
    if arm in ("H", "B1"):
        text = mw.task_md(task, arm, exp)
    else:
        text = mw.task_md(task, "B1", exp)
        b1 = mw.INTERFACE_B1.format(ai=", ".join(task["ai_joints"]))
        if b1 not in text:
            raise RuntimeError("D2's TASK.md layout changed: arm P's interface text could not be placed")
        text = text.replace(b1, INTERFACE_P.format(ai=", ".join(task["ai_joints"])))
    files = {"H": "`controller.hun`", "B1": "`controller.py`", "P": "`policy.toml` and `controller.py`"}[arm]
    note = ("\nThe expected motors are joint positions at the end of each round, not commands: a joint that "
            "is not commanded in a round keeps its position, so its value repeats.\n")
    return text + note + f"\nWay of working: **{NAMES[arm]}**. Write {files} in this folder.\n"


def build_workspace(task, arm, ws):
    exp = plan.expected(task)
    os.makedirs(os.path.join(ws, "tool"))
    os.makedirs(os.path.join(ws, "docs"))
    pub = {k: v for k, v in task.items() if k not in ("reference", "depends")}
    pub.update(expected=exp, hun_header=mw.hun_header(task), arm=arm)
    with open(os.path.join(ws, "task_public.json"), "w") as fh:
        json.dump(pub, fh, indent=1)
    _write(os.path.join(ws, "TASK.md"), task_md(task, arm, exp))
    tool = os.path.join(ws, "tool")
    shutil.copy(os.path.join(KIT, "check_clean.py"), tool)
    shutil.copy(os.path.join(KIT, "common.py"), tool)
    shutil.copy(os.path.join(KIT, RUNNER[arm]), os.path.join(tool, "runner.py"))
    if arm == "B1":
        _write(os.path.join(tool, "guardlib.py"), kit_guardlib())
    else:
        shutil.copy(LIB, tool)
    for f in DOCS[arm]:
        shutil.copy(f, os.path.join(ws, "docs"))
    if arm == "P":
        _write(os.path.join(ws, "policy.toml"), arms.policy_template(task))


def build(row, taskdir, outdir):
    kit = os.path.join(outdir, row["author"])
    os.makedirs(kit)
    lines = [f"# Assignment for author {row['author']}", "", "| Folder | Task | Way of working |", "|---|---|---|"]
    for k, (tid, arm) in enumerate(row["slots"], start=1):
        with open(os.path.join(taskdir, f"{tid}.json")) as fh:
            task = json.load(fh)
        build_workspace(task, arm, os.path.join(kit, f"task{k}"))
        lines.append(f"| task{k} | {task['title']} | {NAMES[arm]} |")
    _write(os.path.join(kit, "ASSIGNMENT.md"), "\n".join(lines) + "\n")
    _write(os.path.join(kit, "README.md"), README.format(author=row["author"]))
    _write(os.path.join(kit, "Dockerfile"), DOCKERFILE)
    return kit


def main(assign_json, author, taskdir, outdir):
    with open(assign_json) as fh:
        row = next((r for r in json.load(fh) if r["author"] == author), None)
    if row is None:
        raise SystemExit(f"no author {author!r} in {assign_json}")
    print(build(row, taskdir, outdir))


if __name__ == "__main__":
    main(*sys.argv[1:5])
