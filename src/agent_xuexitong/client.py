"""Per-call authenticated facade. Course selectors must resolve to exactly one class."""

from __future__ import annotations

import re
from urllib.parse import parse_qs, urljoin, urlsplit

from . import auth
from ._read.client import Reader
from .common import digits, fingerprint, require
from .network import MOOC, Transport, safe_url


class Client(Reader, Transport):
    def __init__(self):
        state = auth.session_state()
        Reader.__init__(self)
        Transport.__init__(self, state["cookies"], state.get("agent"))
        self.generation = state["generation"]
        self.who = state["identity"]
        self.owner = fingerprint([self.who["uid"], self.who["fid"]])
        self.scope = fingerprint([self.owner, self.generation])
        self.started = False

    def verify(self):
        require(
            auth.session_state()["generation"] == self.generation,
            "ACCOUNT_CHANGED",
            "请重新预览操作。",
        )
        who, html = auth.identity(self)
        require(
            fingerprint([who["uid"], who["fid"]]) == self.owner,
            "ACCOUNT_CHANGED",
            "登录身份或学校发生变化。",
        )
        self._base_html = html
        self.who = who

    def begin_write(self):
        require(not self.started, "DUPLICATE", "不能重复执行本次操作。")
        require(
            auth.session_state()["generation"] == self.generation, "ACCOUNT_CHANGED", "已切换账号。"
        )
        self.started = True

    def course(self, selector):
        selector = selector.strip()
        require(selector, "NO_COURSE", "请提供课程名或课程编号与班号。")
        courses = self.fetch_courses()
        exact = [c for c in courses if selector in (course_key(c), c["clazzid"], c["name"])]
        hits = exact or [c for c in courses if selector.casefold() in c["name"].casefold()]
        require(
            len(hits) == 1,
            "COURSE_AMBIGUOUS" if hits else "COURSE_MISSING",
            "课程未唯一匹配，请使用 courses 中的 key。",
            candidates=[course_summary(c) for c in hits[:10]],
        )
        return hits[0]

    def work_items(self, c, refresh=False):
        items = self.fetch_homework(c, refresh=refresh)["items"]
        return [{**i, "work_id": work_id(i["url"])} for i in items]

    def work(self, c, work_id):
        wanted = digits(work_id, "work_id")
        hits = [i for i in self.work_items(c, True) if i["work_id"] == wanted]
        require(len(hits) == 1, "WORK_MISSING", "作业编号不在唯一的课程列表中。")
        item = hits[0]
        work_link(item["url"], c, wanted)
        return item


def course_key(c):
    return f"{c['courseid']}:{c['clazzid']}"


def course_summary(c):
    return {"key": course_key(c), "name": c["name"], "teacher": c.get("teacher", "")}


def params(url):
    return {k.lower(): v for k, v in parse_qs(urlsplit(url).query).items()}


def work_id(url):
    ids = params(url).get("workid", [])
    return ids[0] if len(ids) == 1 and re.fullmatch("[0-9]{1,24}", ids[0]) else ""


def work_link(url, c, wanted):
    target = safe_url(urljoin(MOOC, url), hosts={"mooc1.chaoxing.com"})
    require(
        re.fullmatch(r"/(?:mooc-ans/)?mooc2/work/(?:task|preview|view|dowork)", urlsplit(target).path),
        "BAD_WORK_LINK",
        "作业入口未识别。",
    )
    parts = params(target)
    for k, v in (
        ("courseid", c["courseid"]),
        ("classid", c["clazzid"]),
        ("clazzid", c["clazzid"]),
        ("workid", wanted),
    ):
        require(parts.get(k, [v]) == [v], "TARGET_CHANGED", "作业链接中的课程、班级或作业编号不匹配。")
    return target
