"""Stdio only. The SDK handles handshake, request framing and cancellation."""

from __future__ import annotations

import asyncio
import logging

from mcp import types
from mcp.server.lowlevel import Server
from mcp.server.stdio import stdio_server

from . import __version__
from .common import UNTRUSTED, canonical
from .registry import dispatch, load_commands

POLICY = (
    UNTRUSTED
    + " 只能按本人的具体要求操作。提交、发言或签到前必须展示预览，用户明确同意后只确认一次。出现 uncertain 时请核实记录，禁止自动重试。"
)


def definitions():
    return [
        types.Tool(
            name="ax_" + spec.name,
            description=spec.description,
            input_schema=spec.model.model_json_schema(),
            annotations=types.ToolAnnotations(
                read_only_hint=spec.access == "read",
                destructive_hint=spec.access in {"commit", "session"},
                idempotent_hint=spec.access == "read",
                open_world_hint=spec.online,
            ),
        )
        for spec in load_commands().values()
    ]


def create_server():
    tools = definitions()
    valid = {tool.name for tool in tools}
    gate = asyncio.Lock()

    async def listing(ctx, params):
        return types.ListToolsResult(tools=tools)

    async def calling(ctx, params):
        name = params.name[3:] if params.name in valid else ""
        async with gate:
            result = await asyncio.to_thread(dispatch, name, params.arguments or {})
        return types.CallToolResult(
            content=[types.TextContent(type="text", text=canonical(result))],
            structured_content=result,
            is_error=not result["ok"],
        )

    return Server(
        "agent-xuexitong",
        version=__version__,
        instructions=POLICY,
        on_list_tools=listing,
        on_call_tool=calling,
    )


async def serve():
    logging.getLogger("mcp").setLevel(logging.ERROR)
    server = create_server()
    async with stdio_server() as (reader, writer):
        await server.run(reader, writer, server.create_initialization_options())


def main():
    asyncio.run(serve())


if __name__ == "__main__":
    main()
