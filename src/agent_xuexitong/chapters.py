"""Chapter tree, typed cards and real quiz forms.

The card and quiz layouts follow C010s2/cx-mcp (MIT). A missing field never
proves completion. Only an existing, matched job can transition to verified.
"""

from __future__ import annotations

import json
import re
from urllib.parse import urlencode, urlsplit

from bs4 import BeautifulSoup

from . import forms
from ._read.client import URL_CHAPTER, hidden_value
from .actions import executor
from .client import course_summary, params
from .common import Problem, digits, require, text
from .network import MOOC
from .registry import command
from .work import plan_form


def parse_tree(html):
    soup = BeautifulSoup(html, "html.parser")
    items = {}
    for tag in soup.select(
        'a[href*="studentstudy"], .chapter_item[id^="cur"], .chapter_item[onclick]'
    ):
        value = params(tag.get("href", "")).get("chapterid", [""])[0]
        if not value:
            m = re.search(
                r"""toOld\(\s*['"]\d+['"]\s*,\s*['"](\d+)['"]""", str(tag.get("onclick") or "")
            )
            value = m[1] if m else str(tag.get("id") or "").removeprefix("cur")
        if not re.fullmatch(r"\d{1,24}", value):
            continue
        number = tag.select_one(".catalog_sbar,.chapterNumber")
        title = tag.select_one(".articlename") or tag
        label = title.get("title") or title.get("aria-label") or title.get_text(" ", strip=True)
        if value not in items:
            items[value] = {
                "chapter_id": value,
                "number": number.get_text(strip=True) if number else "",
                "title": text(label, 250),
                "locked": "暂未开放" in tag.get_text(),
            }
    summary = re.search(r"已完成任务点\s*[:：]\s*(\d+)\s*/\s*(\d+)", soup.get_text(" ", strip=True))
    require(
        items or summary or re.search("暂无章节|暂无内容", soup.get_text()),
        "TREE_UNKNOWN",
        "未识别到课程章节，请检查课程是否开放。",
    )
    return {
        "progress": {"finished": int(summary[1]), "total": int(summary[2])} if summary else None,
        "items": list(items.values()),
    }


def chapter_tree(client, c):
    shell = client.fetch_course_page(c)
    token = hidden_value(shell, "enc")
    response = client.get(
        URL_CHAPTER,
        params={
            "courseid": c["courseid"],
            "clazzid": c["clazzid"],
            "cpi": c["cpi"],
            "enc": token,
            "openc": hidden_value(shell, "openc"),
            "fromMiddle": 1,
            "ut": "s",
        },
    )
    try:
        result = parse_tree(response.text)
    except Problem as err:
        if err.code != "TREE_UNKNOWN":
            raise
        result = None
    old = hidden_value(shell, "oldenc") or token
    if (not result or not result["items"]) and old:
        other = client.get(
            MOOC + "/mooc-ans/mycourse/studentcourse",
            params={"courseId": c["courseid"], "clazzid": c["clazzid"], "enc": old},
        )
        extra = parse_tree(other.text)
        if result and result["progress"]:
            extra["progress"] = result["progress"]
        result = extra
    require(result, "TREE_UNKNOWN", "未能确认课程章节。")
    return result


def cards_url(c, chapter_id):
    return (
        MOOC
        + "/mooc-ans/knowledge/cards?"
        + urlencode(
            {
                "clazzid": c["clazzid"],
                "courseid": c["courseid"],
                "knowledgeid": digits(chapter_id),
                "num": 0,
                "ut": "s",
                "cpi": c["cpi"],
                "mooc2": 1,
            }
        )
    )


def parse_cards(html):
    decoder = json.JSONDecoder()
    empty = False
    for match in re.finditer(r"\bmArg\s*=\s*(?=\{)", html):
        try:
            data, _ = decoder.raw_decode(html, match.end())
        except ValueError:
            continue
        if not isinstance(data, dict) or not isinstance(data.get("attachments"), list):
            continue
        if not data["attachments"]:
            empty = True
            continue
        rows = []
        for att in data["attachments"]:
            prop = att.get("property") or {}
            kind = att.get("type", "other")
            if prop.get("module") == "insertbook":
                kind = "book"
            if kind in ("workid", "work"):
                kind = "quiz"
            if prop.get("module") == "insertaudio":
                kind = "audio"
            job = str(att.get("jobid") or prop.get("_jobid") or "")
            state = "unknown"
            if att.get("isPassed") is True:
                state = "passed"
            elif att.get("job") is True:
                state = "pending"
            elif not job:
                state = "optional"
            rows.append(
                {
                    "job_id": job,
                    "kind": kind,
                    "state": state,
                    "name": text(
                        prop.get("name") or prop.get("title") or prop.get("bookname") or kind, 256
                    ),
                    "duration": att.get("attDuration"),
                    "requires_person": bool(att.get("randomFaceCaptureTimeList")),
                    "_item": att,
                    "_defaults": data.get("defaults") or {},
                }
            )
        return rows
    require(
        empty or re.search("暂无任务点|暂无内容|暂无章节内容|该章节无内容|没有任务点", html),
        "CARDS_UNKNOWN",
        "未识别到任务点结构，未判定为完成。",
    )
    return []


def load_tasks(client, c, chapter_id, *, check=True):
    if check:
        hits = [
            row for row in chapter_tree(client, c)["items"] if row["chapter_id"] == digits(chapter_id)
        ]
        require(
            len(hits) == 1 and not hits[0]["locked"],
            "CHAPTER_UNAVAILABLE",
            "章节未开放或不属于该课程。",
        )
    response = client.get(cards_url(c, chapter_id))
    rows = parse_cards(response.text)
    for row in rows:
        for k, expected in (
            ("courseid", c["courseid"]),
            ("clazzId", c["clazzid"]),
            ("knowledgeid", chapter_id),
        ):
            require(
                not row["_defaults"].get(k) or str(row["_defaults"][k]) == expected,
                "CHAPTER_CHANGED",
                "任务点所属课程或章节变化。",
            )
    return rows


def select_task(rows, job_id):
    hits = [r for r in rows if job_id and r["job_id"] == job_id]
    require(len(hits) == 1, "JOB_MISSING", "本章节未发现唯一匹配的任务点。")
    return hits[0]


@command
def chapters(client, course: str):
    """列出课程章节、章节编号和平台报告的完成进度。"""
    c = client.course(course)
    return {"course": course_summary(c), **chapter_tree(client, c)}


@command
def tasks(client, course: str, chapter_id: str, pending: bool = False):
    """列出指定章节的视频、文档、图书和测验。unknown 也保留在待核实列表中。"""
    c = client.course(course)
    rows = load_tasks(client, c, chapter_id)
    return {
        "chapter_id": chapter_id,
        "items": [row for row in rows if not pending or row["state"] in ("pending", "unknown")],
        "unknown": sum(r["state"] == "unknown" for r in rows),
    }


def quiz_form(client, c, chapter_id, job_id):
    job = select_task(load_tasks(client, c, chapter_id), job_id)
    require(
        job["kind"] == "quiz" and job["state"] == "pending",
        "QUIZ_UNAVAILABLE",
        "当前不是可作答的章节测验。",
    )
    raw = job["_item"]
    work_id = str((raw.get("property") or {}).get("workid") or "")
    require(work_id, "QUIZ_UNAVAILABLE", "页面没有提供章节测验入口。")
    args = {
        "api": 1,
        "workId": work_id,
        "jobid": job_id,
        "originJobId": job_id,
        "needRedirect": "true",
        "skipHeader": "true",
        "knowledgeid": chapter_id,
        "ktoken": job["_defaults"].get("ktoken", ""),
        "cpi": c["cpi"],
        "ut": "s",
        "clazzId": c["clazzid"],
        "type": "",
        "enc": raw.get("enc", ""),
        "mooc2": "1",
        "courseid": c["courseid"],
    }
    res = client.get(
        MOOC + "/mooc-ans/api/work", params=args, headers={"Referer": cards_url(c, chapter_id)}
    )
    require(
        urlsplit(res.url).hostname == "mooc1.chaoxing.com"
        and urlsplit(res.url).path.endswith("/work/doHomeWorkNew"),
        "QUIZ_UNAVAILABLE",
        "仅支持已开放的常规章节测验。",
    )
    form = forms.parse_form(res.text, res.url, job["name"], job_id, quiz=True, allow_write=True)
    ids = params(res.url)
    real_work = ids.get("workid", [work_id])[0]
    if work_id.isdecimal():
        require(work_id == real_work, "TARGET_CHANGED", "测验编号不符。")
    forms.validate_target(form, c, real_work, ids.get("workanswerid", [""])[0], job_id, chapter_id)
    return form


@command(access="preview")
def quiz(client, course: str, chapter_id: str, job_id: str):
    """打开指定章节测验并读取可见题目。平台可能记录打开时间。"""
    return quiz_form(client, client.course(course), chapter_id, job_id).show()


@command(access="preview")
def prepare_quiz(
    client, course: str, chapter_id: str, job_id: str, answers: dict[str, str | list[str]]
):
    """预览本人的章节测验答案，尚未提交。仅限指定章节的常规测验。"""
    c = client.course(course)
    return plan_form(
        client,
        c,
        quiz_form(client, c, chapter_id, job_id),
        "quiz",
        answers,
        {},
        extra={"chapter_id": chapter_id},
    )


@executor("quiz")
def commit_quiz(client, body):
    c = client.course(body["course"])
    chapter_id = body["chapter_id"]
    form = quiz_form(client, c, chapter_id, body["item"])
    try:
        receipt = forms.execute_form(client, form, body)
    except Exception:
        if not client.started:
            raise
        receipt = "uncertain"
    current = select_task(load_tasks(client, c, chapter_id, check=False), body["item"])
    passed = current["state"] == "passed"
    return {
        "state": "verified" if passed else "rejected" if receipt == "rejected" else "uncertain",
        "verified": passed,
        "platform": current["state"],
        "response": receipt,
    }
