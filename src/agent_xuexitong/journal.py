"""One-use, expiring actions. Concurrent clients share a private SQLite journal."""

from __future__ import annotations

import json
import os
import secrets
import sqlite3
import time
from contextlib import contextmanager

from .common import canonical, fingerprint, home, require

TTL = 600
RETENTION = 7 * 86400


class Journal:
    def __init__(self):
        self.path = home() / "actions.sqlite3"
        require(not self.path.is_symlink(), "UNSAFE_FILE", "操作记录不能为符号链接。")
        fd = os.open(
            self.path, os.O_CREAT | os.O_APPEND | os.O_WRONLY | getattr(os, "O_NOFOLLOW", 0), 0o600
        )
        os.close(fd)
        with self.transaction() as db:
            db.execute("""CREATE TABLE IF NOT EXISTS actions(
            ticket TEXT PRIMARY KEY, owner TEXT NOT NULL, scope TEXT NOT NULL,
            target TEXT NOT NULL, kind TEXT NOT NULL, label TEXT NOT NULL, issued INTEGER NOT NULL,
            expires INTEGER NOT NULL, state TEXT NOT NULL, body TEXT, result TEXT)""")
            db.execute("CREATE INDEX IF NOT EXISTS lookup ON actions(owner, target, state)")
            self.clean(db)

    @contextmanager
    def transaction(self):
        db = sqlite3.connect(self.path, timeout=5, isolation_level=None)
        db.row_factory = sqlite3.Row
        try:
            db.execute("PRAGMA secure_delete=ON")
            db.execute("BEGIN IMMEDIATE")
            yield db
            db.commit()
        finally:
            db.close()

    def clean(self, db):
        now = int(time.time())
        db.execute(
            "UPDATE actions SET state='expired',body=NULL WHERE state='pending' AND expires<=?", (now,)
        )
        db.execute(
            "UPDATE actions SET state='uncertain',body=NULL WHERE state='running' AND issued<?",
            (now - 1800,),
        )
        db.execute(
            "DELETE FROM actions WHERE issued<? AND state NOT IN ('running','uncertain')",
            (now - RETENTION,),
        )

    def prepare(self, client, kind, target, label, body, *, ttl=TTL):
        uid, scope = client.owner, client.scope
        ticket = secrets.token_urlsafe(20)
        now = int(time.time())
        body_text = canonical(body)
        require(len(body_text.encode()) <= 1024**2, "TOO_LARGE", "预览超过限制。")
        key = fingerprint(target)
        with self.transaction() as db:
            self.clean(db)
            blocked = db.execute(
                """SELECT ticket FROM actions WHERE owner=? AND target=?
                AND state IN ('running','uncertain')""",
                (uid, key),
            ).fetchone()
            require(
                not blocked,
                "CHECK_PREVIOUS",
                "同一目标还有执行中或待核实的操作。请查看记录，勿重复提交。",
                ticket=blocked["ticket"] if blocked else "",
            )
            db.execute(
                """UPDATE actions SET state='replaced',body=NULL WHERE owner=?
                          AND target=? AND state='pending'""",
                (uid, key),
            )
            db.execute(
                "INSERT INTO actions VALUES(?,?,?,?,?,?,?,?,'pending',?,NULL)",
                (ticket, uid, scope, key, kind, label, now, now + ttl, body_text),
            )
        return {
            "state": "preview",
            "ticket": ticket,
            "action": kind,
            "target": label,
            "valid_seconds": ttl,
            "account": client.who.get("name", ""),
            "instruction": "核对账号、对象和内容。只有本人明确同意后才调用 confirm。",
        }

    def claim(self, client, ticket, label):
        with self.transaction() as db:
            self.clean(db)
            row = db.execute(
                "SELECT * FROM actions WHERE ticket=? AND owner=? AND scope=?",
                (ticket, client.owner, client.scope),
            ).fetchone()
            require(row is not None, "UNKNOWN_TICKET", "预览不存在、登录已切换或账号不一致。")
            require(
                row["state"] == "pending" and row["issued"] <= time.time() < row["expires"],
                "NOT_PENDING",
                "此预览已失效或已使用，不会重放。",
            )
            require(row["label"] == label, "TARGET_CHANGED", "确认对象必须与预览完全一致。")
            db.execute("UPDATE actions SET state='running',body=NULL WHERE ticket=?", (ticket,))
            return row["kind"], json.loads(row["body"])

    def finish(self, ticket, state, detail):
        require(
            state in {"verified", "uncertain", "rejected", "stale", "accepted", "opened"},
            "INVALID_RECEIPT",
            "未知状态。",
        )
        with self.transaction() as db:
            db.execute(
                "UPDATE actions SET state=?,result=? WHERE ticket=? AND state='running'",
                (state, canonical(detail), ticket),
            )

    def records(self, owner, ticket=""):
        with self.transaction() as db:
            self.clean(db)
            rows = db.execute(
                """SELECT ticket,kind,label,issued,expires,state,result FROM actions
                WHERE owner=? AND (?='' OR ticket=?) ORDER BY issued DESC,rowid DESC LIMIT 30""",
                (owner, ticket, ticket),
            ).fetchall()
            return [
                dict(r) | {"result": json.loads(r["result"]) if r["result"] else None} for r in rows
            ]

    def cancel(self, owner, ticket):
        with self.transaction() as db:
            self.clean(db)
            count = db.execute(
                "UPDATE actions SET state='cancelled',body=NULL WHERE ticket=? AND owner=? AND state='pending'",
                (ticket, owner),
            ).rowcount
            require(count, "NOT_PENDING", "仅能取消未执行的预览。")
        return {"state": "cancelled"}

    def acknowledge(self, owner, ticket, label):
        """CLI-only release after the operator has checked the official record."""
        with self.transaction() as db:
            self.clean(db)
            count = db.execute(
                """UPDATE actions SET state='reviewed' WHERE owner=? AND ticket=?
                AND label=? AND state='uncertain'""",
                (owner, ticket, label),
            ).rowcount
            require(count, "NOT_UNCERTAIN", "没有匹配的待核实操作。")
        return {"state": "reviewed", "replayed": False}

    def wipe(self):
        with self.transaction() as db:
            self.clean(db)
            require(
                not db.execute("SELECT 1 FROM actions WHERE state='running'").fetchone(),
                "BUSY",
                "有操作正在执行，请完成后再退出。",
            )
            db.execute("DELETE FROM actions")
