import concurrent.futures
from pathlib import Path
from types import SimpleNamespace

import pytest
import requests

from agent_xuexitong.auth import identity
from agent_xuexitong.client import Client, work_link
from agent_xuexitong.common import Problem, home, public, read_private, save_private, store_file
from agent_xuexitong.journal import Journal
from agent_xuexitong.network import Transport, restore, safe_url, serialize


@pytest.mark.parametrize(
    "url",
    [
        "http://i.chaoxing.com",
        "https://i.chaoxing.com@invalid.example",
        "https://i.chaoxing.com.evil.example",
        "https://i.chaoxing.com:123/",
        "https://localhost",
        "https://127.0.0.1",
        "https://.chaoxing.com/",
        "https://i.chaoxing.com\\bad",
        "file:///passwd",
    ],
)
def test_reject_external(url):
    with pytest.raises(Problem):
        safe_url(url)


def test_one_attempt_even_on_write_timeout(monkeypatch):
    h = Transport()
    calls = []

    def timeout(*args, **kwargs):
        calls.append(args)
        raise requests.Timeout("private token")

    monkeypatch.setattr(h.session, "request", timeout)
    with pytest.raises(Problem, match="未自动重试") as err:
        h.post("https://mooc1.chaoxing.com/", write=True)
    assert "private" not in str(err.value) and len(calls) == 1


def test_session_scope():
    h = Transport()
    h.session.cookies.set("a", "b", domain=".chaoxing.com", path="/abc", secure=True)
    h.session.cookies.set("unrelated", "bad", domain="example.org")
    other = Transport()
    restore(other.session, serialize(h.session))
    assert other.session.cookies.get_dict() == {"a": "b"}
    assert next(iter(other.session.cookies)).path == "/abc"


def test_identity_mismatch(monkeypatch):
    h = Transport()
    monkeypatch.setattr(h, "get", lambda *_: SimpleNamespace(text="var uid = '123'; var fid = '42';"))
    assert identity(h)[0]["uid"] == "123"
    h.session.cookies.set("_uid", "321", domain=".chaoxing.com")
    with pytest.raises(Problem):
        identity(h)


def test_no_first_course_match():
    c = object.__new__(Client)
    c.fetch_courses = lambda: [
        {"name": "写作", "courseid": "20", "clazzid": "1"},
        {"name": "写作", "courseid": "20", "clazzid": "2"},
    ]
    with pytest.raises(Problem, match="唯一"):
        c.course("写作")
    assert c.course("20:1")["clazzid"] == "1"
    with pytest.raises(Problem):
        work_link("/mooc2/work/task?workId=7&classId=2", c.course("20:1"), "7")


def test_safe_write_and_output(tmp_path):
    path = home() / "session.json"
    save_private(path, b"private")
    assert path.stat().st_mode & 0o777 == 0o600
    link = home() / "link"
    link.symlink_to(path)
    with pytest.raises((OSError, Problem)):
        read_private(link)
    p = store_file(home(), "a.txt", [b"first"])
    q = store_file(home(), "a.txt", [b"second"])
    assert p["path"] != q["path"] and Path(p["path"]).read_bytes() == b"first"
    with pytest.raises(Problem):
        store_file(home(), "x", [b"x"], expected=42)
    assert not (home() / "x").exists()
    assert "private" not in str(
        public({"data": [{"token": "private", "a": "https://example.org/?s=private"}]})
    )


def test_journal_claim_once(student):
    j = Journal()
    item = j.prepare(student, "submit", ["course", "1"], "work", {"payload": "private"})

    def claim(_):
        try:
            return bool(j.claim(student, item["ticket"], "work"))
        except Problem:
            return False

    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        assert sum(pool.map(claim, range(8))) == 1
    j.finish(item["ticket"], "uncertain", {})
    with pytest.raises(Problem, match="重复"):
        j.prepare(student, "submit", ["course", "1"], "work", {})
    j.acknowledge(student.owner, item["ticket"], "work")
    assert b"private" not in j.path.read_bytes()


def test_journal_expiry_scope_replace_and_cancel(student):
    j = Journal()
    old = j.prepare(student, "draft", "x", "title", {})
    new = j.prepare(student, "submit", "x", "title", {})
    with pytest.raises(Problem):
        j.claim(student, old["ticket"], "title")
    with pytest.raises(Problem):
        j.claim(student, new["ticket"], "wrong")
    student.scope = "generation-b"
    with pytest.raises(Problem):
        j.claim(student, new["ticket"], "title")
    student.scope = "generation-a"
    j.cancel(student.owner, new["ticket"])
    with pytest.raises(Problem):
        j.claim(student, new["ticket"], "title")
    exp = j.prepare(student, "submit", "x", "title", {}, ttl=-1)
    with pytest.raises(Problem):
        j.claim(student, exp["ticket"], "title")


def test_tenant_identity_stays_on_official_https(monkeypatch):
    from agent_xuexitong._read.client import URL_ACCOUNT_MANAGE

    h = Transport()
    h.session.cookies.set("_uid", "5", domain=".chaoxing.com")
    h.session.cookies.set("fid", "9", domain=".chaoxing.com")
    calls = []

    def get(url, **kw):
        calls.append((url, kw))
        return SimpleNamespace(
            status_code=200,
            text='<p id="uid">5</p><span id="messageName">测试用户</span><ul id="messageFid"><li>测试学校<p>其他数据</p></li></ul>',
        )

    monkeypatch.setattr(h, "get", get)
    who, _ = identity(h)
    assert who == {"uid": "5", "fid": "9", "name": "测试用户", "school": "测试学校"}
    assert calls == [(URL_ACCOUNT_MANAGE, {"allow_redirects": False})]


def test_resume_approved_qr_without_polling_again(monkeypatch):
    import time

    from agent_xuexitong import auth
    from agent_xuexitong.common import put_json

    put_json(home() / auth.QR, {"at": time.time(), "approved": True, "cookies": []})
    monkeypatch.setattr(auth, "save_session", lambda h: {"uid": "1"})
    assert auth.poll_qr()["status"] == "verified"
    assert not (home() / auth.QR).exists()


def test_logout_removes_only_app_data(tmp_path, student):
    from agent_xuexitong import auth
    from agent_xuexitong.common import put_json
    from agent_xuexitong.files import stage
    from agent_xuexitong.study import job_file, update

    kept = tmp_path / "保留.txt"
    kept.write_text("fixture")
    inbox_item = stage(kept)
    custom = home() / "term-mine.json"
    put_json(custom, {"example": True})
    put_json(home() / auth.SESSION, {})
    put_json(home() / ("term-" + "a" * 64 + ".json"), ["2:3"])
    key = "e" * 24
    update(key, status="playing")
    with pytest.raises(Problem):
        auth.logout()
    assert (home() / auth.SESSION).exists()
    update(key, status="finished")
    j = Journal()
    j.prepare(student, "preview", "label", "test", {"s": "x"})
    auth.logout()
    assert not j.records(student.owner)
    assert not (home() / auth.SESSION).exists() and not job_file(key).exists()
    assert kept.exists() and Path(inbox_item["path"]).exists() and custom.exists()
    assert not (home() / ("term-" + "a" * 64 + ".json")).exists()


def test_no_disguised_preview(student):
    from agent_xuexitong.actions import prepare

    for bad in ["https://site.invalid/?token=example", "a\u202eb", "a\x00"]:
        with pytest.raises(Problem, match="预览"):
            prepare(student, "draft", "target", "safe", {}, {"answer": bad})
