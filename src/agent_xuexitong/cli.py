"""The CLI generates named parameters from the same schema exposed by MCP."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time

from . import __version__
from .common import Problem, canonical
from .registry import dispatch, load_commands


def json_value(raw):
    if raw == "-":
        raw = sys.stdin.read(1024**2 + 1)
    try:
        return json.loads(raw)
    except ValueError:
        raise argparse.ArgumentTypeError("参数须为 JSON，也可用 - 从标准输入读入。") from None


def parser():
    app = argparse.ArgumentParser(prog="axxt", description="Agent Xuexitong · 本地 CLI 与 MCP")
    app.add_argument("--version", action="version", version=__version__)
    sub = app.add_subparsers(dest="action", required=True)
    stage = sub.add_parser("stage", help="将本人指定的文件复制到私有待交目录，不上传")
    stage.add_argument("path")
    review = sub.add_parser("reviewed", help="本人已在平台核实一笔待定记录，仅解锁本地预览，绝不重发")
    review.add_argument("--ticket", required=True)
    review.add_argument("--target", required=True)
    sub.add_parser("mcp", help="启动 stdio MCP 服务")
    sub.add_parser("schema", help="导出所有工具的 JSON Schema")
    login = sub.add_parser("login", help="本人在本机扫码或使用独立浏览器登录")
    login.add_argument("--browser", action="store_true", help="在干净的浏览器窗口中手动登录")
    login.add_argument("--no-open", action="store_true", help="只显示二维码本地路径")
    for spec in load_commands().values():
        cli = spec.name.replace("_", "-")
        argp = sub.add_parser(cli, help=spec.description, description=spec.description)
        schema = spec.model.model_json_schema()
        for key, field in schema["properties"].items():
            attrs = {
                "required": key in schema.get("required", []),
                "default": argparse.SUPPRESS,
                "help": field.get("description", key),
            }
            if field.get("type") == "boolean":
                attrs["action"] = argparse.BooleanOptionalAction
            elif field.get("type") == "integer":
                attrs["type"] = int
            elif field.get("type") in ("object", "array") or "anyOf" in field:
                attrs["type"] = json_value
                attrs["metavar"] = "JSON"
                attrs["help"] += "（JSON 或 - 读标准输入）"
            elif field.get("enum"):
                attrs["choices"] = field["enum"]
            argp.add_argument("--" + key.replace("_", "-"), **attrs)
        argp.add_argument("--json", action="store_true", help="紧凑 JSON")
    return app


def login(browser, no_open):
    if browser:
        from .browser import browser_login

        return {"ok": True, "data": browser_login()}
    result = dispatch("login_qr", {})
    if not result["ok"]:
        return result
    path = result["data"]["path"]
    print("请用学习通扫码并在手机确认。二维码仅限本人使用。", path, file=sys.stderr, flush=True)
    if not no_open:
        try:
            if sys.platform == "darwin":
                subprocess.run(["/usr/bin/open", path], check=False)
            elif os.name == "nt":
                os.startfile(path)
            elif os.getenv("DISPLAY") or os.getenv("WAYLAND_DISPLAY"):
                subprocess.run(["xdg-open", path], check=False)
        except OSError:
            print("请在本机打开上面的图片。", file=sys.stderr)
    try:
        while True:
            time.sleep(2.5)
            result = dispatch("login_poll", {})
            if not result["ok"] or result["data"]["status"] not in ("waiting", "confirm_on_phone"):
                return result
    except KeyboardInterrupt:
        from .auth import clear_qr

        clear_qr()
        raise


def main():
    kwargs = vars(parser().parse_args())
    name = kwargs.pop("action").replace("-", "_")
    compact = kwargs.pop("json", False)
    try:
        if name == "mcp":
            from .mcp import main as start

            return start()
        if name == "reviewed":
            from .client import Client
            from .journal import Journal

            client = Client()
            try:
                result = {
                    "ok": True,
                    "data": Journal().acknowledge(client.owner, kwargs["ticket"], kwargs["target"]),
                }
            finally:
                client.close()
        elif name == "stage":
            from .files import stage

            result = {"ok": True, "data": stage(kwargs["path"])}
        elif name == "schema":
            result = {name: s.model.model_json_schema() for name, s in load_commands().items()}
        elif name == "login":
            result = login(**kwargs)
        else:
            result = dispatch(name, kwargs)
    except Problem as exc:
        result = exc.result()
    except OSError:
        result = Problem("LOCAL_ERROR", "无法访问本机路径或启动应用。").result()
    except KeyboardInterrupt:
        raise SystemExit(130) from None
    print(canonical(result) if compact else json.dumps(result, indent=2, ensure_ascii=False))
    if result.get("ok") is False:
        raise SystemExit(1)
