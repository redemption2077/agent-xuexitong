"""One explicit, stoppable foreground study window. No fabricated progress events."""

from __future__ import annotations

import re
import secrets
import subprocess
import sys
import time
from contextlib import contextmanager

from . import auth
from .actions import executor, prepare
from .browser import ensure_browser, verify_window, window
from .chapters import cards_url, load_tasks, select_task
from .client import Client, course_key
from .common import Problem, fingerprint, get_json, home, private_dir, put_json, require, save_private
from .registry import command

SUPPORTED = {"video", "audio", "book", "document"}
LIVE = {"starting", "opening", "playing", "reading", "waiting_user", "checking"}
TIME_LIMIT = 4 * 60 * 60


def job_file(key):
    require(re.fullmatch("[a-f0-9]{24}", key), "BAD_JOB", "窗口编号无效。")
    return private_dir(home() / "windows") / (key + ".json")


def state_of(task):
    return {k: task.get(k) for k in ("job_id", "kind", "name", "duration", "requires_person")}


def selected(client, c, chapter_id, job_id):
    rows = load_tasks(client, c, chapter_id)
    tasks = [select_task(rows, job_id)] if job_id else [r for r in rows if r["state"] == "pending"]
    require(
        tasks and all(t["job_id"] and t["state"] == "pending" for t in tasks),
        "NOT_PENDING",
        "没有可唯一确认的待学习任务。",
    )
    output = []
    for task in tasks:
        if task["kind"] not in SUPPORTED:
            break
        output.append(state_of(task))
    require(output, "INTERACTION_REQUIRED", "本节第一个任务需要互动，请查询 tasks 或 quiz。")
    require(len({r["job_id"] for r in output}) == len(output), "AMBIGUOUS", "任务编号重复。")
    return output


@command(access="preview")
def prepare_study(client, course: str, chapter_id: str, job_id: str = ""):
    """在独立可见窗口学习。可选单个任务，否则按顺序播放至下一测验。保持原速，遇弹题请本人在窗口处理。"""
    ensure_browser()
    c = client.course(course)
    seq = selected(client, c, chapter_id, job_id)
    body = {"course": course_key(c), "chapter": chapter_id, "job": job_id, "sequence": seq}
    label = f"打开学习窗口 · {c['name']} [{course_key(c)}] · 章节 {chapter_id} · {len(seq)} 项"
    return prepare(client, "study", ["study", course_key(c), chapter_id], label, body, seq)


def update(key, **changes):
    path = job_file(key)
    current = get_json(path) or {}
    put_json(path, {**current, **changes, "updated": time.time()})


@contextmanager
def launch_lock():
    path = home() / "launch.lock"
    try:
        path.mkdir(mode=0o700)
    except FileExistsError:
        raise Problem("BUSY", "另一个窗口正在启动。") from None
    try:
        yield
    finally:
        path.rmdir()


def mine(client, key):
    data = get_json(job_file(key))
    require(data and data["scope"] == client.scope, "NO_WINDOW", "未找到本次登录的窗口。")
    if data["status"] in LIVE and time.time() - data["updated"] > 150:
        data["status"] = "interrupted"
    return data


def start_window(client, mode, body):
    ensure_browser()
    with launch_lock():
        for path in (home() / "windows").glob("*.json"):
            data = get_json(path)
            if (
                data
                and data.get("scope") == client.scope
                and mine(client, path.stem)["status"] in LIVE
            ):
                raise Problem("BUSY", "已有本人窗口在运行，请先关闭或停止它。", window_id=path.stem)
        key = secrets.token_hex(12)
        update(key, scope=client.scope, mode=mode, status="starting", body=body, verified=[])
        client.begin_write()
        try:
            proc = subprocess.Popen(
                [sys.executable, "-I", "-B", "-m", "agent_xuexitong.study", key],
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
                close_fds=True,
            )
        except OSError:
            update(key, status="failed", reason="无法启动浏览器进程。")
            raise
    for _ in range(80):
        data = mine(client, key)
        if data["status"] not in ("starting", "opening"):
            break
        if proc.poll() is not None:
            update(key, status="failed", reason="请确认已安装项目和浏览器组件。")
            break
        time.sleep(0.2)
    status = mine(client, key)["status"]
    return {
        "state": "rejected"
        if status == "failed"
        else "opened"
        if status in ("playing", "reading", "waiting_user")
        else "accepted",
        "window_id": key,
        "status": status,
        "message": "仅报告窗口状态。用 window_status 查询平台记录。",
    }


@executor("study")
def start_study(client, body):
    current = selected(client, client.course(body["course"]), body["chapter"], body["job"])
    require(fingerprint(current) == fingerprint(body["sequence"]), "STALE", "章节内容已改变。")
    return start_window(client, "study", body)


@command(online=False)
def window_status(client, window_id: str):
    """查询独立窗口状态及每项平台确认结果。只有 verified 列表表示已完成。"""
    current = mine(client, window_id)
    return {k: v for k, v in current.items() if k not in {"scope", "body"}}


@command(online=False, access="local")
def stop_window(client, window_id: str):
    """向本人指定窗口发送关闭请求。不会将未完成任务标成已完成。"""
    state = mine(client, window_id)
    if state["status"] not in LIVE:
        return {"status": state["status"]}
    save_private(job_file(window_id).with_suffix(".stop"), b"stop")
    return {"status": "stop_requested"}


class CloseWindow(Exception):
    pass


def wait_frame(page, task):
    """Only the frame that declares the exact job is eligible. Never click by approximate title."""
    page.wait_for_selector("iframe", state="attached", timeout=20000)
    target = None
    for iframe in page.query_selector_all("iframe"):
        value = iframe.evaluate("""el => {
          let data = {};
          try {data = JSON.parse(el.getAttribute('data')||'{}')} catch {}
          return String(data.jobid || data._jobid || el.getAttribute('jobid') || '');
        }""")
        if value == task["job_id"]:
            require(target is None, "AMBIGUOUS", "页面中任务编号重复。")
            target = iframe
    if target is None:
        raise Problem("FRAME_MISSING", "未找到目标资源，请用官方页面完成。")
    target.scroll_into_view_if_needed()
    frame = target.content_frame()
    if frame and frame.url in ("", "about:blank"):
        target.click()
        page.wait_for_timeout(1000)
        frame = target.content_frame()
    require(frame, "FRAME_MISSING", "未能加载对应播放器。")
    return frame


def runner(client, key, body, page, check):
    c = client.course(body["course"])
    chapter = body["chapter"]
    verified = []
    for task in body["sequence"]:
        check()
        update(key, status="opening", current=task, progress=None)
        row = select_task(load_tasks(client, c, chapter, check=False), task["job_id"])
        require(state_of(row) == task and row["state"] == "pending", "STALE", "任务内容或状态已变化。")
        page.goto(cards_url(c, chapter), wait_until="domcontentloaded", timeout=40000)
        frame = wait_frame(page, task)
        media = task["kind"] in ("video", "audio")
        if media:
            player = frame.locator("video,audio").first
            player.wait_for(state="attached", timeout=25000)
            if player.evaluate("v=>v.paused"):
                button = frame.locator(".vjs-big-play-button:visible, .vjs-play-control:visible").first
                if button.count():
                    button.click(timeout=5000)
                elif player.is_visible():
                    player.click(timeout=5000)
        next_check = time.monotonic() + 12
        while True:
            check()
            status = "reading"
            progress = {}
            if media and not frame.is_detached():
                progress = player.evaluate(
                    """v=>({seconds: Math.floor(v.currentTime), duration: Number.isFinite(v.duration) ? Math.ceil(v.duration) : null, ended:v.ended, paused:v.paused})"""
                )
                checkpoint = frame.locator(".ans-videoquiz:visible").count()
                status = (
                    "checking"
                    if progress["ended"]
                    else "waiting_user"
                    if checkpoint or progress["paused"]
                    else "playing"
                )
            update(key, status=status, progress=progress)
            if time.monotonic() >= next_check:
                row = select_task(load_tasks(client, c, chapter, check=False), task["job_id"])
                if row["state"] == "passed" or (
                    row["state"] == "unknown"
                    and row["_item"].get("job") is not True
                    and "isPassed" not in row["_item"]
                    and row["kind"] == task["kind"]
                    and row["name"] == task["name"]
                ):
                    # The same previously pending job lost its required flag. A removed row is never enough.
                    if row["state"] != "passed":
                        update(
                            key,
                            status="needs_review",
                            reason="任务不再标记为待做，但平台未明确确认通过。",
                        )
                        return
                    if media and not progress.get("ended"):
                        next_check = time.monotonic() + 15
                        continue
                    verified.append(task["job_id"])
                    update(key, verified=verified)
                    break
                if progress.get("ended"):
                    update(key, status="needs_review", reason="播放结束，尚未收到平台完成记录。")
                    return
                next_check = time.monotonic() + 30
            page.wait_for_timeout(1500)
    update(key, status="finished", current=None, progress=None)


def worker(key):
    client = Client()
    since = time.monotonic()
    try:
        data = mine(client, key)
        require(data["status"] == "starting", "NO_WINDOW", "不是新窗口。")
        update(key, status="opening")
        client.verify()
        with window(client, visible=True) as page:

            def check():
                if (
                    job_file(key).with_suffix(".stop").exists()
                    or page.is_closed()
                    or time.monotonic() - since > TIME_LIMIT
                    or auth.session_state()["generation"] != client.generation
                ):
                    raise CloseWindow()

            verify_window(page, client.who["uid"])
            if data["mode"] == "study":
                runner(client, key, data["body"], page, check)
            else:
                from .interaction import interactive

                interactive(client, key, data, page, check)
    except CloseWindow:
        update(key, status="stopped")
    except Exception as err:
        update(
            key,
            status="failed",
            reason=err.message if isinstance(err, Problem) else "窗口已关闭或页面未能确认。",
        )
    finally:
        client.close()
        job_file(key).with_suffix(".stop").unlink(missing_ok=True)


if __name__ == "__main__":
    worker(sys.argv[1])
