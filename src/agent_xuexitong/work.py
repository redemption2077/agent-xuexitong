"""Independent assignment lifecycle. Never address a mutable list index on write."""

from __future__ import annotations

import time
from datetime import datetime
from typing import Annotated, Literal
from urllib.parse import urljoin, urlsplit

from pydantic import Field

from . import forms
from ._read.client import is_homework_pending, nearest_datetime_for, parse_homework_detail
from .actions import executor, prepare
from .client import course_key, course_summary, params, work_link
from .common import CN, Problem, require
from .files import download_stream
from .network import REDIRECT
from .registry import command


def _page(client, c, item, *, writing=False, preview=False):
    target = work_link(item["url"], c, item["work_id"])
    for _ in range(4):
        mode = urlsplit(target).path.split("/")[-1]
        if mode == "dowork" and not writing:
            raise Problem(
                "OPEN_FORM_REQUIRED", "仅提供作答入口。若要打开作答页，请明确指定 open_form。"
            )
        res = client.get(target, allow_redirects=False)
        if res.status_code in REDIRECT:
            target = work_link(urljoin(target, res.headers["Location"]), c, item["work_id"])
            continue
        require(res.status_code == 200, "PAGE_UNAVAILABLE", "作业页暂时不可用。")
        if preview:
            return parse_homework_detail(res.text)
        writable = writing and mode == "dowork" and item["status"].strip() in forms.ACTIVE
        form = forms.parse_form(res.text, target, item["title"], item["work_id"], allow_write=writable)
        if writable:
            answer = params(item["url"]).get("answerid", [""])[0]
            forms.validate_target(form, c, item["work_id"], answer)
        if not writable:
            form.issues.append("当前为只读预览，或作业不可提交。")
        return form
    raise Problem("REDIRECT", "作业跳转次数过多。")


@command(access="preview")
def assignment(client, course: str, work_id: str, open_form: bool = False):
    """查看作业要求、题号、选项和附件。open_form 为真会打开作答页，可能记录开始时间。"""
    c = client.course(course)
    item = client.work(c, work_id)
    form = _page(client, c, item, writing=open_form)
    return {"course": course_summary(c), "status": item["status"], **form.show()}


@command(access="file")
def assignment_file(client, course: str, work_id: str, ref: str, open_form: bool = False):
    """按 assignment 返回的 ref 下载一份教师附件或题图。仅支持页面公开给本人的直链。"""
    c = client.course(course)
    form = _page(client, c, client.work(c, work_id), writing=open_form)
    hits = [x for x in form.resources if x["ref"] == ref and x["downloadable"]]
    require(len(hits) == 1, "NO_FILE", "附件已变化，或仅能在官方页面查看。")
    item = hits[0]
    return download_stream(client, item["url"], suggested=item["name"])


@command
def deadlines(
    client,
    course: str = "",
    offset: Annotated[int, Field(ge=0)] = 0,
    limit: Annotated[int, Field(ge=1, le=30)] = 10,
):
    """未交作业截止时间。跨课程分批查询，明确返回失败课程、未知时间和下一页。"""
    from .overview import scoped_courses

    all_courses = [client.course(course)] if course else scoped_courses(client)
    rows: list[dict] = []
    errors = []
    today = datetime.now(CN).date()
    for n, c in enumerate(all_courses[offset : offset + limit]):
        if n:
            time.sleep(0.45)
        try:
            items = client.work_items(c)
        except Problem as exc:
            if exc.code in ("LOGIN_REQUIRED", "VERIFICATION", "ACCOUNT_CHANGED"):
                raise
            errors.append({"course": course_key(c), "reason": exc.code})
            continue
        except (RuntimeError, ValueError):
            errors.append({"course": course_key(c), "reason": "INCOMPLETE_LIST"})
            continue
        for item in items:
            if not is_homework_pending(item["status"]):
                continue
            detail = {}
            try:
                if item["work_id"] and len(rows) < 40:
                    if rows:
                        time.sleep(0.35)
                    detail = _page(client, c, item, preview=True)
                else:
                    errors.append({"course": course_key(c), "reason": "DETAIL_LIMIT_OR_NO_ID"})
            except Problem as exc:
                if exc.code in ("LOGIN_REQUIRED", "VERIFICATION", "ACCOUNT_CHANGED"):
                    raise
                errors.append(
                    {"course": course_key(c), "work_id": item["work_id"], "reason": exc.code}
                )
            raw = detail.get("deadline")
            due = nearest_datetime_for(raw, today) if raw else None
            rows.append(
                {
                    "course": course_summary(c),
                    "work_id": item["work_id"],
                    "title": item["title"],
                    "status": item["status"],
                    "deadline": due.isoformat() if due else None,
                    "year_estimated": bool(raw and len(raw.split(" ")[0].split("-")) == 2),
                }
            )
    end = offset + limit
    return {
        "items": sorted(rows, key=lambda r: r["deadline"] or "z"),
        "errors": errors,
        "total_courses": len(all_courses),
        "next_offset": end if end < len(all_courses) else None,
        "complete": not errors and offset == 0 and end >= len(all_courses),
    }


@command
def grades(
    client,
    course: str,
    offset: Annotated[int, Field(ge=0)] = 0,
    limit: Annotated[int, Field(ge=1, le=30)] = 10,
):
    """读取已发布的作业分数。没有显示的分数保留为空，不作为零分。"""
    c = client.course(course)
    items = [i for i in client.work_items(c) if i["status"] in {"已批阅", "已批改", "已完成"}]
    results: list[dict] = []
    for item in items[offset : offset + limit]:
        if results:
            time.sleep(0.35)
        detail = _page(client, c, item, preview=True)
        results.append(
            {
                "work_id": item["work_id"],
                "title": item["title"],
                "status": item["status"],
                "score": detail.get("score"),
                "maximum": detail.get("full_score"),
            }
        )
    return {"items": results, "next_offset": offset + limit if offset + limit < len(items) else None}


def plan_form(client, c, form, mode, answers, files, *, extra=None):
    clean = forms.validate(form, answers, files, draft=mode == "draft")
    manifest = forms.file_manifest(files)
    key = course_key(c)
    body = {
        "course": key,
        "item": form.item_id,
        "snapshot": form.snapshot(),
        "answers": clean,
        "files": manifest,
        "mode": mode,
        **(extra or {}),
    }
    kind = "quiz" if form.quiz else mode
    task = {"draft": "暂存作业", "submit": "正式提交作业", "quiz": "正式提交章节测验"}[kind]
    label = f"{task} · {c['name']} [{key}] · {form.title} [{form.item_id}]"
    return prepare(
        client,
        kind,
        ["quiz" if form.quiz else "work", key, form.item_id],
        label,
        body,
        {
            "mode": task,
            "title": form.title,
            "questions": len(form.questions),
            "answers": clean,
            "files": manifest,
        },
    )


@command(access="preview")
def prepare_homework(
    client,
    course: str,
    work_id: str,
    answers: dict[str, str | list[str]],
    mode: Literal["draft", "submit"] = "draft",
    files: dict[str, str] | None = None,
):
    """预览草稿或正式交卷，不上传。answers 为题号到答案的映射，填空用数组，files 为题号到待交文件名。"""
    c = client.course(course)
    item = client.work(c, work_id)
    require(item["status"] in forms.ACTIVE, "CLOSED", "作业已交、截止或未明确开放。")
    form = _page(client, c, item, writing=True)
    return plan_form(client, c, form, mode, answers, files or {})


@executor("draft", "submit")
def commit_homework(client, body):
    c = client.course(body["course"])
    item = client.work(c, body["item"])
    require(item["status"] in forms.ACTIVE, "CLOSED", "已提交或不可作答。")
    form = _page(client, c, item, writing=True)
    try:
        receipt = forms.execute_form(client, form, body)
    except Exception:
        if not client.started:
            raise
        receipt = "uncertain"
    if body["mode"] == "draft":
        return {
            "state": receipt,
            "verified": False,
            "message": "仅暂存，未正式交卷。请核对草稿。"
            if receipt == "accepted"
            else "未确认草稿保存。",
        }
    fresh = client.work(c, body["item"])
    changed = fresh["status"] in forms.FINISHED and fresh["title"] == item["title"]
    return {
        "state": "verified" if changed else "rejected" if receipt == "rejected" else "uncertain",
        "response": receipt,
        "verified": changed,
        "platform_status": fresh["status"],
        "message": "已回查到平台提交记录。" if changed else "没有回查到已交记录，请打开官方页面核对。",
    }
