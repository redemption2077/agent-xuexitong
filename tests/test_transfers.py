"""Read and write boundary tests. No live network or original course data."""

import io
from pathlib import Path
from types import SimpleNamespace
from urllib.parse import urlsplit

import pytest
import requests

from agent_xuexitong import chapters, forms
from agent_xuexitong.actions import confirm
from agent_xuexitong.common import Problem, output_dir
from agent_xuexitong.files import download_stream, material_rows
from agent_xuexitong.network import MOOC, Transport

DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"


def fake(url, body=b"", status=200, **headers):
    r = requests.Response()
    r.url = url
    r.status_code = status
    r.raw = io.BytesIO(body)
    r.headers.update(headers)
    return r


@pytest.mark.parametrize(
    "media,name,body",
    [
        (DOCX, "实训.docx", b"PK\x03\x04example"),
        ("application/pdf", "备课.pdf", b"%PDF-1.7 example"),
        (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "教学课件.pptx",
            b"PK\x03\x04",
        ),
    ],
)
def test_office_download(monkeypatch, media, name, body):
    h = Transport()

    def receive(url, **kwargs):
        return fake(url, body, **{"Content-Type": media, "Content-Length": str(len(body))})

    monkeypatch.setattr(h.session, "get", receive)
    received = download_stream(h, MOOC + "/demo", suggested=name)
    assert Path(received["path"]).read_bytes() == body
    assert Path(received["path"]).name == name


def test_guard_redirect(monkeypatch):
    h = Transport()
    calls = []

    def goto(session, url, **kw):
        calls.append(url)
        return fake(url, status=302, Location="https://external.invalid/download")

    monkeypatch.setattr(requests.Session, "get", goto)
    with pytest.raises(Problem):
        download_stream(h, MOOC + "/demo")
    assert len(calls) == 1


def test_cdn_without_app_session(monkeypatch):
    h = Transport()
    h.session.cookies.set("secret", "never-transmit", domain=".chaoxing.com")
    checked = []

    def goto(session, url, **kw):
        if urlsplit(url).hostname == "mooc1.chaoxing.com":
            return fake(url, status=302, Location="https://d0.cldisk.com/download/demo")
        checked.append(not session.cookies and "Cookie" not in kw["headers"])
        return fake(url, b"hello", **{"Content-Length": "5"})

    monkeypatch.setattr(requests.Session, "get", goto)
    result = download_stream(h, MOOC + "/demo", suggested="../test.txt")
    assert checked == [True] and Path(result["path"]).parent == output_dir()


@pytest.mark.parametrize(
    "mime,content,size",
    [
        ("text/html", b"captcha", "7"),
        ("application/octet-stream", b"<html>login", "11"),
        ("application/pdf", b"oops", "40"),
        ("application/json", b"{}", "2"),
        ("application/xml", b"<doc/>", "6"),
        ("image/svg+xml", b"<svg/>", "6"),
    ],
)
def test_no_html_or_short_files(monkeypatch, mime, content, size):
    h = Transport()
    monkeypatch.setattr(
        h.session,
        "get",
        lambda url, **kw: fake(url, content, **{"Content-Type": mime, "Content-Length": size}),
    )
    with pytest.raises(Problem):
        download_stream(h, MOOC + "/demo", suggested="test.pdf")
    assert not list(output_dir().iterdir())


def test_directory_requires_membership():
    client = SimpleNamespace(
        fetch_materials=lambda c: [{"type": "afolder", "data_id": 6, "enc": "local"}]
    )
    with pytest.raises(Problem):
        material_rows(client, {}, "77")


def test_form_rejects_incomplete_blanks():
    form = forms.Form(
        MOOC + "/work", "mock", "1", [{"type": 2, "id": "3", "blanks": 2}], {}, action="valid"
    )
    with pytest.raises(Problem):
        forms.validate(form, {"3": ["one"]}, {})
    with pytest.raises(Problem):
        forms.validate(form, {"3": ["one", ""]}, {})
    assert forms.validate(form, {"3": ["one", "two"]}, {})["3"] == ["one", "two"]


@pytest.mark.parametrize(
    "row_state,expected", [("passed", "verified"), ("unknown", "uncertain"), ("pending", "uncertain")]
)
def test_quiz_verification(student, monkeypatch, row_state, expected):
    html = """<form id="form1" action="addStudentWorkNewWeb">
    <input type="hidden" name="workAnswerId" value="24">
    <input type="hidden" name="enc_work" value="fixture">
    <input type="hidden" name="totalQuestionNum" value="2">
    <div class="singleQuesId" id="question33"><div class="Zy_TItle">示例判断</div>
    <input type="hidden" id="answertype33" value="3"></div></form>"""
    student.started = False
    student.course = lambda _: {"name": "测试", "courseid": "9", "clazzid": "10", "cpi": "11"}
    student.begin_write = lambda: setattr(student, "started", True)

    def tasks(*args, **kwargs):
        return [
            {
                "job_id": "22",
                "kind": "quiz",
                "name": "测验",
                "state": row_state if student.started else "pending",
                "_defaults": {},
                "_item": {"property": {"workid": "23"}},
            }
        ]

    monkeypatch.setattr(chapters, "load_tasks", tasks)
    student.get = lambda *a, **kw: SimpleNamespace(
        url=MOOC + "/mooc-ans/work/doHomeWorkNew?workId=23&workAnswerId=24", text=html
    )
    writes = []

    def post(url, **kwargs):
        writes.append(kwargs["data"])
        return SimpleNamespace(status_code=200, text="success")

    student.post = post
    p = chapters.prepare_quiz(student, "9:10", "21", "22", {"33": "对"})
    assert not writes
    out = confirm(student, p["ticket"], p["target"])
    assert out["state"] == expected
    assert len(writes) == 1 and writes[0]["answer33"] == "true"
