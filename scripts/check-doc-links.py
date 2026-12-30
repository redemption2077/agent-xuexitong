#!/usr/bin/env python3
"""Check local links in tracked Markdown without compiling the CLI or contacting websites."""
import re
import subprocess
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
files = subprocess.check_output(["git", "ls-files", "-z", "*.md"], cwd=ROOT).decode().split("\0")
pages = {ROOT / name: (ROOT / name).read_text(encoding="utf-8") for name in files if name}


def anchors(page):
    for heading in re.findall(r"^#{1,6}\s+(.+)$", page, re.MULTILINE):
        yield re.sub(r"[^\w -]", "", heading.lower()).strip().replace(" ", "-")


errors = []
count = 0
for path, page in pages.items():
    for link, src in re.findall(r'\]\(([^\s)]+)\)|<img\b[^>]*\bsrc="([^"]+)"', page):
        ref = urlsplit(link or src)
        if ref.scheme or ref.netloc:
            continue
        target = (path.parent / unquote(ref.path)).resolve() if ref.path else path
        count += 1
        if not target.is_relative_to(ROOT) or not target.exists():
            errors.append(f"{path.relative_to(ROOT)}: missing {link or src}")
        elif ref.fragment and target in pages and unquote(ref.fragment) not in anchors(pages[target]):
            errors.append(f"{path.relative_to(ROOT)}: missing heading {link or src}")

if errors:
    raise SystemExit("\n".join(errors))
print(f"Checked {count} local links in {len(pages)} Markdown files")
