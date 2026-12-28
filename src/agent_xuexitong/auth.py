"""User-approved sessions. QR flow adapted from yjp-jdp/chaoxing-mcp (MIT)."""

from __future__ import annotations

import re
import secrets
import time

from bs4 import BeautifulSoup

from ._read.client import URL_ACCOUNT_MANAGE
from .common import Problem, get_json, home, put_json, require, save_private
from .network import AUTH, BASE, Transport, serialize

SESSION = "session.json"
QR = "qr-session.json"
LIFETIME = 260


def identity(http):
    # Some institutions redirect /base to their own portal over plain HTTP.
    # Stay on the official HTTPS account endpoint, never forward authentication.
    ids = {c.value for c in http.session.cookies if c.name == "_uid" and not c.is_expired()}
    fids = {c.value for c in http.session.cookies if c.name == "fid" and not c.is_expired()}
    if len(ids) == 1 and len(fids) == 1:
        account = http.get(URL_ACCOUNT_MANAGE, allow_redirects=False)
        if account.status_code == 200:
            dom = BeautifulSoup(account.text, "html.parser")
            uid_tag = dom.select_one("#uid")
            if uid_tag:
                account_id = uid_tag.get_text(strip=True)
                tenant = next(iter(fids))
                require(
                    account_id in ids
                    and re.fullmatch("[0-9]{1,24}", account_id)
                    and account_id != "0"
                    and re.fullmatch("[0-9]{1,24}", tenant),
                    "ACCOUNT_UNVERIFIED",
                    "登录会话与平台个人资料不一致。",
                )
                name_tag = dom.select_one("span#messageName, #messageName")
                schools = dom.select("#messageFid li")
                title = schools[0].find(string=True, recursive=False) if len(schools) == 1 else ""
                return {
                    "uid": account_id,
                    "fid": tenant,
                    "name": name_tag.get_text(strip=True) if name_tag else "",
                    "school": str(title or "").strip(),
                }, None
    page = http.get(BASE).text
    uid = re.search(r"""(?:\bvar\s+uid\s*=|["']uid["']\s*:)\s*["']?(\d+)""", page)
    fid = re.search(r"""(?:\bvar\s+fid\s*=|["']fid["']\s*:)\s*["']?(\d+)""", page)
    cookie_ids = {c.value for c in http.session.cookies if c.name == "_uid" and not c.is_expired()}
    require(
        uid and fid and uid[1] != "0" and (not cookie_ids or cookie_ids == {uid[1]}),
        "ACCOUNT_UNVERIFIED",
        "未能从个人空间确认账号或机构，请重新登录。",
    )
    if uid is None or fid is None:
        raise Problem("ACCOUNT_UNVERIFIED", "平台没有返回账号标识。")
    soup = BeautifulSoup(page, "html.parser")
    name = soup.select_one('[aria-label^="账号："]')
    school = soup.select_one("#siteName")
    return {
        "uid": uid[1],
        "fid": fid[1],
        "name": str(name.get("aria-label") or "")[3:].strip() if name else "",
        "school": (school.get("title") or school.get_text(strip=True)) if school else "",
    }, page


def save_session(http, expected=None):
    who, _ = identity(http)
    if expected:
        require(who["uid"] == expected, "ACCOUNT_CHANGED", "账号已改变，请重新登录。")
    cookies = serialize(http.session)
    require(cookies, "NO_COOKIES", "登录未建立会话。")
    state = {
        "identity": who,
        "cookies": cookies,
        "agent": http.session.headers["User-Agent"],
        "saved": int(time.time()),
        "generation": secrets.token_hex(16),
    }
    put_json(home() / SESSION, state)
    return who


def clear_qr():
    for name in [QR, "login-qr.png", "login-qr.jpg"]:
        (home() / name).unlink(missing_ok=True)


def start_qr():
    """Request an ephemeral QR image locally. Neither UUID nor cookies leave the adapter."""
    h = Transport()
    try:
        h.get(AUTH + "/login", params={"fid": "-1", "refer": BASE}, login=True)
        hdr = {"Referer": AUTH + "/login", "X-Requested-With": "XMLHttpRequest"}
        challenge = h.post(AUTH + "/refreshQRCode", data="", headers=hdr, login=True).json()
        require(
            challenge.get("uuid") and challenge.get("enc"),
            "NO_QR",
            "登录服务未返回二维码，请使用浏览器登录。",
        )
        raw = h.get(
            AUTH + "/createqr",
            params={"uuid": challenge["uuid"], "fid": -1},
            headers=hdr,
            login=True,
            limit=1024**2,
        ).content
        ext = (
            "png"
            if raw.startswith(b"\x89PNG\r\n\x1a\n")
            else "jpg"
            if raw.startswith(b"\xff\xd8\xff")
            else None
        )
        if not ext:
            raise Problem("NO_QR", "二维码图像无效。")
        clear_qr()
        path = home() / ("login-qr." + ext)
        save_private(path, raw)
        put_json(
            home() / QR,
            {
                "at": time.time(),
                "uuid": challenge["uuid"],
                "enc": challenge["enc"],
                "cookies": serialize(h.session),
            },
        )
        return {
            "status": "waiting",
            "path": str(path),
            "expires_in": LIFETIME,
            "instruction": "只在本人设备上打开图片，用学习通扫码确认。不要把二维码发布或上传。",
        }
    finally:
        h.close()


def poll_qr():
    state = get_json(home() / QR)
    require(state, "NO_QR", "没有正在等待的扫码登录。")
    if not 0 <= time.time() - state["at"] < LIFETIME:
        clear_qr()
        raise Problem("EXPIRED", "二维码已过期。")
    h = Transport(state["cookies"])
    try:
        if state.get("approved"):
            who = save_session(h)
            clear_qr()
            return {"status": "verified", "account": who}
        result = h.post(
            AUTH + "/getauthstatus/v2",
            login=True,
            headers={"Referer": AUTH + "/login", "X-Requested-With": "XMLHttpRequest"},
            data={"uuid": state["uuid"], "enc": state["enc"], "doubleFactorLogin": "0"},
        ).json()
        if result.get("status") not in (True, 1, "true", "1"):
            if str(result.get("type")) == "2":
                clear_qr()
                raise Problem("EXPIRED", "二维码已失效，请重新登录。")
            put_json(home() / QR, {**state, "cookies": serialize(h.session)})
            return {"status": "confirm_on_phone" if str(result.get("type")) == "4" else "waiting"}
        # Never follow an arbitrary return URL. Only verify on the fixed HTTPS account page.
        put_json(home() / QR, {"at": state["at"], "approved": True, "cookies": serialize(h.session)})
        who = save_session(h)
        clear_qr()
        return {"status": "verified", "account": who}
    finally:
        h.close()


def session_state():
    state = get_json(home() / SESSION)
    require(state, "LOGIN_REQUIRED", "请先运行 axxt login 或 axxt login --browser 在本机登录。")
    return state


def logout():
    """Remove only files owned by this app. Never erase user-selected documents."""
    from .journal import Journal
    from .study import LIVE, launch_lock

    with launch_lock():
        root = home()
        windows = root / "windows"
        require(not windows.is_symlink(), "UNSAFE_DIR", "窗口目录不能为符号链接。")
        jobs = [p for p in windows.glob("*.json") if re.fullmatch("[a-f0-9]{24}", p.stem)]
        for file in jobs:
            state = get_json(file) or {}
            require(
                not (state.get("status") in LIVE and time.time() - state.get("updated", 0) < 150),
                "BUSY",
                "请先停止活动窗口，再退出本机登录。",
            )
        Journal().wipe()
        clear_qr()
        (root / SESSION).unlink(missing_ok=True)
        for file in jobs:
            file.unlink(missing_ok=True)
            file.with_suffix(".stop").unlink(missing_ok=True)
        for path in root.glob("term-*.json"):
            if re.fullmatch(r"term-[a-f0-9]{64}", path.stem):
                path.unlink(missing_ok=True)
    return {
        "local_session": "removed",
        "note": "本机登录、选课偏好和操作记录已清除。保留待交文件和下载内容。",
    }
