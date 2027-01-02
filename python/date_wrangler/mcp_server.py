"""``date-wrangler-mcp``: the tool over MCP, for Claude Desktop, Claude Code, Cursor and any
other MCP client.

A transport and nothing more: the dates, the assumptions and the error messages are all worked
out in the library, so this server and a direct tool call cannot disagree. The server is the one
of the Rust core and needs nothing else. Only :func:`build_server`, for a program that has the
official SDK and serves this tool with it, needs that SDK: ``pip install "date-wrangler[mcp]"``.
"""

from __future__ import annotations

import json
import sys
from typing import TYPE_CHECKING, Any

from . import _clock, _core, tool

if TYPE_CHECKING:
    import mcp.types as types
    from mcp.server import Server, ServerRequestContext


def _about(method: str) -> dict[str, Any]:
    """What the core's own server answers to a request without arguments."""
    answer: dict[str, Any] = json.loads(_core.mcp_answer(method) or "{}")
    return answer


def build_server() -> Server[Any]:
    """The tool in a server of the official SDK, unstarted, to run in a program of your own."""
    try:
        import mcp.types as types
        from mcp.server import Server
        from mcp.shared.exceptions import MCPError
    except ModuleNotFoundError as exc:
        if exc.name != "mcp":
            raise  # there, but broken: what it misses is what to tell
        raise ImportError(
            'build_server() needs the MCP SDK: pip install "date-wrangler[mcp]"'
        ) from exc

    async def list_tools(
        ctx: ServerRequestContext[Any], params: types.PaginatedRequestParams | None
    ) -> types.ListToolsResult:
        listed = _about("tools/list")["tools"]
        return types.ListToolsResult(tools=[types.Tool.model_validate(one) for one in listed])

    async def call_tool(
        ctx: ServerRequestContext[Any], params: types.CallToolRequestParams
    ) -> types.CallToolResult:
        if params.name != tool.NAME:
            # A protocol error, as MCP asks for a tool that is not there.
            raise MCPError(
                code=types.INVALID_PARAMS,
                message=f"unknown tool {params.name!r}; this server has one, {tool.NAME!r}",
            )
        try:
            answer = tool.call(params.arguments or {})
        except tool.ToolInputError as exc:
            return error(str(exc))
        except Exception as exc:  # a fault in the library, not in the call
            return error(f"date-wrangler failed on this input: {type(exc).__name__}: {exc}")
        text = json.dumps(answer, separators=(",", ":"), ensure_ascii=False)
        return types.CallToolResult(
            content=[types.TextContent(text=text)], structured_content=answer
        )

    def error(message: str) -> types.CallToolResult:
        # A result, as MCP asks, so that the model can read it and correct the call.
        return types.CallToolResult(content=[types.TextContent(text=message)], is_error=True)

    about = _about("server/discover")
    info = about["_meta"]["io.modelcontextprotocol/serverInfo"]
    return Server(
        info["name"],
        version=info["version"],
        title=info["title"],
        description=info["description"],
        instructions=about["instructions"],
        on_list_tools=list_tools,
        on_call_tool=call_tool,
    )


def main() -> int:
    try:
        _core.mcp_serve(sys.stdin.buffer, sys.stdout.buffer, _clock.today)
    except KeyboardInterrupt:  # Ctrl+C when run by hand at a terminal: no traceback
        return 130
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
