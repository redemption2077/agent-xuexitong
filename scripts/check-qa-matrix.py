#!/usr/bin/env python3
"""Check the manually reviewed evidence ledger against the built CLI. Offline only."""
import argparse
import csv
import datetime
import json
import re
import subprocess
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
QA = ROOT / "docs" / "qa"
GRADES = ("L0", "L1", "L2", "L3", "L4", "L5", "本机未验", "本机隔离", "本机实测")


def require(condition, reason):
    if not condition:
        raise SystemExit(reason)


def table(name, width):
    with (QA / name).open(encoding="utf-8-sig", newline="") as stream:
        data = list(csv.reader(stream))
    require(len(data) >= 2, f"{name} has no evidence")
    for n, row in enumerate(data, 1):
        require(len(row) == width, f"{name} row {n} has a wrong column count")
        for cell in row:
            require(cell.strip() and cell.lstrip()[0] not in "=+-@", f"Check {name} row {n}")
    return data[1:]


def check(binary):
    # No access to a session, no network request, no automatic grade assignment.
    schema = json.loads(subprocess.check_output([binary, "schema", "--json"], cwd=ROOT))
    declared = {"ax_" + key for key in schema}
    doc = (ROOT / "docs" / "COMMANDS.md").read_text(encoding="utf-8")
    names = re.findall(r"\| `(ax_[a-z0-9_]+)` \|", doc)
    require(set(names) == declared and len(names) == len(declared), "Regenerate docs/COMMANDS.md")
    ledger = table("operations.csv", 12)
    actual = Counter(row[0] for row in ledger)
    require(
        set(actual) == declared,
        f"Missing or obsolete rows: {sorted(set(actual) ^ declared)}",
    )
    counts = Counter()
    for name, area, access, source, _, grade, _, date, _, _, _, proof in ledger:
        require(actual[name] == 1, f"Duplicate tool {name}")
        require(grade in GRADES, f"Unknown grade for {name}")
        require(access in ("Read", "Preview", "Commit", "Local", "File", "Session"), name)
        require(source.startswith("crates/") and (ROOT / source).is_file(), f"Check {source}")
        datetime.date.fromisoformat(date)
        for part in proof.split(" | "):
            if part.startswith("scripts/"):
                require((ROOT / part).is_file(), f"Missing witness {part}")
        counts[grade] += 1
    pins = table("upstream.csv", 10)
    unique = set()
    for repo, sha, head, path, _, _, size, depth, _, url in pins:
        require(re.fullmatch(r"[\w.-]+/[\w.-]+", repo), repo)
        for revision in (sha, head):
            require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", revision), repo)
        require(url.startswith(f"https://github.com/{repo}/blob/{sha}/"), repo)
        require(int(size) > 0 and 0 < int(depth) <= 60, repo)
        key = (repo, sha, path)
        require(key not in unique, f"Duplicate upstream reference {key}")
        unique.add(key)
    print(f"{len(ledger)} operations, {len(pins)} upstream paths in {len({p[0] for p in pins})} projects")
    print(", ".join(f"{level} {counts[level]}" for level in GRADES))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", nargs="?", default="target/debug/axxt")
    check(parser.parse_args().binary)
