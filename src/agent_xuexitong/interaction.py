"""Typed polls and questionnaires; a verified official-page handoff for other widgets."""

from __future__ import annotations

from urllib.parse import urlencode, urlsplit

from bs4 import BeautifulSoup

from . import forms
from ._read.client import URL_STUMIDDLE
from .actions import executor, prepare
from .attendance import active
from .browser import ensure_browser
from .client import course_key
from .common import digits, fingerprint, require, text
from .network import MOBILE
from .registry import command
from .study import start_window, update


def clean_html(raw):
    return text(BeautifulSoup(str(raw or ""), "html.parser").get_text(" ", strip=True), 4000)


def questions_of(activity, payload):
    data = payload.get("data") or {}
    items = data.get("questionlist")
    require(
        isinstance(items, list) and 0 < len(items) <= 100,
        "NO_QUESTIONS",
        "请使用官方课程页查看此活动。",
    )
    questions = []
    for row in items or []:
        options = [
            {"value": str(opt.get("name", "")), "content": clean_html(opt.get("content"))}
            for opt in row.get("answer") or []
            if isinstance(opt, dict)
        ]
        question = {
            "id": digits(row.get("id", "")),
            "type": int(row.get("type", 0)),
            "title": clean_html(row.get("content")),
            "required": str(row.get("ismust", 1)) == "1",
            "options": options,
        }
        require(
            question["type"] in (0, 1, 4, 16) and (options or question["type"] == 4),
            "UNKNOWN_WIDGET",
            "活动含有未支持的题型，请在官方页面查看。",
        )
        require(
            all(o["value"] and o["content"] for o in options)
            and len(options) == len({o["value"] for o in options}),
            "AMBIGUOUS",
            "选项未能唯一识别。",
        )
        questions.append(question)
    require(len(questions) == len({x["id"] for x in questions}), "AMBIGUOUS", "活动题目编号重复。")
    if activity["type_id"] == 43:
        require(
            len(questions) == 1 and questions[0]["type"] in (0, 16),
            "UNKNOWN_WIDGET",
            "仅支持单题单选投票。",
        )
    posted = data.get("pptUserAttend")
    info = data.get("pptActive") or {}
    require(
        str(info.get("id") or activity["id"]) == activity["id"], "STALE", "活动详情与活动编号不符。"
    )
    return {
        "activity": activity["id"],
        "kind": "poll" if activity["type_id"] == 43 else "survey",
        "title": activity["title"],
        "participated": bool(posted) or activity["participated"],
        "questions": questions,
    }


def questionnaire(client, c, aid, writing=False):
    row = active(client, c, aid, before=writing)
    require(row["type_id"] in (14, 43), "WRONG_ACTIVITY", "请选择投票或问卷。")
    payload = client.get(MOBILE + "/v2/apis/quiz/quizDetail", params={"activeId": aid}).json()
    result = questions_of(row, payload)
    if writing:
        require(result["participated"] is False, "ALREADY_OR_UNKNOWN", "可能已参加，未重复发送。")
    return result


@command
def poll(client, course: str, activity_id: str):
    """读取本人课程中投票或问卷的题干、选项和参与状态。"""
    return questionnaire(client, client.course(course), activity_id)


def validate_choices(form, answers):
    result = {}
    require(
        answers and set(answers) <= {q["id"] for q in form["questions"]},
        "INVALID_OPTIONS",
        "缺少答案或题号不符。",
    )
    for q in form["questions"]:
        key = q["id"]
        raw = answers.get(key, [])
        choices = [raw] if isinstance(raw, str) else raw
        if not choices:
            require(not q["required"] and form["kind"] != "poll", "MISSING", "存在未填的必答题。")
            continue
        require(
            all(x.strip() and len(x) <= 3000 for x in choices) and len(set(choices)) == len(choices),
            "BAD_OPTION",
            "不支持空答案或重复选项。",
        )
        if q["type"] != 4:
            require(
                set(choices) <= {item["value"] for item in q["options"]}, "BAD_OPTION", "选项不存在。"
            )
        if q["type"] != 1:
            require(len(choices) == 1, "BAD_OPTION", "该题仅能选择一个答案。")
        result[key] = choices
    require(result, "MISSING", "问卷必须包含答案。")
    return result


@command(access="preview")
def prepare_poll(client, course: str, activity_id: str, answers: dict[str, str | list[str]]):
    """预览自己在进行中的投票或问卷中的选择。以题号为键，多选用选项 value 数组。"""
    c = client.course(course)
    data = questionnaire(client, c, activity_id, True)
    choices = validate_choices(data, answers)
    key = course_key(c)
    action = "投票" if data["kind"] == "poll" else "提交问卷"
    return prepare(
        client,
        "poll",
        ["poll", key, activity_id],
        f"{action} · {c['name']} [{key}] · {data['title']} [{activity_id}]",
        {"course": key, "id": activity_id, "digest": fingerprint(data), "choices": choices},
        {"form": data, "answers": choices},
        ttl=120,
    )


@executor("poll")
def commit_poll(client, body):
    c = client.course(body["course"])
    page = questionnaire(client, c, body["id"], True)
    require(fingerprint(page) == body["digest"], "STALE", "投票或问卷已更新。")
    choices = validate_choices(page, body["choices"])
    fields = {"classId": c["clazzid"], "courseId": c["courseid"], "activeId": body["id"]}
    if page["kind"] == "poll":
        key = page["questions"][0]["id"]
        fields.update(questionId=key, option=choices[key][0])
        url = MOBILE + "/widget/quickvote/doQuestion"
    else:
        fields["preventsubmit"] = "1"
        for key, values in choices.items():
            fields["answer" + key] = values
        url = MOBILE + "/v2/apis/studentQuestion/doQuestion"
    client.begin_write()
    result = forms.receipt(client.post(url, data=fields, write=True))
    row = active(client, c, body["id"], before=False)
    verified = row["participated"] is True
    return {
        "state": "verified" if verified else "rejected" if result == "rejected" else "uncertain",
        "verified": verified,
        "response": result,
    }


@command(access="preview")
def prepare_window(client, course: str, activity_id: str = ""):
    """预览打开独立官方课程窗口，便于本人处理主题讨论、现场核验、问卷或其他复杂互动。不会自动提交。"""
    ensure_browser()
    c = client.course(course)
    activity = active(client, c, activity_id, before=False) if activity_id else {}
    title = activity.get("title", "课程首页")
    target = f"打开官方页面 · {c['name']} [{course_key(c)}] · {title}"
    body = {"course": course_key(c), "activity": activity_id, "title": title}
    return prepare(client, "window", ["window", course_key(c)], target, body, body)


@executor("window")
def open_course(client, body):
    c = client.course(body["course"])
    if body["activity"]:
        row = active(client, c, body["activity"], before=False)
        require(row["title"] == body["title"], "STALE", "活动已变化。")
    return start_window(client, "course", body)


def interactive(client, key, data, page, check):
    """Navigate to the official course. The user's browser owns all form interactions."""
    body = data["body"]
    c = client.course(body["course"])
    target = (
        URL_STUMIDDLE
        + "?"
        + urlencode(
            {"courseid": c["courseid"], "clazzid": c["clazzid"], "cpi": c["cpi"], "ismooc2": 1, "v": 2}
        )
    )
    page.goto(target, wait_until="domcontentloaded", timeout=40000)
    require(
        urlsplit(page.url).hostname in {"mooc1.chaoxing.com", "mooc2-ans.chaoxing.com"},
        "COURSE_UNAVAILABLE",
        "页面未能进入选定的官方课程。",
    )
    if body["activity"]:
        control = page.get_by_text("活动", exact=True)
        if control.count() == 1 and control.is_visible():
            control.click()
            page.wait_for_timeout(900)
        for frame in page.frames:
            if urlsplit(frame.url).hostname not in {
                "mooc1.chaoxing.com",
                "mooc2-ans.chaoxing.com",
                "mobilelearn.chaoxing.com",
            }:
                continue
            matches = frame.get_by_text(body["title"], exact=True)
            if matches.count() == 1:
                matches.highlight()
                break
    while True:
        check()
        update(key, status="waiting_user")
        page.wait_for_timeout(1500)
