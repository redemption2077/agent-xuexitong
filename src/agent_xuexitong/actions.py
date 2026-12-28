"""Route every server-side mutation through the same expiring, one-shot confirmation."""

from __future__ import annotations

from collections.abc import Callable

from .common import Problem, public, require, text
from .journal import Journal
from .registry import command

handlers: dict[str, Callable] = {}


def executor(*kinds):
    def register(fn):
        for kind in kinds:
            if kind in handlers:
                raise ValueError(kind)
            handlers[kind] = fn
        return fn

    return register


def prepare(client, kind, target, label, body, preview, ttl=600):
    require(
        label == text(label, 512) and "\n" not in label,
        "INVALID_TARGET",
        "操作对象含有无法安全显示的字段。",
    )
    require(
        public(preview) == preview, "INVALID_PREVIEW", "内容过长、含隐藏字符或敏感链接，无法原样预览。"
    )
    require(kind in handlers and label, "NO_HANDLER", "没有对应的操作。")
    return {**Journal().prepare(client, kind, target, label, body, ttl=ttl), "preview": preview}


@command(access="commit")
def confirm(client, ticket: str, target: str):
    """实际执行一次。必须先展示预览并经本人同意，原样提供 ticket 和 target。未核实时不得重发。"""
    j = Journal()
    kind, body = j.claim(client, ticket, target)
    try:
        result = handlers[kind](client, body)
        require(
            result.get("state") in {"verified", "uncertain", "accepted", "opened", "rejected"},
            "BAD_RECEIPT",
            "未能核实操作结果。",
        )
    except Exception as exc:
        if client.started:
            result = {
                "state": "uncertain",
                "message": "操作可能已经生效。请核对平台记录，不要重复操作。",
            }
        elif isinstance(exc, Problem):
            result = {"state": "stale", "code": exc.code, "message": exc.message}
        else:
            result = {"state": "stale", "message": "提交前复核失败，未发出写请求。"}
    j.finish(
        ticket,
        result["state"],
        {k: result[k] for k in ("state", "message", "verified", "code") if k in result},
    )
    return {"ticket": ticket, "action": kind, "target": target, **result}


@command(online=False)
def actions(client, ticket: str = ""):
    """本机近 30 条操作记录。只读，不会重新发起操作。"""
    return Journal().records(client.owner, ticket)


@command(online=False, access="local")
def cancel(client, ticket: str):
    """取消未执行的预览，不能撤回已发出的请求。"""
    return Journal().cancel(client.owner, ticket)
