import json
from types import SimpleNamespace

import pytest

from agent_xuexitong._read.client import parse_activities
from agent_xuexitong.actions import confirm
from agent_xuexitong.attendance import prepare_checkin
from agent_xuexitong.chapters import parse_cards, parse_tree, select_task
from agent_xuexitong.common import Problem


def classroom(student, subtype="0"):
    info = {"ifphoto": 0, "otherId": subtype, "activeId": "42"}
    raw = {
        "id": 42,
        "activeType": 2,
        "nameOne": "演示活动",
        "status": 1,
        "userStatus": 0,
        "otherId": subtype,
    }
    student.course = lambda s: {"name": "课", "courseid": "23", "clazzid": "24", "cpi": "25"}
    student.fetch_activities = lambda c: parse_activities({"data": {"activeList": [raw]}})
    student.requests = []
    student.started = False

    def begin():
        student.started = True

    student.begin_write = begin

    def get(url, **kwargs):
        if url.endswith("stuSignajax"):
            student.requests.append(kwargs)
            if student.record:
                raw["userStatus"] = 1
        return SimpleNamespace(status_code=200, url=url, text="success", json=lambda: {"data": info})

    student.get = get
    student.record = True
    return info, raw


@pytest.mark.parametrize(
    "kind,inputs",
    [
        ("0", {}),
        ("3", {"code": "123"}),
        ("5", {"code": "0123"}),
        ("2", {"qr_link": "https://mobilelearn.chaoxing.com/q?activeId=42&enc=fixture"}),
    ],
)
def test_single_activity(student, kind, inputs):
    classroom(student, kind)
    plan = prepare_checkin(student, "课", "42", **inputs)
    assert not student.requests and "fixture" not in str(plan)
    result = confirm(student, plan["ticket"], plan["target"])
    assert len(student.requests) == 1 and result["verified"]
    assert not {"longitude", "location", "latitude"} & student.requests[0]["params"].keys()
    with pytest.raises(Problem):
        prepare_checkin(student, "课", "42", **inputs)


@pytest.mark.parametrize(
    "kind,inputs",
    [
        ("4", {}),
        ("0", {"code": "abc"}),
        ("5", {}),
        ("2", {"qr_link": "https://mobilelearn.chaoxing.com/q?activeId=43&enc=fixture"}),
    ],
)
def test_no_guesses(student, kind, inputs):
    classroom(student, kind)
    with pytest.raises(Problem):
        prepare_checkin(student, "课", "42", **inputs)
    assert not student.requests


def test_compound_verification(student):
    info, _ = classroom(student)
    info["needFace"] = 1
    with pytest.raises(Problem):
        prepare_checkin(student, "课", "42")
    assert not student.requests


def test_unknown_or_missing_participation(student):
    _, raw = classroom(student)
    del raw["userStatus"]
    with pytest.raises(Problem):
        prepare_checkin(student, "课", "42")
    assert not student.requests


def test_stale_activity(student):
    _, raw = classroom(student)
    plan = prepare_checkin(student, "课", "42")
    raw["status"] = 2
    assert confirm(student, plan["ticket"], plan["target"])["state"] == "stale"
    assert not student.requests


def test_success_requires_fresh_evidence(student):
    classroom(student)
    student.record = False
    plan = prepare_checkin(student, "课", "42")
    assert confirm(student, plan["ticket"], plan["target"])["state"] == "uncertain"


def test_cards_unknown_is_not_complete():
    data = {
        "attachments": [
            {"jobid": "x", "type": "document"},
            {"jobid": "y", "type": "video", "isPassed": True},
            {"jobid": "z", "type": "workid", "job": True},
        ]
    }
    rows = parse_cards('mArg="";mArg = ' + json.dumps(data) + ";")
    assert [r["state"] for r in rows] == ["unknown", "passed", "pending"]
    assert rows[-1]["kind"] == "quiz"
    with pytest.raises(Problem):
        select_task(rows, "q")
    with pytest.raises(Problem):
        parse_cards("<html><div>访问失败</div></html>")


def test_chapter_tree():
    result = parse_tree(
        '<a href="/studentstudy?chapterId=123&amp;courseId=2"><span class="articlename">试读</span></a><div class="chapter_item" id="cur21" title="实验"></div>已完成任务点: <span>1</span>/2'
    )
    assert result["progress"] == {"finished": 1, "total": 2}
    assert [r["chapter_id"] for r in result["items"]] == ["123", "21"]
