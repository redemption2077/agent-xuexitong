"""Bounded reader for Chaoxing IM text and activity cards.
Field layout adapted from XueQian17654/ChaoXingMessageMCP, MIT.
"""

from __future__ import annotations

import base64
import json
from collections import defaultdict

from .common import text


def _number(blob, pos):
    n = 0
    for shift in range(0, 70, 7):
        if pos >= len(blob):
            raise ValueError("truncated number")
        b = blob[pos]
        pos += 1
        n |= (b & 127) << shift
        if b < 128:
            return n, pos
    raise ValueError("oversized number")


def _fields(blob):
    if not isinstance(blob, bytes) or len(blob) > 1024 * 1024:
        raise ValueError("invalid frame")
    out = defaultdict(list)
    pos = 0
    count = 0
    while pos < len(blob):
        count += 1
        if count > 2048:
            raise ValueError("too many fields")
        tag, pos = _number(blob, pos)
        number, wire = divmod(tag, 8)
        if not number:
            raise ValueError("invalid field")
        if wire == 0:
            item, pos = _number(blob, pos)
            out[number].append(item)
        elif wire in (1, 2, 5):
            size = 8 if wire == 1 else 4
            if wire == 2:
                size, pos = _number(blob, pos)
            if pos + size > len(blob):
                raise ValueError("invalid length")
            if wire == 2:
                out[number].append(blob[pos : pos + size])
            pos += size
        else:
            raise ValueError("unknown wire type")
    return out


def _first(row, key, default=b""):
    return row.get(key, [default])[0]


def _str(row, key):
    value = _first(row, key)
    if not isinstance(value, bytes):
        raise ValueError("expected text")
    return value.decode("utf-8", errors="replace")


def _card(raw):
    if not isinstance(raw, dict):
        return None
    for tag, name, title in [
        ("att_chat_course", "课程活动", "title"),
        ("att_clouddisk", "文件", "name"),
        ("att_topic", "讨论", "content"),
        ("att_web", "网页", "title"),
    ]:
        value = raw.get(tag)
        if isinstance(value, dict):
            return {
                "type": text(value.get("atypeName") or name, 48),
                "title": text(value.get(title) or "", 512),
            }
    return {"type": "附件", "title": ""}


def decode(encoded):
    if not isinstance(encoded, str) or len(encoded) > 1400000:
        raise ValueError("message too large")
    top = _fields(base64.b64decode(encoded, validate=True))
    body = _fields(_first(top, 6))
    sender = _str(_fields(_first(body, 2)), 2)
    stamp = _first(top, 4, 0)
    mid = _first(top, 1, 0)
    if not isinstance(stamp, int) or not isinstance(mid, int) or not stamp or not mid:
        raise ValueError("missing message id/time")
    content = _str(_fields(_first(body, 4)), 2)
    cards = []
    for extra in body.get(5, [])[:64]:
        pair = _fields(extra)
        if _str(pair, 1) != "attachment":
            continue
        try:
            raw = json.loads(_str(pair, 6))
        except (ValueError, RecursionError):
            continue
        for item in (raw if isinstance(raw, list) else [raw])[:30]:
            card = _card(item)
            if card:
                cards.append(card)
    return {
        "id": str(mid),
        "ts": stamp,
        "sender_id": text(sender, 128),
        "text": text(content, 12000),
        "cards": cards,
        "non_text": not bool(content or cards),
    }
