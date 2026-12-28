"""Cross-course views that preserve unknown and incomplete results."""

from __future__ import annotations

import time
from typing import Annotated

from pydantic import Field

from .chapters import chapter_tree
from .client import course_key, course_summary
from .common import Problem, get_json, home, put_json, require
from .reads import notices, schedule
from .registry import command

PageSize = Annotated[int, Field(ge=1, le=30)]
Offset = Annotated[int, Field(ge=0)]


def _term_file(client):
    return home() / f"term-{client.owner}.json"


def scoped_courses(client):
    current = get_json(_term_file(client))
    all_courses = client.fetch_courses()
    if not current:
        return all_courses
    by_key = {course_key(c): c for c in all_courses}
    unavailable = [k for k in current if k not in by_key]
    require(not unavailable, "TERM_CHANGED", "所选课程已变化，请核对本学期范围。", missing=unavailable)
    return [by_key[k] for k in current]


@command
def term(client):
    """当前跨课查询范围。本机没有选课记录时使用全部课程。"""
    return {
        "selection": get_json(_term_file(client)) or "all",
        "items": [course_summary(c) for c in scoped_courses(client)],
    }


@command(access="local")
def set_term(client, keys: list[str]):
    """按 courses 中精确的 key 设置本人本学期跨课查询范围。空数组恢复全部课程，仅修改本机。"""
    known = {course_key(c) for c in client.fetch_courses()}
    require(
        len(keys) == len(set(keys)) and set(keys) <= known,
        "INVALID_COURSES",
        "不接受重复、未知或模糊的课程编号。",
    )
    put_json(_term_file(client), keys)
    return term(client)


@command
def progress(client, offset: Offset = 0, limit: PageSize = 10):
    """跨课任务点完成情况。未返回总数或失败的条目独立标出，不计为完成。"""
    courses = scoped_courses(client)
    result: list[dict] = []
    complete = offset == 0 and len(courses) <= limit
    for course in courses[offset : offset + limit]:
        entry = {"course": course_summary(course), "progress": None}
        if result:
            time.sleep(0.45)
        try:
            entry["progress"] = chapter_tree(client, course)["progress"]
        except Problem as err:
            if err.code in ("LOGIN_REQUIRED", "ACCOUNT_CHANGED", "VERIFICATION"):
                raise
            entry["reason"] = err.code
        except (ValueError, RuntimeError):
            entry["reason"] = "UNKNOWN_PAGE"
        if entry["progress"] is None:
            complete = False
        result.append(entry)
    return {
        "items": result,
        "complete": complete,
        "next_offset": offset + limit if offset + limit < len(courses) else None,
    }


@command
def brief(client, offset: Offset = 0, limit: PageSize = 10):
    """今日课程、近期未读通知和分批未交作业。部分来源失败时保留其他数据并返回原因。"""
    from .work import deadlines

    result: dict = {"complete": True, "errors": {}}
    for daily, fn in (
        ("today", lambda: schedule(client, view="today")),
        ("notices", lambda: notices(client, unread=True, limit=5)),
        ("homework", lambda: deadlines(client, offset=offset, limit=limit)),
    ):
        try:
            result[daily] = fn()
        except (Problem, ValueError, RuntimeError) as exc:
            if isinstance(exc, Problem) and exc.code in (
                "LOGIN_REQUIRED",
                "VERIFICATION",
                "ACCOUNT_CHANGED",
            ):
                raise
            result["errors"][daily] = exc.code if isinstance(exc, Problem) else "RESPONSE"
    result["complete"] = not result["errors"] and result.get("homework", {}).get("complete", False)
    return result
