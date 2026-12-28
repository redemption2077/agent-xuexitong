"""Generate the public command reference from the same registry used at runtime."""

import argparse
from pathlib import Path

from agent_xuexitong.registry import load_commands

ROOT = Path(__file__).resolve().parents[1]
PATH = ROOT / "docs/COMMANDS.md"
LABELS = {
    "read": "查询",
    "preview": "预览或打开页面",
    "file": "本机文件",
    "session": "登录会话",
    "commit": "远端写入",
    "local": "本机状态",
}


def render():
    commands = load_commands()
    lines = [
        "# 命令参考",
        "",
        f"CLI 与 MCP 共用 {len(commands)} 个操作。带星号的参数必填，具体类型和默认值可以通过 `axxt schema` 查看。",
        "",
        "CLI 另有 login、mcp、schema、stage、reviewed 和 --version。文件选择和待核实记录的人工解锁仅在终端提供。",
        "",
        "| CLI | MCP | 范围 | 参数 | 用途 |",
        "| --- | --- | --- | --- | --- |",
    ]
    quote = "`"
    for name, spec in sorted(commands.items()):
        schema = spec.model.model_json_schema()
        flags = [
            quote
            + "--"
            + k.replace("_", "-")
            + quote
            + ("∗" if k in schema.get("required", []) else "")
            for k in schema["properties"]
        ]
        lines.append(
            "| "
            + " | ".join(
                [
                    quote + "axxt " + name.replace("_", "-") + quote,
                    quote + "ax_" + name + quote,
                    LABELS[spec.access],
                    " ".join(flags) or "—",
                    spec.description.replace("|", r"\|"),
                ]
            )
            + " |"
        )
    lines.extend(["", "由 tools/reference.py 生成。请修改工具说明后重新生成。", ""])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    if parser.parse_args().check:
        if PATH.read_text(encoding="utf-8") != render():
            raise SystemExit("Command documentation is out of date")
    else:
        PATH.write_text(render(), encoding="utf-8")


if __name__ == "__main__":
    main()
