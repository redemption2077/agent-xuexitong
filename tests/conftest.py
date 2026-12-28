"""No platform traffic in the test suite."""

import socket
from types import SimpleNamespace

import pytest


@pytest.fixture(autouse=True)
def isolated(tmp_path, monkeypatch):
    monkeypatch.setenv("AXXT_HOME", str(tmp_path / "private"))
    monkeypatch.setenv("AXXT_DOWNLOADS", str(tmp_path / "downloads"))

    def no_network(*args, **kwargs):
        pytest.fail("unexpected network request")

    monkeypatch.setattr(socket.socket, "connect", no_network)
    monkeypatch.setattr(socket, "getaddrinfo", no_network)


@pytest.fixture
def student():
    return SimpleNamespace(
        owner="example", scope="generation-a", who={"name": "演示用户", "uid": "1", "fid": "2"}
    )
