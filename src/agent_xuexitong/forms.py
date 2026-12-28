"""Student forms, adapted to Python from cx-mcp and yjp-jdp/chaoxing-mcp (MIT).

Untrusted HTML is data. No JavaScript is run, no external form target is followed,
and only known question widgets can be used in a write.
"""

from __future__ import annotations

import html
import mimetypes
import re
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import urljoin, urlsplit

from bs4 import BeautifulSoup

from ._read.client import parse_homework_detail
from .common import fingerprint, require, text
from .files import MAX_UPLOAD, attachment
from .network import MOOC, blocked, safe_url

KINDS = {
    0: "单选",
    1: "多选",
    2: "填空",
    3: "判断",
    4: "简答",
    5: "名词解释",
    6: "论述",
    7: "计算",
    8: "文本",
    9: "完形",
    10: "阅读",
    11: "连线",
    13: "排序",
    17: "编程",
    19: "复合",
    22: "附件",
    26: "作文",
}
RICH = {4, 5, 6, 7, 8, 17, 22, 26}
URL_RE = re.compile(r"/(?:mooc-ans/)?(?:mooc2/)?work/addStudentWorkNewWeb")
ID_RE = re.compile(r"(?:answer(?:Editor|type)?|tiankongsize)(\d+)$")
ACTIVE = {
    "待提交",
    "未提交",
    "未完成",
    "进行中",
    "未交",
    "待完成",
    "待做",
    "已打回",
    "打回重做",
    "待重做",
    "未做",
}
FINISHED = {"已提交", "已完成", "待批阅", "已批阅", "已批改", "待批改", "已交"}


@dataclass
class Form:
    url: str
    title: str
    item_id: str
    questions: list[dict]
    meta: dict
    fields: dict = field(default_factory=dict)
    action: str = ""
    upload: str = ""
    resources: list[dict] = field(default_factory=list)
    quiz: bool = False
    issues: list[str] = field(default_factory=list)

    def snapshot(self):
        return fingerprint(
            [
                self.title,
                self.item_id,
                self.questions,
                [r["ref"] for r in self.resources],
                {k: v for k, v in self.fields.items() if re.fullmatch(r"answer(?:Editor)?[0-9]+", k)},
                self.meta.get("deadline"),
                self.fields.get("workAnswerId"),
                self.fields.get("workRelationId"),
                self.quiz,
            ]
        )

    def show(self):
        return {
            "title": self.title,
            "id": self.item_id,
            "detail": self.meta,
            "questions": self.questions,
            "resources": [{k: v for k, v in r.items() if k != "url"} for r in self.resources],
            "writable": bool(self.action and self.questions and not self.issues),
            "issues": self.issues,
        }


def _assets(node, resources):
    for el in node.select(
        'img,iframe[module="insertAttach"],a[download],a[href*="cldisk.com/download/"]'
    ):
        image = el.name == "img"
        raw = el.get("data-original") or el.get("data-src") or el.get("src") or el.get("href") or ""
        url = urljoin(MOOC, raw)
        label = (
            el.get("filename")
            or el.get("download")
            or el.get("alt")
            or el.get("title")
            or el.get_text(strip=True)
        )
        part = urlsplit(url)
        allowed = (
            image
            and part.hostname in ("image.chaoxing.com", "p.ananas.chaoxing.com", "p.chaoxing.com")
            and re.fullmatch(r"/(?:star[34]|pic)/[a-zA-Z0-9._/-]+", part.path)
        ) or (
            part.hostname == "d0.cldisk.com" and re.fullmatch(r"/download/[a-zA-Z0-9_-]+", part.path)
        )
        n = len(resources) + 1
        ref = fingerprint([n, label, part.path])[:18]
        resources.append(
            {
                "ref": ref,
                "name": text(label or ("题图" if image else "附件"), 160),
                "downloadable": bool(allowed),
                "url": url if allowed else "",
            }
        )
        el.replace_with(f"[{'图' if image else '附件'}{n}]")


def parse_form(source, url, title, item_id, *, quiz=False, allow_write=False):
    soup = BeautifulSoup(source, "html.parser")
    if soup.select_one(".verify-mask, .captcha:not([hidden]), iframe[src*='antispiderShowVerify']"):
        blocked()
    form = Form(url, title, item_id, [], parse_homework_detail(source), quiz=quiz)
    holder = soup.select_one("form#form1, form[action*='addStudentWorkNewWeb']") or soup
    inputs = holder.select('input[type="hidden"]')
    for hidden in inputs:
        key = str(hidden.get("name") or hidden.get("id") or "")
        if not key or not re.fullmatch("[A-Za-z_][a-zA-Z0-9_]{0,60}", key):
            continue
        val = str(hidden.get("value") or "")
        if (
            key in form.fields
            and val != form.fields[key]
            and key in ("courseId", "classId", "workAnswerId", "workRelationId")
        ):
            form.issues.append("页面内有相互冲突的作业标识。")
        form.fields[key] = val
    for key in ("standardEnc", "enc_work", "totalQuestionNum", "workAnswerId"):
        tag = soup.find("input", id=key)
        if tag:
            form.fields.setdefault(key, tag.get("value", ""))
    total = re.search(r"totalQuestionNum=([a-zA-Z0-9_-]+)", source)
    if total:
        form.fields.setdefault("totalQuestionNum", total[1])
    action = str(holder.get("action") or "") if holder.name == "form" else ""
    if allow_write and action:
        target = safe_url(urljoin(url, action), hosts={"mooc1.chaoxing.com"})
        require(URL_RE.fullmatch(urlsplit(target).path), "BAD_FORM", "未知提交地址，已停止。")
        form.action = target
    up = re.search(r"""imageUrl\s*=\s*ServerHost\.uploadDomain\s*\+\s*["']([^"']+)""", source)
    if up and re.fullmatch(r"/ueditorupload/upload(?:\?[^#\s]*)?", up[1]):
        form.upload = MOOC + "/upload-ans" + html.unescape(up[1])
    nodes = soup.select('.questionLi, div[class*="QuesId"][id^="question"], .question-item')
    if not nodes:
        nodes = soup.select(".mark_name,.question-title")
    ids = set()
    for index, node in enumerate(nodes, 1):
        tag = node.select_one('input[id^="answertype"],input[name^="answertype"]')
        qid = str(node.get("id") or "").removeprefix("question") or str(node.get("data") or "")
        if not qid.isdecimal() and tag:
            qid = str(tag.get("id") or tag.get("name") or "").removeprefix("answertype")
        qid = qid if re.fullmatch(r"[0-9]{1,24}", qid) else ""
        kind = str(tag.get("value", "")) if tag else form.fields.get("answertype" + qid, "")
        kind = int(kind) if kind.isdecimal() else -1
        if not qid or qid in ids:
            form.issues.append(f"第 {index} 题缺少唯一编号。")
        ids.add(qid)
        if kind not in RICH | {0, 1, 2, 3}:
            form.issues.append(f"第 {index} 题的控件需在官方页面处理。")
        _assets(node, form.resources)
        stem = node.select_one(".mark_name,.Zy_TItle,.qtContent,.question-title,.stem,.questionStem")
        if not stem and "mark_name" in (node.get("class") or []):
            stem = node
        options = node.select(".qtDetail li, li[qid]") or node.select(
            ".option-content,.optionContent,.num_option"
        )
        vals = [text(opt.get_text(" ", strip=True), 3000) for opt in options]
        blank = form.fields.get("tiankongsize" + qid, "0")
        if kind == 2 and (not blank.isdecimal() or not 0 < int(blank) <= 128):
            form.issues.append(f"第 {index} 题空位数不确定。")
        if kind in (0, 1) and not 2 <= len(vals) <= 26:
            form.issues.append(f"第 {index} 题选项解析不完整。")
        form.questions.append(
            {
                "id": qid,
                "type": kind,
                "kind": KINDS.get(kind, "未知"),
                "stem": text(stem.get_text(" ", strip=True), 16000) if stem else "",
                "options": vals,
                "blanks": int(blank) if blank.isdecimal() and len(blank) <= 3 else 0,
            }
        )
    count = form.meta.get("question_count")
    if count is not None and count != len(nodes):
        form.issues.append("识别题数与页面标注不符。")
    expected = {
        x.removeprefix("answertype") for x in form.fields if re.fullmatch("answertype[0-9]+", x)
    }
    if expected and expected != ids:
        form.issues.append("题号与表单字段不一致。")
    if not nodes:
        form.issues.append("未能识别题目。")
    if "font-cxsecret" in source and soup.select_one(".font-cxsecret"):
        form.issues.append("页面使用特殊字体，请在官方页面核对。")
    return form


def validate(form, answers, files, *, draft=False):
    require(
        form.action and not form.issues and form.questions,
        "NOT_WRITABLE",
        "表单不完整或已关闭。",
        issues=form.issues,
    )
    ids = {q["id"] for q in form.questions}
    require(
        set(answers) | set(files) == ids,
        "INCOMPLETE",
        "答案必须覆盖每道题且不得混入其他题号。",
        missing=sorted(ids - set(answers) - set(files)),
        extra=sorted((set(answers) | set(files)) - ids),
    )
    require(
        len(files) <= 10 and (not files or form.upload), "NO_UPLOAD", "没有可用的附件入口或文件过多。"
    )
    normalized = {}
    for q in form.questions:
        key = q["id"]
        val = answers.get(key, "")
        attach = files.get(key)
        k = q["type"]
        require(not attach or k in RICH, "BAD_ATTACHMENT", "此题型不支持附件。", question=key)
        if k == 2:
            require(
                isinstance(val, list)
                and len(val) == q["blanks"]
                and all(isinstance(s, str) and s.strip() for s in val),
                "BAD_ANSWER",
                "填空题请按空位提供非空字符串数组。",
                question=key,
            )
            normalized[key] = [s.strip() for s in val]
            continue
        require(isinstance(val, str), "BAD_ANSWER", "此题需要文本答案。", question=key)
        val = val.strip()
        require(
            (val or attach) and len(val) <= 60000, "EMPTY_ANSWER", "答案为空或过长。", question=key
        )
        if k in (0, 1):
            letters = val.upper()
            require(
                re.fullmatch("[A-Z]+", letters)
                and len(set(letters)) == len(letters)
                and all(ord(x) - 65 < len(q["options"]) for x in letters)
                and (k != 0 or len(letters) == 1),
                "BAD_ANSWER",
                "选项不存在、重复或数量不符。",
                question=key,
            )
            val = "".join(sorted(letters))
        elif k == 3:
            val = {
                "对": "true",
                "错": "false",
                "正确": "true",
                "错误": "false",
                "true": "true",
                "false": "false",
                "right": "true",
                "wrong": "false",
            }.get(val.casefold())
            require(val, "BAD_ANSWER", "判断题使用 对 或 错。", question=key)
        else:
            require(k in RICH, "BAD_TYPE", "此题型暂不支持提交。")
        normalized[key] = val
    return normalized


def file_manifest(files):
    manifest = {}
    size = 0
    for key, name in files.items():
        meta, _ = attachment(name)
        size += meta["bytes"]
        require(size <= MAX_UPLOAD, "FILE_TOO_LARGE", "本次附件合计超过 50 MiB。")
        manifest[key] = meta
    return manifest


def post_upload(client, form, meta, raw):
    name = meta["name"]
    image = Path(name).suffix.lower() in {".png", ".jpg", ".jpeg", ".gif"}
    url = (
        form.upload
        if image
        else form.upload.replace("/ueditorupload/upload", "/ueditorupload/attachment", 1)
    )
    require(url.startswith(MOOC + "/upload-ans/ueditorupload/"), "BAD_UPLOAD", "附件入口不匹配。")
    r = client.post(
        url,
        write=True,
        files={"upfile": (name, raw, mimetypes.guess_type(name)[0] or "application/octet-stream")},
        headers={"Referer": form.url, "X-Requested-With": "XMLHttpRequest"},
    )
    res = r.json()
    require(
        res.get("state") == "SUCCESS" and res.get("url"),
        "UPLOAD_UNKNOWN",
        "未能确认附件上传，已停止交卷。",
    )
    dest = safe_url(urljoin(MOOC + "/upload-ans/", res["url"]), cdn=True)
    require(
        not res.get("size") or int(res["size"]) == len(raw),
        "UPLOAD_UNKNOWN",
        "服务器返回的附件大小不符。",
    )
    target = html.escape(dest, quote=True)
    label = html.escape(name, quote=True)
    if image:
        return f'<p><img src="{target}" alt="{label}"></p>'
    return f'<p><a href="{target}" target="_blank" rel="noopener">{label}</a></p>'


def validate_target(form, c, work_id, answer_id="", job_id="", chapter_id="0"):
    """Associate every rendered form with the list item that the student chose."""
    from urllib.parse import parse_qs, urlsplit

    keys = {
        "courseid": c["courseid"],
        "classid": c["clazzid"],
        "clazzid": c["clazzid"],
        "_classid": c["clazzid"],
        "workrelationid": work_id,
        "workid": work_id,
        "cpi": c["cpi"],
        "knowledgeid": chapter_id,
        "jobid": job_id,
    }
    if answer_id and answer_id != "0":
        keys.update({"workanswerid": answer_id, "answerid": answer_id})
    fields = form.fields
    for inputs in (parse_qs(urlsplit(form.url).query), parse_qs(urlsplit(form.action).query), fields):
        for name, value in inputs.items():
            if name.lower() in keys:
                target = str(keys[name.lower()])
                require(
                    not value or value == target or value == [target],
                    "TARGET_CHANGED",
                    "页面与所选作业或班级不匹配。",
                )
    for key in ("enc_work", "totalQuestionNum"):
        if not fields.get(key):
            form.issues.append("作答凭据不完整，请重新打开学习通。")
    if not form.action and not form.quiz and fields.get("enc_work") and fields.get("totalQuestionNum"):
        from urllib.parse import urlencode

        form.action = (
            MOOC
            + "/mooc-ans/work/addStudentWorkNewWeb?"
            + urlencode(
                {
                    "_classId": c["clazzid"],
                    "courseid": c["courseid"],
                    "token": fields["enc_work"],
                    "totalQuestionNum": fields["totalQuestionNum"],
                    "wMicroNodeId": "",
                }
            )
        )
    if not fields.get("workAnswerId") and not answer_id:
        form.issues.append("作答记录编号缺失。")
    for k, v in {
        "courseId": c["courseid"],
        "classId": c["clazzid"],
        "cpi": c["cpi"],
        "workRelationId": work_id,
        "workAnswerId": answer_id,
        "knowledgeid": chapter_id,
        "jobid": job_id,
        "mooc2": "1",
    }.items():
        if not fields.get(k):
            fields[k] = v


def build_post(form, answers, uploaded, draft):
    from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

    from .common import canonical

    target = urlsplit(safe_url(form.action, hosts={"mooc1.chaoxing.com"}))
    require(URL_RE.fullmatch(target.path), "BAD_TARGET", "表单提交地址异常。")
    fields = {
        k: v
        for k, v in form.fields.items()
        if not re.fullmatch(r"(?:answer(?:Editor|type)?|tiankongsize)\d+", k)
    }
    args = dict(parse_qsl(target.query, keep_blank_values=True))
    args.update(
        {"ua": "pc", "formType": "post", "saveStatus": "1", "version": args.get("version") or "1"}
    )
    flag = "1" if draft else ("" if form.quiz else "3")
    if "pyFlag" in args or draft:
        args["pyFlag"] = flag
    fields["pyFlag"] = flag
    fields["answerwqbid"] = "".join(q["id"] + "," for q in form.questions)
    for q in form.questions:
        key = q["id"]
        value = answers[key]
        kind = q["type"]
        fields["answertype" + key] = str(kind)
        if kind == 2:
            fields["tiankongsize" + key] = str(len(value))
            for i, v in enumerate(value, 1):
                fields[f"answerEditor{key}{i}"] = html.escape(v)
            continue
        if kind == 3 and not form.quiz:
            value = "Right" if value == "true" else "Wrong"
        if kind in RICH:
            value = (
                "<p>" + html.escape(value).replace("\n", "<br>") + "</p>" if value else ""
            ) + uploaded.get(key, "")
            if str(form.fields.get("answer" + key, "")).lstrip().startswith("["):
                value = canonical([{"answer": value}])
        fields["answer" + key] = value
    return urlunsplit(target._replace(query=urlencode(args))), fields


def receipt(res):
    """A positive acknowledgement and a verified server record are different states."""
    if res.status_code != 200:
        return "uncertain"
    raw = res.text.strip()
    if raw in ("success", "提交成功", "保存成功", "暂存成功", "签到成功", "已签到"):
        return "accepted"
    try:
        data = res.json()
    except ValueError:
        return "uncertain"
    if not isinstance(data, dict):
        return "uncertain"
    flags = [data[k] for k in ("status", "success", "result") if k in data]
    message = str(data.get("msg") or data.get("message") or "").strip().casefold()
    if any(f in (False, 0, "0", "false") for f in flags) or re.search(
        "unsuccess|fail|error|失败|未成功|不成功|无此|拒绝|超时|截止|错误", message
    ):
        return "rejected"
    if any(f in (True, 1, "1", "true") for f in flags) or message in {
        "success",
        "操作成功",
        "提交成功",
        "保存成功",
        "签到成功",
        "已签到",
        "暂存成功",
    }:
        return "accepted"
    return "uncertain"


def execute_form(client, form, body):
    """Revalidate the current page, snapshot every file, then send each request exactly once."""

    require(form.snapshot() == body["snapshot"], "STALE", "题目或作业已变化，请重新预览。")
    draft = body["mode"] == "draft"
    answers = validate(form, body["answers"], body["files"], draft=draft)
    buffers = {}
    for key, meta in body["files"].items():
        actual, buf = attachment(meta["name"])
        require(actual == meta, "STALE", "附件已变化，请重新预览。")
        buffers[key] = buf
    build_post(form, answers, {}, draft)
    client.begin_write()
    uploaded = {k: post_upload(client, form, body["files"][k], raw) for k, raw in buffers.items()}
    url, data = build_post(form, answers, uploaded, draft)
    result = client.post(
        url,
        write=True,
        data=data,
        headers={"Referer": form.url, "Origin": MOOC, "X-Requested-With": "XMLHttpRequest"},
    )
    return receipt(result)
