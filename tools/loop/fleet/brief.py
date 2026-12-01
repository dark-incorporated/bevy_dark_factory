#!/usr/bin/env python3
"""Render a fleet worker brief from a template and a cluster of GitHub issues, or one task (#735, UX-01).

brief.py <issue>... --cluster <slug> --branch <b> --worktree <path> --host <label> [--extra <file>] --out <file>
brief.py --task <file> --cluster <slug> ...   (no issues; the file's text goes in {{TASK}})

An issue is `N` (in --repo) or `owner/repo#N`. The template is brief.md for the editor, brief-family.md for any other
repository, and brief-task.md with --task. Exits 1 with the reason on stderr when `gh` fails, a template file is
missing or any {{PLACEHOLDER}} would survive; never writes a partial brief. A --task with issue numbers, or neither,
is a usage error (exit 2).
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

REPO = "dark-incorporated/bevy_dark_factory"
HERE = Path(__file__).resolve().parent
TEMPLATE = HERE / "brief.md"
FAMILY_TEMPLATE = HERE / "brief-family.md"
TASK_TEMPLATE = HERE / "brief-task.md"
PLACEHOLDER = re.compile(r"\{\{([A-Z_]+)\}\}")


def template_for(repo: str, task: Path | None) -> Path:
    """The brief's template: a task's owns it, then the repository decides."""
    if task is not None:
        return TASK_TEMPLATE
    return TEMPLATE if repo == REPO else FAMILY_TEMPLATE


def split_issue(argument: str, default_repo: str) -> tuple[str, str]:
    """`N` is an issue of the lane's repo; `owner/repo#N` names its own."""
    if "#" in argument:
        repo, _, number = argument.partition("#")
        return repo, number
    return default_repo, argument


def fetch(repo: str, number: str) -> dict | None:
    proc = subprocess.run(
        ["gh", "issue", "view", number, "-R", repo, "--json", "number,title,body"],
        capture_output=True, text=True,
    )
    if proc.returncode != 0:
        print(f"gh issue view {number} -R {repo} failed: {proc.stderr.strip()}", file=sys.stderr)
        return None
    return json.loads(proc.stdout)


def render(template: str, values: dict) -> str:
    """One pass over the template: substituted text (an issue body may quote a placeholder) is never rescanned."""
    unknown = [m for m in PLACEHOLDER.findall(template) if m not in values]
    if unknown:
        raise KeyError(", ".join(sorted(set(unknown))))
    return PLACEHOLDER.sub(lambda m: values[m.group(1)], template)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("issues", nargs="*")
    ap.add_argument("--task")
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--cluster", required=True)
    ap.add_argument("--branch", required=True)
    ap.add_argument("--worktree", required=True)
    ap.add_argument("--host", required=True)
    ap.add_argument("--extra")
    ap.add_argument("--out", required=True)
    a = ap.parse_args()

    task_file = Path(a.task) if a.task else None
    if task_file is not None and a.issues:
        print("brief.py: --task takes no issues", file=sys.stderr)
        return 2
    if task_file is None and not a.issues:
        print("brief.py: give issue numbers, or --task <file>", file=sys.stderr)
        return 2
    if task_file is not None and not task_file.is_file():
        print(f"brief.py: task file not found: {task_file}", file=sys.stderr)
        return 1

    issues = []
    listed = []
    for argument in a.issues:
        repo, number = split_issue(argument, a.repo)
        issue = fetch(repo, number)
        if issue is None:
            return 1
        # The heading names an issue of another repository the way the ISSUES line does; a lane's own keeps `#N`.
        label = f"#{issue['number']}" if repo == a.repo else f"{repo}#{issue['number']}"
        issues.append((label, issue))
        listed.append(label)
    extra = Path(a.extra).read_text() if a.extra else ""
    template_path = template_for(a.repo, task_file)
    if not template_path.is_file():
        print(f"brief.py: template not found: {template_path}", file=sys.stderr)
        return 1
    values = {
        "ISSUES": ", ".join(listed),
        "ISSUE_BODIES": "".join(f"## Issue {label}: {i['title']}\n\n{i['body'] or ''}\n\n" for label, i in issues),
        "CLUSTER": a.cluster,
        "BRANCH": a.branch,
        "WORKTREE": a.worktree,
        "HOST": a.host,
        "EXTRA": extra,
        "REPO": a.repo,
        "TASK": task_file.read_text() if task_file is not None else "",
    }
    template = template_path.read_text()
    try:
        text = render(template, values)
    except KeyError as exc:
        print(f"unknown placeholders in {template_path.name}: {exc.args[0]}", file=sys.stderr)
        return 1
    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    Path(a.out).write_text(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
