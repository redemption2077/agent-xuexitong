"""Opt-in official pages in a fresh browser, with no access to the user's Chrome profile."""

from __future__ import annotations

import sys
import time
from contextlib import contextmanager
from urllib.parse import urlsplit

from . import auth
from .common import Problem, require
from .network import APP_HOSTS, AUTH, Transport, serialize


def browser_rows(cookies):
    out = []
    for row in cookies:
        host = row["domain"].lstrip(".")
        if host not in APP_HOSTS | {"cldisk.com", "chaoxing.com"}:
            continue
        cookie = {k: row[k] for k in ("name", "value", "path", "secure", "httpOnly") if k in row}
        cookie["domain"] = host if row.get("hostOnly") else row["domain"]
        if row.get("expires") and row["expires"] > 0:
            cookie["expires"] = row["expires"]
        out.append(cookie)
    return out


@contextmanager
def window(client=None, *, visible=False):
    try:
        from playwright.sync_api import Error as DriverError
        from playwright.sync_api import sync_playwright
    except ImportError:
        raise Problem(
            "BROWSER_REQUIRED", "请安装 agent-xuexitong[browser] 和 Chrome 或 Chromium。"
        ) from None
    try:
        with sync_playwright() as runtime:
            for choice in ("chrome", "msedge", None):
                try:
                    browser = runtime.chromium.launch(
                        channel=choice, headless=not visible, chromium_sandbox=True, timeout=15000
                    )
                    break
                except DriverError:
                    continue
            else:
                raise Problem(
                    "BROWSER_REQUIRED",
                    "无法启动浏览器，请安装 Chrome 或运行 playwright install chromium。",
                )
            try:
                context = browser.new_context(
                    locale="zh-CN",
                    timezone_id="Asia/Shanghai",
                    accept_downloads=False,
                    service_workers="block",
                )
                if client is not None:
                    context.add_cookies(browser_rows(serialize(client.session)))
                page = context.new_page()
                page.set_default_timeout(10000)
                yield page
            finally:
                browser.close()
    except DriverError:
        raise Problem(
            "BROWSER_ERROR", "官方页面未正常加载或窗口已关闭，请重新核实登录和操作记录。"
        ) from None


def browser_login():
    """Login only via the user-operated official page. Limit import to this ephemeral context."""
    with window(visible=True) as page:
        page.goto(
            AUTH + "/login?refer=https%3A%2F%2Fi.chaoxing.com",
            wait_until="domcontentloaded",
            timeout=35000,
        )
        print("请在独立浏览器窗口完成登录。不会保存密码。", file=sys.stderr)
        cutoff = time.monotonic() + 300
        while time.monotonic() < cutoff:
            if page.is_closed():
                break
            page.wait_for_timeout(1500)
            rows = [
                {**r, "hostOnly": not r["domain"].startswith(".")}
                for r in page.context.cookies()
                if r["domain"].lstrip(".") in APP_HOSTS | {"chaoxing.com", "cldisk.com"}
            ]
            if not any(r["name"] == "_uid" and r["value"] for r in rows):
                continue
            if urlsplit(page.url).hostname not in APP_HOSTS:
                continue
            http = Transport(rows, page.evaluate("navigator.userAgent"))
            try:
                account = auth.save_session(http)
                auth.clear_qr()
                return {"status": "verified", "account": account}
            except Problem as exc:
                if exc.code not in ("LOGIN_REQUIRED", "ACCOUNT_UNVERIFIED"):
                    raise
            finally:
                http.close()
    raise Problem("LOGIN_TIMEOUT", "登录取消或已超时。")


def verify_window(page, expected_uid):
    from ._read.client import URL_ACCOUNT_MANAGE

    page.goto(URL_ACCOUNT_MANAGE, wait_until="domcontentloaded", timeout=30000)
    require(
        urlsplit(page.url).hostname == "passport2.chaoxing.com",
        "LOGIN_REQUIRED",
        "无法打开官方个人资料。",
    )
    who = page.locator("#uid").first.text_content(timeout=7500)
    require((who or "").strip() == expected_uid, "ACCOUNT_CHANGED", "未确认当前登录身份。")


def ensure_browser():
    import importlib.util

    require(importlib.util.find_spec("playwright"), "BROWSER_REQUIRED", "请安装 browser 可选依赖。")
