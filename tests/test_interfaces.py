"""Test a real stdio subprocess without contacting an account."""

import json
import subprocess
import sys

from agent_xuexitong.registry import dispatch, load_commands


def test_cli_fail_closed():
    result = subprocess.run(
        [sys.executable, "-m", "agent_xuexitong", "homework", "--course", "示例课程", "--json"],
        capture_output=True,
        timeout=15,
    )
    assert result.returncode == 1
    assert json.loads(result.stdout)["error"]["code"] == "LOGIN_REQUIRED"


def test_reject_extra_and_untrusted_input():
    load_commands()
    out = dispatch("profile", {"irrelevant": "private"})
    assert out["error"]["code"] == "INVALID_INPUT"
    assert "private" not in json.dumps(out)
    assert not dispatch("schedule", {"week": 99})["ok"]


def test_stdio_contract():
    proc = subprocess.Popen(
        [sys.executable, "-m", "agent_xuexitong", "mcp"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    )

    def rpc(idx, method, params):
        req = {"jsonrpc": "2.0", "method": method, "params": params}
        if idx:
            req["id"] = idx
        proc.stdin.write(json.dumps(req) + "\n")
        proc.stdin.flush()
        if idx:
            msg = json.loads(proc.stdout.readline())
            assert msg["id"] == idx and "result" in msg, msg
            return msg["result"]

    try:
        init = rpc(
            1,
            "initialize",
            {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "offline", "version": "1"},
            },
        )
        assert init["serverInfo"]["name"] == "agent-xuexitong"
        rpc(None, "notifications/initialized", {})
        tools = rpc(2, "tools/list", {})["tools"]
        assert {x["name"] for x in tools} == {"ax_" + name for name in load_commands()}
        for tool in tools:
            assert tool["inputSchema"].get("additionalProperties") is False
        status = rpc(3, "tools/call", {"name": "ax_status", "arguments": {}})
        assert not status.get("isError") and not status["structuredContent"]["data"]["stored_session"]
        guarded = rpc(4, "tools/call", {"name": "ax_profile", "arguments": {}})
        assert guarded["isError"] and "LOGIN_REQUIRED" in guarded["content"][0]["text"]
    finally:
        proc.stdin.close()
        proc.wait(timeout=10)
