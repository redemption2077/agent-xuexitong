"""Read only chosen conversations. IM credentials stay in the official page."""

from __future__ import annotations

import re
from contextlib import contextmanager
from typing import Annotated
from urllib.parse import urlsplit

from pydantic import Field

from .actions import executor, prepare
from .browser import verify_window, window
from .common import Problem, require, text
from .registry import command
from .wire import decode

# MIT XueQian17654/ChaoXingMessageMCP. Observe only service origins and paths;
# never intercept authentication headers or persist chatting history.
CONVERSATIONS = """() => {
 const app = document.querySelector('#app, [data-v-app]')?.__vue_app__;
 const state=app?.config?.globalProperties?.$pinia?.state?.value;
 const list=state?.conversation?.conversations;
 if(!Array.isArray(list)) return null;
 return list.map(c => ({id:String(c.id),name:c.name || '',group:c.isGroup !== false,
    latest:String(c.lastMessageId || ''),timestamp:Number(c.lastMessageTimestamp)||0,unread:Number(c.unread)||0}));
}"""
HISTORY = """async ({url,queue,count})=>{
 if(location.hostname!=='fe.chaoxing.com') return null;
 const u = new URL(url);
 if(!/^https:$/.test(u.protocol) || !u.hostname.endsWith('.easemob.com') || u.port || u.username || u.password) return null;
 const opts={signal:AbortSignal.timeout(12000),redirect:'error'};
 const request=await fetch('https://learn.chaoxing.com/apis/user/getUserImToken?crossOrigin=true',
    {...opts,credentials:'include',headers:{Accept:'application/json, text/plain, */*'}});
 const token=(await request.json())?.msg?.hxToken;
 if(!token) return null;
 const res=await fetch(url,{...opts,method:'POST',headers:{'content-type':'application/json',
    accept:'application/json, text/plain, */*',authorization:'Bearer '+token},
    body:JSON.stringify({queue,start:-1,pull_number:count,is_positive:false,msgType:'',
      end:-1,startTime:null,endTime:null,userId:null})});
 if(!res.ok)return null;
 const data=(await res.json())?.data?.msgs;
 return Array.isArray(data) ? data.slice(0,count).map(x=>x.msg) : null;
}"""
ENDPOINT = re.compile(
    r"^https://[a-zA-Z0-9.-]+\.easemob\.com/([a-zA-Z0-9_-]+)/([a-zA-Z0-9_-]+)/(?:users|user)/([a-zA-Z0-9_-]{2,80})(?:/|$)"
)


def im_host(url):
    parts = urlsplit(url)
    return (
        parts.scheme == "https"
        and parts.netloc == "fe.chaoxing.com"
        and parts.path.startswith("/front/webim/")
    )


def endpoint(urls):
    for url in sorted(urls, key=lambda u: "/messageroaming" not in u):
        match = ENDPOINT.match(url)
        if match:
            org, app, uid = match.groups()
            return (f"https://{urlsplit(url).hostname}/{org}/{app}/users/{uid}/messageroaming", uid)
    raise Problem("IM_UNAVAILABLE", "未能确认当前会话的官方消息服务。")


def conversation(rows, chat_id):
    found = [c for c in rows if c["id"] == chat_id]
    require(
        len(found) == 1 and re.fullmatch(r"[a-zA-Z0-9_-]{1,100}", chat_id),
        "CHAT_MISSING",
        "请先列出会话并指定唯一会话编号。",
    )
    return found[0]


@contextmanager
def im_page(client, visible=False):
    with window(client, visible=visible) as page:
        urls: set[str] = set()

        def observe(req):
            if len(urls) < 200 and ENDPOINT.match(req.url):
                urls.add(req.url.split("?")[0])

        page.on("request", observe)
        verify_window(page, client.who["uid"])
        # Official student IM entry, independent of a school's custom portal.
        page.goto(
            "https://fe.chaoxing.com/front/webim/index.html",
            wait_until="domcontentloaded",
            timeout=30000,
        )
        for _ in range(60):
            frame = next((x for x in page.frames if im_host(x.url)), None)
            if frame:
                rows = frame.evaluate(CONVERSATIONS)
                if rows:
                    yield frame, rows, urls
                    return
            page.wait_for_timeout(400)
        raise Problem("IM_UNAVAILABLE", "网页消息面板为空或页面结构已改变。")


def read_history(frame, urls, chat, count):
    url, mine = endpoint(urls)
    require(im_host(frame.url), "IM_UNAVAILABLE", "消息页面已切换。")
    key = chat["id"]
    queues = [key + "@conference.easemob.com", key] if chat["group"] else [key, key + "@easemob.com"]
    raw = None
    for queue in queues:
        raw = frame.evaluate(HISTORY, {"url": url, "queue": queue, "count": count})
        if raw:
            break
    require(
        raw is not None and (raw or not chat.get("latest")),
        "NO_HISTORY",
        "未能读取消息历史，请查看官方会话。",
    )
    messages = {}
    skipped = 0
    for record in raw or []:
        try:
            r = decode(record)
        except (ValueError, TypeError, RecursionError):
            skipped += 1
            continue
        r["mine"] = r["sender_id"] == mine
        messages[r["id"]] = r
    return sorted(messages.values(), key=lambda item: item["ts"]), skipped


@command
def chats(client, query: str = "", unread: bool = False):
    """列出本人课程群与会话编号。读取会话列表，不逐个点击。"""
    with im_page(client) as (_, rows, _urls):
        hits = [
            r for r in rows if query.casefold() in r["name"].casefold() and (not unread or r["unread"])
        ]
        return {"items": hits[:200], "total": len(hits)}


@command
def messages(
    client,
    chat_id: str,
    query: str = "",
    limit: Annotated[int, Field(ge=1, le=100)] = 50,
    anchor: str = "",
    radius: Annotated[int, Field(ge=1, le=20)] = 4,
):
    """单个会话的最近消息，支持正文、发送人编号或卡片关键词检索，anchor 指定消息编号查看上下文。"""
    with im_page(client) as (frame, rows, urls):
        chat = conversation(rows, chat_id)
        data, skipped = read_history(frame, urls, chat, limit)
        if anchor:
            ix = next((i for i, x in enumerate(data) if x["id"] == anchor), None)
            if ix is None:
                raise Problem("NOT_FOUND", "本页未找到目标消息。")
            data = data[max(0, ix - radius) : ix + radius + 1]
        if query:
            data = [
                x
                for x in data
                if query.casefold() in (x["text"] + x["sender_id"] + str(x["cards"])).casefold()
            ]
        return {"chat": chat, "items": data, "undecoded": skipped, "scope": "最近一页，未存储历史消息"}


def chat_label(chat):
    return ("群聊" if chat["group"] else "私聊") + " · " + str(chat["name"]) + " [" + chat["id"] + "]"


@command(access="preview")
def prepare_message(client, chat_id: str, message: str):
    """预览发送一条指定会话的单行纯文本。实验功能，确认时会打开该会话，可能标记已读。"""
    require(
        message.strip()
        and len(message) <= 1500
        and not re.search(r"[\r\n\x00-\x1f]", message)
        and text(message) == message,
        "BAD_MESSAGE",
        "仅支持无控制字符、无敏感链接的单行纯文本。",
    )
    with im_page(client) as (_, rows, _urls):
        chat = conversation(rows, chat_id)
        label = chat_label(chat)
        require(chat["name"] and text(label, 256) == label, "BAD_CHAT", "无法准确显示会话名。")
        require(
            sum(1 for c in rows if c["name"] == chat["name"]) == 1,
            "AMBIGUOUS",
            "会话重名，请使用官方客户端。",
        )
        return prepare(
            client,
            "message",
            ["im", chat_id],
            label,
            {"chat_id": chat_id, "label": label, "message": message},
            {"chat": label, "message": message},
            ttl=180,
        )


def bind_chat(frame, chat):
    """Refuse to guess from the title. Require both an exact list data ID and an active ID."""
    name = chat["name"]
    cid = chat["id"]
    require(im_host(frame.url), "WRONG_CHAT", "当前不是官方消息页。")
    selector = ", ".join(
        f'[{k}="{cid}"]:visible'
        for k in ("data-conversation-id", "data-session-id", "data-chat-id", "data-id")
    )
    match = frame.locator(selector).filter(has=frame.get_by_text(name, exact=True))
    require(match.count() == 1, "CHAT_UI", "页面未提供唯一会话编号，未点击或发送。")
    match.click()
    frame.wait_for_timeout(450)
    check_current_chat(frame, chat)


def check_current_chat(frame, chat):
    require(im_host(frame.url), "WRONG_CHAT", "消息页已变化。")
    active = frame.evaluate("""()=>{
      const x=document.querySelector('#app,[data-v-app]')?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value;
      const a=x?.conversation;
      const current=a?.currentConversation ?? a?.currentSession ?? a?.activeConversation;
      return String(current?.id??a?.currentConversationId??a?.activeConversationId??'');
    }""")
    require(active == chat["id"], "WRONG_CHAT", "当前会话编号不符或未能验证，已停止。")


@executor("message")
def commit_message(client, body):
    with im_page(client, visible=True) as (frame, rows, urls):
        chat = conversation(rows, body["chat_id"])
        require(
            chat_label(chat) == body["label"]
            and sum(1 for c in rows if c["name"] == chat["name"]) == 1,
            "WRONG_CHAT",
            "会话名或类型已变化。",
        )
        before, skipped = read_history(frame, urls, chat, 20)
        require(not skipped, "IM_INCOMPLETE", "无法完整识别最近的消息，已停止。")
        bind_chat(frame, chat)
        editor = frame.locator('[contenteditable="true"]:visible, textarea:visible')
        require(editor.count() == 1, "AMBIGUOUS", "无法唯一识别输入框。")
        old = editor.evaluate("el=>el.value ?? el.innerText")
        require(not (old or "").strip(), "HAS_DRAFT", "会话已有未发草稿，将保留原内容。")
        button = frame.get_by_role("button", name="发送", exact=True)
        require(button.count() == 1, "CHAT_UI", "无法唯一识别发送按钮。")
        editor.fill(body["message"])
        require(
            editor.evaluate("el=>el.value ?? el.innerText") == body["message"],
            "MISMATCH",
            "输入内容不符。",
        )
        check_current_chat(frame, chat)
        client.begin_write()
        button.click()
        frame.wait_for_timeout(1800)
        after, skipped = read_history(frame, urls, chat, 25)
        seen = {r["id"] for r in before}
        matches = [
            m
            for m in after
            if m["id"] not in seen
            and m["mine"]
            and m["text"] == body["message"]
            and m["ts"] >= max((r["ts"] for r in before), default=0)
        ]
        ok = len(matches) == 1 and not skipped
        return {
            "state": "verified" if ok else "uncertain",
            "verified": ok,
            "message_id": matches[0]["id"] if ok else None,
        }
