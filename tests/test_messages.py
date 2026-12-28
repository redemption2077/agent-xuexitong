"""Artificial protobuf fixtures and an optional real Chromium DOM test with every request stubbed."""

from __future__ import annotations

import json
from base64 import b64encode
from contextlib import contextmanager

import pytest

from agent_xuexitong import messages as im
from agent_xuexitong import study
from agent_xuexitong.actions import confirm
from agent_xuexitong.browser import window
from agent_xuexitong.common import Problem
from agent_xuexitong.wire import decode


def varint(n):
    data = []
    while n > 127:
        data.append(128 | (n & 127))
        n >>= 7
    return bytes([*data, n])


def pack(tag, value):
    if isinstance(value, int):
        return varint(tag * 8) + varint(value)
    return varint(tag * 8 + 2) + varint(len(value)) + value


def fake_message(mid=4, body="测试内容"):
    card = {"att_chat_course": {"atypeName": "投票", "title": "虚构活动"}}
    fields = pack(2, pack(2, b"12345")) + pack(4, pack(2, body.encode()))
    fields += pack(5, pack(1, b"attachment") + pack(6, json.dumps(card).encode()))
    return b64encode(pack(1, mid) + pack(4, 1700000000000 + mid) + pack(6, fields)).decode()


def test_wire():
    result = decode(fake_message())
    assert result["text"] == "测试内容" and result["id"] == "4"
    assert result["sender_id"] == "12345" and result["cards"][0]["title"] == "虚构活动"


@pytest.mark.parametrize(
    "sample",
    ["", "YQ==", "not valid", b64encode(b"\x80" * 12).decode(), b64encode(b"\x12\x07aaa").decode()],
)
def test_malformed(sample):
    with pytest.raises(ValueError):
        decode(sample)


@pytest.mark.parametrize(
    "url",
    [
        "http://a.easemob.com/a/b/users/2345/x",
        "https://a.easemob.com.evil.org/a/b/users/2345/x",
        "https://a.easemob.com@localhost/a/b/users/2345/x",
    ],
)
def test_reject_untrusted_endpoint(url):
    with pytest.raises(Problem):
        im.endpoint([url])


def test_activity_data_does_not_select_other_chats():
    with pytest.raises(Problem):
        im.conversation([{"id": "1"}, {"id": "1"}], "1")
    with pytest.raises(Problem):
        im.conversation([{"id": "1"}], "2")


def test_chat_group_ambiguous(monkeypatch, student):
    @contextmanager
    def mocked(c):
        yield None, [{"id": s, "group": True, "name": "同名"} for s in ("1", "2")], set()

    monkeypatch.setattr(im, "im_page", mocked)
    with pytest.raises(Problem, match="重名"):
        im.prepare_message(student, "1", "hello")


@pytest.mark.browser
def test_real_dom_actions_without_network(student, monkeypatch):
    pytest.importorskip("playwright")
    with window() as page:
        # Fulfil from memory. Both the service frame and the UI are local HTML.
        approved = "https://fe.chaoxing.com/front/webim/index.html"
        page.context.route(
            "**/*",
            lambda route: (
                route.fulfill(
                    status=200,
                    content_type="text/html; charset=utf-8",
                    body="""<meta charset=utf-8><main id=app><div data-conversation-id="77"><span>实验群</span></div>
            <textarea></textarea><button onclick="window.sent=document.querySelector('textarea').value">发送</button></main>
            <script>document.querySelector('#app').__vue_app__={config:{globalProperties:{$pinia:{state:{value:{
            conversation:{currentConversationId:'77',conversations:[{id:'77',name:'实验群',isGroup:true}]}
            }}}}}}</script>""",
                )
                if route.request.url == approved
                else route.abort()
            ),
        )
        page.goto(approved)
        frame = page.main_frame
        rows = frame.evaluate(im.CONVERSATIONS)
        assert len(rows) == 1 and rows[0]["group"]

        @contextmanager
        def mocked(client, visible=False):
            yield frame, rows, set()

        monkeypatch.setattr(im, "im_page", mocked)

        def history(*_):
            sent = page.evaluate("window.sent || ''")
            return ([{"id": "one", "mine": True, "text": sent, "ts": 999}] if sent else []), 0

        monkeypatch.setattr(im, "read_history", history)
        student.started = False
        student.begin_write = lambda: setattr(student, "started", True)
        plan = im.prepare_message(student, "77", "仅模拟")
        assert page.evaluate("window.sent || ''") == ""
        result = confirm(student, plan["ticket"], plan["target"])
        assert result["state"] == "verified", result
        assert page.evaluate("window.sent") == "仅模拟"
        page.locator("textarea").fill("保留原草稿")
        student.started = False
        second = im.prepare_message(student, "77", "不应发出")
        assert confirm(student, second["ticket"], second["target"])["state"] == "stale"
        assert page.locator("textarea").input_value() == "保留原草稿"
        page.set_content("""<iframe data='{"jobid":"other"}' srcdoc="other"></iframe>
            <iframe data='{"jobid":"wanted"}' srcdoc="target"></iframe>""")
        assert study.wait_frame(page, {"job_id": "wanted"}).locator("body").inner_text() == "target"
