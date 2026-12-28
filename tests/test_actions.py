import json
from types import SimpleNamespace

import pytest

from agent_xuexitong.actions import confirm
from agent_xuexitong.client import Client
from agent_xuexitong.common import Problem
from agent_xuexitong.files import attachment, inbox_dir, stage
from agent_xuexitong.forms import receipt
from agent_xuexitong.work import prepare_homework

FORM = """
<form id="form1" action="/mooc-ans/work/addStudentWorkNewWeb">
<input type="hidden" id="enc_work" value="demo">
<input type="hidden" id="totalQuestionNum" value="example">
<input type="hidden" id="workAnswerId" value="9">
<div class="questionLi" data="41">
<h3 class="mark_name">示例单选</h3>
<input type="hidden" id="answertype41" value="0">
<ul class="qtDetail"><li>A. red</li><li>B. green</li></ul></div>
<div class="questionLi" data="42"><h3 class="mark_name">示例文本</h3>
<input type="hidden" id="answertype42" value="4"></div>
<script>imageUrl = ServerHost.uploadDomain + "/ueditorupload/upload?t=demo"</script>
</form>
"""
ANSWERS = {"41": "b", "42": "<test>"}


def response(data):
    return SimpleNamespace(status_code=200, text=json.dumps(data), json=lambda: data)


class FakeClient(Client):
    def __init__(self):
        self.owner = "someone"
        self.scope = "example"
        self.who = {"name": "demo"}
        self.started = False
        self.writes = []
        self.finished = False
        self.report = True
        self.lost = False
        self.html = FORM
        self.server = {"msg": "success"}

    def fetch_courses(self, refresh=False):
        return [{"courseid": "11", "clazzid": "12", "cpi": "13", "name": "demo"}]

    def fetch_homework(self, c, refresh=False):
        return {
            "items": [
                {
                    "url": "/mooc2/work/task?workId=81&answerId=9&classId=12",
                    "title": "模拟练习",
                    "status": "待批阅" if self.finished else "未交",
                }
            ]
        }

    def get(self, url, **opts):
        if "/task?" in url:
            return SimpleNamespace(
                status_code=302, headers={"Location": "/mooc2/work/dowork?workId=81"}
            )
        return SimpleNamespace(status_code=200, text=self.html)

    def begin_write(self):
        assert not self.started
        self.started = True

    def post(self, url, **kwargs):
        assert self.started and kwargs["write"]
        self.writes.append(kwargs)
        if "files" in kwargs:
            return response({"state": "SUCCESS", "url": "/example.doc"})
        if self.report:
            self.finished = True
        if self.lost:
            raise TimeoutError()
        return response(self.server)


@pytest.mark.parametrize(
    "bad",
    [
        {},
        {"41": "A"},
        {"41": "C", "42": "hi"},
        {"41": "aa", "42": "hi"},
        {"41": "a", "42": " "},
        {"41": "a", "42": "x", "99": "y"},
    ],
)
def test_missing_or_invalid_stops(bad):
    client = FakeClient()
    with pytest.raises(Problem):
        prepare_homework(client, "demo", "81", bad, "submit")
    assert not client.writes


@pytest.mark.parametrize(
    "lost,record,expected",
    [
        (False, True, "verified"),
        (True, True, "verified"),
        (False, False, "uncertain"),
        (True, False, "uncertain"),
    ],
)
def test_verify_without_replay(lost, record, expected):
    client = FakeClient()
    client.lost = lost
    client.report = record
    plan = prepare_homework(client, "demo", "81", ANSWERS, "submit")
    assert not client.writes and plan["state"] == "preview"
    result = confirm(client, plan["ticket"], plan["target"])
    assert result["state"] == expected
    assert len(client.writes) == 1
    fields = client.writes[0]["data"]
    assert (
        fields["pyFlag"] == "3"
        and fields["answer41"] == "B"
        and fields["answer42"] == "<p>&lt;test&gt;</p>"
    )
    with pytest.raises(Problem):
        confirm(client, plan["ticket"], plan["target"])
    assert len(client.writes) == 1


def test_default_draft_not_verified_submission():
    client = FakeClient()
    client.report = False
    plan = prepare_homework(client, "demo", "81", ANSWERS)
    result = confirm(client, plan["ticket"], plan["target"])
    assert not result["verified"] and client.writes[0]["data"]["pyFlag"] == "1"


def test_stale_prevents_write():
    client = FakeClient()
    plan = prepare_homework(client, "demo", "81", ANSWERS, "submit")
    client.html = FORM.replace("示例文本", "题目变化")
    assert confirm(client, plan["ticket"], plan["target"])["state"] == "stale"
    assert not client.writes


def test_reject_foreign_action_and_course():
    client = FakeClient()
    for bad in [
        FORM.replace("/mooc-ans/", "https://elsewhere.invalid/"),
        FORM.replace('name="never"', "").replace('id="enc_work"', 'id="courseId"'),
    ]:
        client.html = bad
        with pytest.raises(Problem):
            prepare_homework(client, "demo", "81", ANSWERS, "submit")
    assert not client.writes


@pytest.mark.parametrize("change", [True, False])
def test_upload_preview_and_toctou(change, tmp_path):
    client = FakeClient()
    doc = tmp_path / "附件.txt"
    doc.write_text("example")
    staged = stage(doc)
    plan = prepare_homework(client, "demo", "81", {"41": "A"}, "submit", {"42": staged["name"]})
    assert not client.writes and "sha256" in plan["preview"]["files"]["42"]
    if change:
        (inbox_dir() / "附件.txt").write_text("modified")
    result = confirm(client, plan["ticket"], plan["target"])
    if change:
        assert not client.writes and result["state"] == "stale"
    else:
        assert len(client.writes) == 2 and client.writes[0]["files"]["upfile"][1] == b"example"
        assert "附件.txt" in client.writes[1]["data"]["answer42"]


@pytest.mark.parametrize("name", ["../.env", "/etc/passwd", "../file.txt", "evil.exe", "session.json"])
def test_no_free_paths(name):
    with pytest.raises(Problem):
        attachment(name)


def test_no_symlink(tmp_path):
    raw = tmp_path / "file.txt"
    raw.write_text("private")
    (inbox_dir() / "alias.txt").symlink_to(raw)
    with pytest.raises(Problem):
        attachment("alias.txt")


@pytest.mark.parametrize("msg", ["unsuccessful", "failed", "未成功", "error", "提交失败"])
def test_negative_acknowledgments(msg):
    assert receipt(response({"msg": msg})) == "rejected"
    assert receipt(response({"status": False, "msg": "success"})) == "rejected"
