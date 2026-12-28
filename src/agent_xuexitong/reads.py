"""Query tools. The output never contains raw signed links or credentials."""

from __future__ import annotations

import importlib.util
import os
import platform
import sys
import time
from datetime import datetime, timedelta
from pathlib import Path
from typing import Annotated, Literal

from bs4 import BeautifulSoup
from pydantic import Field

from . import __version__, auth
from ._read import client as cx
from .client import course_summary
from .common import CN, get_json, home, output_dir, require, store_file, text
from .registry import command


@command(online=False)
def status():
    """本机状态。未访问学习通，不代表会话仍有效。"""
    state = get_json(home() / auth.SESSION)
    qr = get_json(home() / auth.QR)
    if qr and time.time() - qr["at"] >= auth.LIFETIME:
        auth.clear_qr()
        qr = None
    return {
        "version": __version__,
        "stored_session": bool(state),
        "verification": "not_checked",
        "account": {k: state["identity"].get(k) for k in ("name", "school")} if state else None,
        "qr_pending": bool(qr),
        "login_hint": "axxt login" if not state else "axxt profile",
    }


@command(online=False)
def doctor():
    """检查依赖、私有目录和可选浏览器，绝不显示会话内容。"""
    from shutil import which

    chrome = any(which(v) for v in ["google-chrome", "chromium", "chromium-browser", "msedge"]) or any(
        Path(p).exists()
        for p in [
            "/Applications/Google Chrome.app",
            "/Applications/Microsoft Edge.app",
            os.path.join(
                os.getenv("PROGRAMFILES", "C:/Program Files"), "Google/Chrome/Application/chrome.exe"
            ),
        ]
    )
    return {
        **status(),
        "python": platform.python_version(),
        "system": sys.platform,
        "data": str(home()),
        "playwright": bool(importlib.util.find_spec("playwright")),
        "system_chromium_detected": chrome,
    }


@command(access="session")
def login_qr():
    """在本人设备上申请临时登录二维码。向用户展示本地路径，绝不转发二维码。"""
    return auth.start_qr()


@command(access="session")
def login_poll():
    """检查一次用户扫码与手机确认状态。成功后验证并保存本机会话。"""
    return auth.poll_qr()


@command(online=False, access="session")
def logout():
    """删除本机会话、选课偏好和操作记录，保留下载和待交文件。"""
    return auth.logout()


@command
def profile(client):
    """在线核对当前登录人和学校。"""
    return {**client.who, "verified": True}


@command
def courses(client, query: str = ""):
    """课程列表，key 为课程编号和班号。后续命令优先使用 key，重名会停止。"""
    return [
        course_summary(c) for c in client.fetch_courses() if query.casefold() in c["name"].casefold()
    ]


def _schedule(raw, week=0):
    cur = raw["curriculum"]
    num = week or int(cur.get("realCurrentWeek") or cur.get("currentWeek") or 0)
    sections = cx.parse_section_times(cur.get("lessonTimeConfigArray"))
    start = cur.get("firstWeekDate") or cur.get("firstWeekDateReal")
    rows = []
    for lesson in raw["lessons"]:
        d = int(lesson.get("dayOfWeek") or 0)
        i = int(lesson.get("beginNumber") or 0)
        j = i + int(lesson.get("length") or 1) - 1
        day = (
            (cx.ms_to_date(start) + timedelta(days=(num - 1) * 7 + d - 1)).isoformat()
            if start and num and 1 <= d <= 7
            else ""
        )
        rows.append(
            {
                "name": lesson.get("name") or lesson.get("displayCourseName") or "未命名",
                "day": day,
                "weekday": d,
                "first": i,
                "last": j,
                "start": sections[i - 1][0].strftime("%H:%M") if 1 <= i <= len(sections) else "",
                "end": sections[j - 1][1].strftime("%H:%M") if 1 <= j <= len(sections) else "",
                "room": lesson.get("location") or lesson.get("onlineLocation") or "",
                "teacher": lesson.get("teacherName") or "",
            }
        )
    return {"week": num, "lessons": sorted(rows, key=lambda r: (r["weekday"], r["first"]))}


@command
def schedule(
    client,
    week: Annotated[int, Field(ge=0, le=36)] = 0,
    view: Literal["week", "today", "next"] = "week",
):
    """周课表，week 为 0 表示本周。today 和 next 按北京时间读取当天和下一节课。"""
    require(view == "week" or not week, "BAD_WEEK", "今天或下一节课不接受指定周。")
    data = _schedule(client.fetch_schedule(week or None), week)
    if view == "week":
        return data
    now = datetime.now(CN)

    def today(r):
        return r["day"] == now.date().isoformat() if r["day"] else r["weekday"] == now.isoweekday()

    if view == "today":
        return {"date": now.date().isoformat(), "lessons": [r for r in data["lessons"] if today(r)]}
    for offset in range(3):
        rows = (
            data["lessons"]
            if not offset
            else _schedule(client.fetch_schedule(data["week"] + offset), data["week"] + offset)[
                "lessons"
            ]
        )
        for r in rows:
            require(r["day"] and r["start"], "NO_TIMES", "学校没有返回完整节次时间，请看周课表。")
            if r["day"] + " " + r["start"] > now.strftime("%Y-%m-%d %H:%M"):
                return {"lesson": r}
        if not data["week"] or data["week"] + offset >= 36:
            break
    return {"lesson": None, "scope": "本周及接下来最多两周"}


@command(access="file")
def export_calendar(client):
    """全学期课表保存为 iCalendar 文件，写入专用下载目录，不覆盖同名文件。"""
    raw = client.fetch_schedule_full(max_empty_streak=31)
    require(raw["lessons"], "EMPTY", "未找到可导出的课程。")
    calendar = cx.build_ics(raw["lessons"], raw["curriculum"])
    require("BEGIN:VEVENT" in calendar, "NO_TIMES", "没有可用的节次信息。")
    return store_file(output_dir(), "课表.ics", [(calendar + "\r\n").encode()])


@command
def notices(
    client, keyword: str = "", unread: bool = False, limit: Annotated[int, Field(ge=1, le=100)] = 20
):
    """最近的个人通知，支持未读及关键词过滤，最多检索近 100 条。"""
    rows = client.fetch_notices(limit=limit, unread_only=unread, keyword=keyword)
    return [
        {
            "title": cx.strip_tags(str(i.get("title") or "")),
            "time": cx.notice_time_str(i),
            "sender": i.get("createrName") or i.get("sendName") or i.get("name") or "",
            "unread": str(i.get("isread")) == "0",
            "body": text(
                BeautifulSoup(str(i.get("content") or ""), "html.parser").get_text(" ", strip=True),
                3000,
            ),
            "attachments": cx.parse_notice_attachments(i.get("attachment")),
        }
        for i in rows
    ]


@command
def announcements(client, course: str):
    """查询指定课程的公告。"""
    return client.fetch_course_notices(client.course(course))


@command
def activities(client, course: str, ongoing: bool = False):
    """查看课堂签到、随堂练习、讨论、投票等活动的编号、参与状态和时间。"""
    return [
        x
        for x in client.fetch_activities(client.course(course), True)
        if not ongoing or x["status_code"] == 1
    ]


@command
def exams(client, query: str = ""):
    """查询考试安排、状态和已公布的成绩。不会进入考试。"""
    rows = client.fetch_exams()
    results = cx.parse_exam_rows(rows)
    return {"items": [r for r in results if query in r["name"]], "unparsed": len(rows) - len(results)}


@command
def mistakes(client, course: str, query: str = "", question_type: str = ""):
    """课程错题集，可按词与题型过滤。"""
    return client.fetch_wrong_questions(client.course(course), query, question_type)


@command
def homework(client, course: str, pending: bool = False):
    """查询指定班级作业，返回稳定 work_id。查看详情或作答请使用 work_id。"""
    c = client.course(course)
    rows = client.work_items(c)
    return {
        "course": course_summary(c),
        "items": [
            {k: r[k] for k in ("work_id", "title", "status")}
            for r in rows
            if not pending or cx.is_homework_pending(r["status"])
        ],
    }
