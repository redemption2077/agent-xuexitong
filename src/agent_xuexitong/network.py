"""One scoped HTTP transport. No credentials in errors, no replay of writes."""

from __future__ import annotations

import re
import time
from urllib.parse import urljoin, urlsplit

import requests

from .common import Problem, require

AUTH = "https://passport2.chaoxing.com"
BASE = "https://i.chaoxing.com/base"
MOOC = "https://mooc1.chaoxing.com"
MOBILE = "https://mobilelearn.chaoxing.com"
APP_HOSTS = frozenset(
    {
        "passport2.chaoxing.com",
        "i.chaoxing.com",
        "passport.chaoxing.com",
        "mooc1.chaoxing.com",
        "mooc1-api.chaoxing.com",
        "mooc1-2.chaoxing.com",
        "mooc2-ans.chaoxing.com",
        "kb.chaoxing.com",
        "mobilelearn.chaoxing.com",
        "notice.chaoxing.com",
        "learn.chaoxing.com",
        "pan-yz.cldisk.com",
        "pan-yz.chaoxing.com",
        "fe.chaoxing.com",
    }
)
CDN_SUFFIXES = (".cldisk.com", ".chaoxing.com", ".chaoxingcdn.com", ".chaoxingcdn.net")
REDIRECT = (301, 302, 303, 307, 308)
CHALLENGE = re.compile(
    r"antispider|showverify|/captcha\b|/verifycode|安全验证|请完成验证|请滑动滑块|操作异常.{0,35}验证码",
    re.I,
)


def safe_url(url: str, *, cdn=False, hosts=APP_HOSTS) -> str:
    try:
        require(
            isinstance(url, str)
            and 0 < len(url) < 8192
            and not re.search(r"[\s\\\x00-\x1f\x7f]", url),
            "BAD_URL",
            "地址格式异常。",
        )
        parts = urlsplit(url)
        host = parts.hostname or ""
        allowed = host in hosts or (cdn and host.endswith(CDN_SUFFIXES))
        require(
            allowed
            and parts.scheme == "https"
            and not parts.fragment
            and parts.port in (None, 443)
            and parts.username is None
            and parts.password is None
            and re.fullmatch(r"[a-z0-9.-]+", host),
            "BAD_URL",
            "已阻止非预期站点、端口或跳转。",
        )
    except ValueError:
        raise Problem("BAD_URL", "地址格式异常。") from None
    return url


def blocked():
    raise Problem("VERIFICATION", "平台要求验证或限制访问，请在官方客户端处理后再操作。")


def serialize(session: requests.Session) -> list[dict]:
    rows = []
    for item in session.cookies:
        domain = item.domain.lower()
        if domain.lstrip(".") not in APP_HOSTS | {"chaoxing.com", "cldisk.com"}:
            continue
        if item.is_expired():
            continue
        rows.append(
            {
                "name": item.name,
                "value": item.value,
                "domain": domain,
                "path": item.path or "/",
                "secure": True,
                "expires": item.expires,
                "hostOnly": not item.domain_specified,
                "httpOnly": item.has_nonstandard_attr("HttpOnly"),
            }
        )
    return rows


def restore(session, rows):
    for c in rows:
        domain = c["domain"].lower()
        require(
            domain.lstrip(".") in APP_HOSTS | {"chaoxing.com", "cldisk.com"}
            and not re.search(r"[\r\n;]", str(c["value"]) + c["name"]),
            "BAD_SESSION",
            "会话域或格式异常。",
        )
        expiry = c.get("expires")
        if expiry and expiry > 0 and expiry <= time.time():
            continue
        cookie = requests.cookies.create_cookie(
            c["name"],
            c["value"],
            domain=domain,
            path=c.get("path") or "/",
            secure=True,
            expires=int(expiry) if expiry and expiry > 0 else None,
            rest={"HttpOnly": None} if c.get("httpOnly") else {},
        )
        cookie.domain_specified = not c.get("hostOnly", False)
        session.cookies.set_cookie(cookie)


class Transport:
    def __init__(self, cookies=(), agent=None):
        self.session = requests.Session()
        self.session.trust_env = False
        self.session.headers.update(
            {
                "User-Agent": agent
                or "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36",
                "Accept-Language": "zh-CN,zh;q=0.9",
            }
        )
        restore(self.session, cookies)

    def close(self):
        self.session.close()

    def get(self, url, **kw):
        return self.request("GET", url, **kw)

    def post(self, url, **kw):
        return self.request("POST", url, **kw)

    def request(
        self, method, url, *, allow_redirects=True, write=False, login=False, limit=8 * 1024**2, **kw
    ):
        """All redirects are inspected. Mutations use a single exchange, including sign-in GETs."""
        allowed_change = method == "GET" and not write
        for _hop in range(6):
            safe_url(url)
            if CHALLENGE.search(urlsplit(url).path):
                blocked()
            if (
                not login
                and urlsplit(url).hostname in {"passport.chaoxing.com", "passport2.chaoxing.com"}
                and "/login" in urlsplit(url).path
            ):
                raise Problem("LOGIN_REQUIRED", "登录已过期，请重新扫码。")
            try:
                with self.session.request(
                    method, url, allow_redirects=False, stream=True, timeout=(8, 24), **kw
                ) as res:
                    if res.status_code in (202, 403, 429):
                        blocked()
                    if res.status_code in REDIRECT:
                        target = urljoin(res.url, res.headers.get("Location", ""))
                        require("Location" in res.headers, "BAD_REDIRECT", "缺少跳转地址。")
                        if not allow_redirects or write:
                            return res
                        require(allowed_change, "REDIRECT", "请求遇到意外跳转，未重放。")
                        url = safe_url(target)
                        kw.pop("params", None)
                        kw.pop("headers", None)
                        continue
                    require(
                        200 <= res.status_code < 300,
                        "HTTP_ERROR",
                        f"平台返回 HTTP {res.status_code}。",
                    )
                    data = bytearray()
                    for part in res.iter_content(65536):
                        data.extend(part)
                        require(len(data) <= limit, "TOO_LARGE", "平台响应过大，读取已停止。")
                    res._content = bytes(data)
                    res._content_consumed = True
                    if not res.encoding or res.encoding.lower() == "iso-8859-1":
                        res.encoding = "utf-8"
                    if "image/" not in res.headers.get("Content-Type", ""):
                        head = res.text[:12000]
                        if re.search(
                            r"<title[^>]*>\s*(?:安全验证|操作异常|访问验证)|9010.{0,40}验证码|请完成安全验证",
                            head,
                            re.I,
                        ):
                            blocked()
                        if not login and re.search(
                            r"<title[^>]*>[^<]*(?:用户登录|学习通登录|超星登录)|<input[^>]*type=[\"']password",
                            head,
                            re.I,
                        ):
                            raise Problem("LOGIN_REQUIRED", "登录已过期，请重新扫码。")
                    return res
            except requests.RequestException as exc:
                raise Problem("NETWORK", "请求失败或超时，未自动重试。") from exc
        raise Problem("BAD_REDIRECT", "平台跳转次数过多。")
