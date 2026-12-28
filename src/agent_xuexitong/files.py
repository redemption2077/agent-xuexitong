"""Course materials, drive and the explicit local attachment inbox."""

from __future__ import annotations

import hashlib
import os
import re
from pathlib import Path
from urllib.parse import urljoin, urlsplit

import requests

from ._read.client import URL_DOWNLOAD, URL_PAN_DOWNLOAD, URL_PAN_INDEX, parse_cd_filename
from .common import (
    Problem,
    digits,
    filename,
    home,
    output_dir,
    private_dir,
    read_private,
    require,
    store_file,
)
from .network import APP_HOSTS, CHALLENGE, REDIRECT, blocked, safe_url
from .registry import command

MAX_UPLOAD = 50 * 1024**2
MAX_DOWNLOAD = 500 * 1024**2
ALLOWED = {
    ".pdf",
    ".doc",
    ".docx",
    ".ppt",
    ".pptx",
    ".xls",
    ".xlsx",
    ".txt",
    ".md",
    ".csv",
    ".png",
    ".jpg",
    ".jpeg",
    ".webp",
    ".gif",
    ".mp3",
    ".m4a",
    ".mp4",
    ".mov",
    ".zip",
    ".7z",
    ".rar",
}
ATTACHMENT = {
    ".pdf",
    ".doc",
    ".docx",
    ".ppt",
    ".pptx",
    ".xls",
    ".xlsx",
    ".txt",
    ".csv",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".zip",
    ".rar",
    ".7z",
    ".mp3",
    ".mp4",
}


def inbox_dir():
    return private_dir(home() / "inbox")


def validate_name(name):
    require(
        name == filename(name) and Path(name).suffix.lower() in ATTACHMENT,
        "BAD_FILE",
        "请使用待交目录中的单个常见文档、图片、音视频或压缩文件名。",
    )


def stage(path):
    """Only the user-run CLI can read a path outside the dedicated inbox."""
    path = Path(path).expanduser()
    validate_name(path.name)
    require(not path.is_symlink() and path.is_file(), "BAD_FILE", "待交文件必须为普通文件。")
    fd = os.open(path, os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0))
    with os.fdopen(fd, "rb") as source:
        result = store_file(inbox_dir(), path.name, iter(lambda: source.read(65536), b""), MAX_UPLOAD)
    return {**result, "name": Path(result["path"]).name, "uploaded": False}


def attachment(name):
    validate_name(name)
    try:
        raw = read_private(inbox_dir() / name, MAX_UPLOAD)
    except OSError:
        raise Problem("BAD_FILE", "文件不在待交目录或不可读取，请先用 axxt stage 选择文件。") from None
    require(raw, "EMPTY_FILE", "不能上传空文件。")
    return {"name": name, "sha256": hashlib.sha256(raw).hexdigest(), "bytes": len(raw)}, raw


@command(online=False)
def inbox():
    """列出用户用 axxt stage 选定的待交文件。不会读取个人目录或自动上传。"""
    path = inbox_dir()
    return {
        "directory": str(path),
        "files": [
            {"name": p.name, "bytes": p.stat().st_size}
            for p in sorted(path.iterdir())
            if not p.is_symlink() and p.is_file() and p.suffix.lower() in ATTACHMENT
        ][:100],
    }


def download_stream(client, url, *, params=None, referer=None, suggested="", expected=None):
    """Validate every redirect. A separate cookie-free connection serves third-party CDNs."""
    with requests.Session() as plain:
        plain.trust_env = False
        for _ in range(6):
            safe_url(url, cdn=True)
            host = urlsplit(url).hostname
            session = client.session if host in APP_HOSTS else plain
            if CHALLENGE.search(urlsplit(url).path):
                blocked()
            headers = {"Accept-Encoding": "identity"}
            if referer:
                headers["Referer"] = referer
            with session.get(
                url,
                params=params,
                headers=headers,
                stream=True,
                allow_redirects=False,
                timeout=(8, 45),
            ) as res:
                if res.status_code in REDIRECT:
                    require(res.headers.get("Location"), "BAD_REDIRECT", "下载地址缺失。")
                    url = urljoin(url, res.headers["Location"])
                    params = None
                    continue
                if res.status_code in (202, 403, 429):
                    blocked()
                media = res.headers.get("Content-Type", "").partition(";")[0].strip().casefold()
                subtype = media.partition("/")[2].split("+")
                require(
                    res.status_code == 200
                    and not {
                        "html",
                        "xml",
                        "xhtml",
                        "json",
                        "javascript",
                        "x-javascript",
                    }.intersection(subtype)
                    and res.headers.get("Content-Encoding", "identity").lower() == "identity",
                    "NOT_FILE",
                    "平台未返回可保存的文件。",
                )
                name = (
                    suggested
                    or parse_cd_filename(res.headers.get("Content-Disposition", ""))
                    or "download.bin"
                )
                extension = {
                    "image/png": ".png",
                    "image/jpeg": ".jpg",
                    "image/gif": ".gif",
                    "application/pdf": ".pdf",
                    "image/webp": ".webp",
                }.get(media, ".bin")
                if Path(name).suffix.lower() not in ALLOWED:
                    name = filename(name) + extension
                n = res.headers.get("Content-Length")
                if n:
                    require(
                        n.isdecimal() and 0 < int(n) <= MAX_DOWNLOAD,
                        "FILE_TOO_LARGE",
                        "下载大小不符合限制。",
                    )
                    require(not expected or int(n) == expected, "SIZE_CHANGED", "文件大小已变化。")

                def chunks():
                    first = True
                    for b in res.iter_content(65536):
                        if first and b:
                            require(
                                not re.match(rb"\s*(?:<!doctype html|<html|<script)", b[:120], re.I),
                                "NOT_FILE",
                                "返回内容为网页。",
                            )
                            first = False
                        yield b

                return store_file(
                    output_dir(), name, chunks(), MAX_DOWNLOAD, int(n) if n else expected or None
                )
    raise Problem("BAD_REDIRECT", "下载跳转次数过多。")


def material_rows(client, c, folder):
    current = client.fetch_materials(c)
    parts = folder.split("/") if folder else []
    require(len(parts) <= 10, "DEPTH", "最多访问 10 层子目录。")
    for part in parts:
        match = [x for x in current if str(x["data_id"]) == digits(part) and x["type"] == "afolder"]
        require(len(match) == 1, "FOLDER_MISSING", "课程资料目录不存在或不唯一。")
        current = client.fetch_materials(c, int(part), match[0]["enc"])
    return current


@command
def materials(client, course: str, folder: str = "", search: str = ""):
    """列出指定目录的课程资料，folder 使用斜杠分隔的目录编号。搜索会下钻最多 30 个目录。"""
    c = client.course(course)
    queue = [(folder, material_rows(client, c, folder))]
    hits: list[dict] = []
    visited: set[str] = set()
    while queue and len(visited) < 30 and len(hits) < 200:
        path, rows = queue.pop(0)
        visited.add(path.rsplit("/", 1)[-1])
        if rows is None:
            rows = material_rows(client, c, path)
        for r in rows:
            key = str(r["data_id"])
            new = "/".join(filter(None, [path, key]))
            directory = r["type"] == "afolder"
            if search.casefold() in r["name"].casefold():
                hits.append(
                    {
                        "folder": path,
                        "id": key,
                        "name": r["name"],
                        "type": r["type"],
                        **({"open_folder": new} if directory else {}),
                    }
                )
            if search and directory and key not in visited and new.count("/") < 10:
                queue.append((new, None))
    return {"items": hits[:200], "truncated": bool(queue) or len(hits) > 200}


@command(access="file")
def download(client, course: str, file_id: str, folder: str = ""):
    """从指定课程和目录下载一个已列出的资料，返回本地路径、大小、SHA-256。"""
    c = client.course(course)
    rows = material_rows(client, c, folder)
    matches = [r for r in rows if str(r["data_id"]) == digits(file_id) and r["type"] != "afolder"]
    require(len(matches) == 1, "FILE_MISSING", "无法唯一定位该课程资料。")
    return download_stream(
        client,
        URL_DOWNLOAD,
        params={
            "dataId": file_id,
            "classId": c["clazzid"],
            "cpi": c["cpi"],
            "courseId": c["courseid"],
            "ut": "s",
        },
        referer="https://pan-yz.chaoxing.com/",
        suggested=matches[0]["name"],
    )


@command
def drive(client, folder: str = ""):
    """列出个人云盘文件和子文件夹，使用返回的文件夹编号继续浏览。"""
    info = client.fetch_pan_files(digits(folder) if folder else "")
    return {
        "items": info["items"],
        "folder": info["folder_id"],
        "total": info["total"],
        "complete": len(info["items"]) == int(info["total"]),
    }


@command(access="file")
def drive_download(client, file_id: str, folder: str = ""):
    """下载本人云盘中小于 500 MiB 的单个文件，保存前检查长度。"""
    info = client.fetch_pan_files(digits(folder) if folder else "")
    matches = [r for r in info["items"] if r["id"] == digits(file_id) and r["kind"] == "file"]
    require(len(matches) == 1, "FILE_MISSING", "没有找到唯一文件。")
    item = matches[0]
    require(item["filesize"] < MAX_DOWNLOAD, "FILE_TOO_LARGE", "大文件请使用官方客户端。")
    params = {
        "fleid": file_id,
        "puid": item.get("puid") or info["puid"],
        "currentFolderId": info["folder_id"],
        "p_auth_token": "",
        "encryptedId": item["encrypted_id"],
        "auditRecordIdEnc": "",
    }
    return download_stream(
        client,
        URL_PAN_DOWNLOAD,
        params=params,
        referer=URL_PAN_INDEX,
        suggested=item["name"],
        expected=item["filesize"],
    )
