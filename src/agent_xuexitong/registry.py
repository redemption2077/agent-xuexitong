"""A single typed command surface for both front ends."""

from __future__ import annotations

import inspect
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any, get_type_hints

import requests
from pydantic import BaseModel, ConfigDict, ValidationError, create_model

from .client import Client
from .common import Problem, canonical, public, require


@dataclass(frozen=True)
class Command:
    name: str
    fn: Callable
    model: type[BaseModel]
    description: str
    access: str
    online: bool
    authenticated: bool


commands: dict[str, Command] = {}


def command(fn=None, *, access="read", online=True):
    """A leading 'client' parameter opts into account checking for each call."""

    def register(func):
        params = inspect.signature(func).parameters
        hints = get_type_hints(func)
        fields: dict[str, Any] = {
            k: (hints[k], ... if v.default is inspect.Parameter.empty else v.default)
            for k, v in params.items()
            if k != "client"
        }
        model = create_model(
            func.__name__ + "Input",
            __config__=ConfigDict(extra="forbid", strict=True, allow_inf_nan=False),
            **fields,
        )
        name = func.__name__
        if name in commands or not func.__doc__:
            raise ValueError(name)
        commands[name] = Command(
            name, func, model, inspect.getdoc(func) or name, access, online, "client" in params
        )
        return func

    return register(fn) if fn else register


def dispatch(name: str, data: dict, *, factory=None):
    client = None
    try:
        require(name in commands, "UNKNOWN", "未知指令。")
        cmd = commands[name]
        require(len(canonical(data).encode()) <= 1024**2, "INPUT_LIMIT", "请求过大。")
        parsed = cmd.model.model_validate(data)
        kwargs = parsed.model_dump()
        if cmd.authenticated:
            client = (factory or Client)()
            if cmd.online:
                client.verify()
            kwargs["client"] = client
        result = cmd.fn(**kwargs)
        output = public(result)
        if isinstance(output, dict) and output.get("state") in ("rejected", "uncertain", "stale"):
            return {
                "ok": False,
                "data": output,
                "error": {
                    "code": output["state"].upper(),
                    "message": output.get(
                        "message", "未核实操作结果，请在官方客户端检查，勿重复操作。"
                    ),
                },
            }
        return {"ok": True, "data": output}
    except ValidationError as err:
        return Problem(
            "INVALID_INPUT",
            "请检查参数。",
            fields=[
                {"field": ".".join(map(str, e["loc"])), "reason": e["type"]}
                for e in err.errors(include_input=False, include_context=False)[:12]
            ],
        ).result()
    except Problem as err:
        return public(err.result())
    except (requests.RequestException, TimeoutError):
        return Problem("NETWORK", "网络请求失败，未自动重试。").result()
    except OSError:
        return Problem("IO_ERROR", "无法读写本地文件或启动进程，请检查路径、权限和依赖。").result()
    except (ValueError, TypeError, KeyError, IndexError, RuntimeError):
        return Problem(
            "UNEXPECTED_RESPONSE", "未能核实页面结构或响应。请核对登录、权限和课程状态。"
        ).result()
    except Exception:
        # In particular, browser exceptions can contain signed URLs or page bodies.
        return Problem("INTERNAL", "操作失败，已隐藏响应与凭据。请检查 doctor 和操作记录。").result()
    finally:
        if client is not None:
            client.close()


def load_commands():
    from importlib import import_module

    for name in (
        "reads",
        "files",
        "actions",
        "work",
        "chapters",
        "attendance",
        "study",
        "messages",
        "interaction",
        "overview",
    ):
        import_module("." + name, __package__)
    return commands
