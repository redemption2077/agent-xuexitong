"""Student check-in for one selected, live classroom activity.

No stored campus location, generated proof of presence, unattended attempts,
or retry loop. Activities requiring a device check stay in the official UI.
"""

from __future__ import annotations

import re
from urllib.parse import parse_qs, urlsplit

from .actions import executor, prepare
from .client import course_key
from .common import Problem, digits, fingerprint, require
from .forms import receipt
from .network import MOBILE, safe_url
from .registry import command

MODES = {"0": "normal", "2": "qr", "3": "gesture", "4": "location", "5": "code"}


def active(client, c, activity_id, *, before=True):
    rows = [r for r in client.fetch_activities(c) if r["id"] == digits(activity_id)]
    require(len(rows) == 1, "ACTIVITY_MISSING", "未找到该课程的指定活动。")
    row = rows[0]
    if before:
        require(row["status_code"] == 1, "CLOSED", "此活动未开始或已结束。")
        require(row["participated"] is False, "ALREADY_OR_UNKNOWN", "已参与或无法确定本人参与状态。")
    return row


def sign_details(client, c, activity_id):
    row = active(client, c, activity_id)
    require(row["type_id"] == 2 and row["subtype"] in MODES, "NOT_SIGN", "不是可识别的课堂签到。")
    info = client.get(
        MOBILE + "/v2/apis/active/getPPTActiveInfo", params={"activeId": activity_id}
    ).json()
    data = info.get("data") or {}
    require(isinstance(data, dict) and data, "NO_DETAIL", "无法确认签到类型，请在官方客户端查看。")
    for key, expected in (
        ("activeId", activity_id),
        ("courseId", c["courseid"]),
        ("classId", c["clazzid"]),
        ("otherId", row["subtype"]),
    ):
        if key in data:
            require(str(data[key]) == expected, "ACTIVITY_CHANGED", "活动信息已变化，请刷新。")
    mode = MODES[row["subtype"]]
    if mode == "normal":
        photo = str(data.get("ifphoto", data.get("ifPhoto", ""))).lower()
        require(photo in ("1", "0", "true", "false"), "NO_DETAIL", "无法核实是否要求拍照。")
        if photo in ("1", "true"):
            mode = "photo"
    checks = [
        k
        for k in (
            "ifFace",
            "ifface",
            "isFace",
            "ifLocation",
            "locationCheck",
            "isLocation",
            "needLocation",
            "needFace",
            "ifBluetooth",
            "needVerify",
            "ifSignLimit",
            "isScanSign",
        )
        if str(data.get(k, 0)).lower() in ("1", "true")
    ]
    restricted = bool(
        checks or mode == "location" or data.get("locationRange") not in (None, "", 0, "0", -1, "-1")
    )
    return {
        "course": course_key(c),
        "id": activity_id,
        "title": row["title"],
        "mode": mode,
        "starts": row["start_time"],
        "ends": row["end_time"],
        "requires_device": restricted,
    }


@command
def checkin_info(client, course: str, activity_id: str):
    """查看指定签到的当前类型和现场要求，不发出签到请求。"""
    return sign_details(client, client.course(course), activity_id)


def qr_value(url, activity_id):
    safe_url(url, hosts={"mobilelearn.chaoxing.com", "passport2.chaoxing.com"})
    parsed = urlsplit(url)
    data = parse_qs(parsed.query)
    ids = [x for k in ("activeId", "activePrimaryId", "id", "aid") for x in data.get(k, [])]
    tokens = data.get("enc", [])
    require(
        ids
        and set(ids) == {activity_id}
        and len(tokens) == 1
        and re.fullmatch(r"[a-zA-Z0-9_.=-]{6,256}", tokens[0]),
        "QR_MISMATCH",
        "请提供当前活动的完整现场二维码链接，无法确认的二维码请用官方 App。",
    )
    return tokens[0]


def own_photo(client, photo_id, folder):
    rows = client.fetch_pan_files(digits(folder) if folder else "")["items"]
    photos = [
        r
        for r in rows
        if r["id"] == digits(photo_id)
        and r["kind"] == "file"
        and r["name"].lower().endswith((".jpg", ".jpeg", ".png"))
    ]
    require(len(photos) == 1, "PHOTO_MISSING", "本人云盘中找不到这张照片。")
    row = photos[0]
    require(row.get("object_id"), "OFFICIAL_REQUIRED", "云盘未提供可验证的照片引用，请在学习通拍照。")
    return row


@command(access="preview")
def prepare_checkin(
    client,
    course: str,
    activity_id: str,
    code: str = "",
    qr_link: str = "",
    photo_id: str = "",
    folder: str = "",
):
    """预览本人的单次现场签到。仅用老师给出的码、手势、当前二维码或本人现场照片。设备核验交官方端。"""
    c = client.course(course)
    info = sign_details(client, c, activity_id)
    require(
        not info["requires_device"], "OFFICIAL_REQUIRED", "请在官方客户端完成定位、设备或身份验证。"
    )
    mode = info["mode"]
    values = {}
    visible = info.copy()
    if mode in ("gesture", "code"):
        require(
            re.fullmatch(r"[a-zA-Z0-9]{1,20}", code) and not qr_link and not photo_id,
            "INPUT_REQUIRED",
            "请输入课堂现场提供的签到码或手势序列。",
        )
        values["code"] = code
    elif mode == "qr":
        require(
            qr_link and not code and not photo_id, "INPUT_REQUIRED", "请提供本次活动现场二维码链接。"
        )
        values["qr"] = qr_value(qr_link, activity_id)
    elif mode == "photo":
        require(photo_id and not code and not qr_link, "INPUT_REQUIRED", "请指定本人当前现场照片。")
        image = own_photo(client, photo_id, folder)
        visible["photo"] = image["name"]
        values.update({"photo": photo_id, "folder": folder, "photo_digest": fingerprint(image)})
    else:
        require(
            mode == "normal" and not any((qr_link, photo_id, code)),
            "INVALID_INPUT",
            "签到类型与输入不符。",
        )
    label = f"现场签到 · {c['name']} [{course_key(c)}] · {info['title']} [{activity_id}]"
    return prepare(
        client,
        "checkin",
        ["checkin", course_key(c), activity_id],
        label,
        {"details": info, "values": values},
        visible,
        ttl=20 if mode == "qr" else 90,
    )


@executor("checkin")
def commit_checkin(client, body):
    info = body["details"]
    c = client.course(info["course"])
    aid = info["id"]
    require(sign_details(client, c, aid) == info, "ACTIVITY_CHANGED", "签到活动或现场要求变化。")
    values = body["values"]
    who = client.who
    require(who.get("name"), "ACCOUNT_UNVERIFIED", "无法确认账号姓名。")
    data = {"activeId": aid, "uid": who["uid"], "fid": who["fid"], "name": who["name"], "appType": 15}
    if "code" in values:
        data["signCode"] = values["code"]
    if "qr" in values:
        data["enc"] = values["qr"]
    if "photo" in values:
        image = own_photo(client, values["photo"], values["folder"])
        require(fingerprint(image) == values["photo_digest"], "STALE", "照片已变化。")
        data["objectId"] = image["object_id"]
    pre = client.get(
        MOBILE + "/newsign/preSign",
        params={
            "courseId": c["courseid"],
            "classId": c["clazzid"],
            "activePrimaryId": aid,
            "activeId": aid,
            "uid": who["uid"],
            "general": 1,
            "appType": 15,
            "ut": "s",
        },
    )
    require(
        not re.search(r"请.{0,5}(开启定位|完成验证|进行人脸识别|打开学习通)|签到已结束", pre.text),
        "OFFICIAL_REQUIRED",
        "请在现场通过官方客户端完成要求。",
    )
    client.begin_write()
    try:
        result = receipt(
            client.get(
                MOBILE + "/pptSign/stuSignajax", params=data, write=True, headers={"Referer": pre.url}
            )
        )
    except Problem as exc:
        if exc.code == "VERIFICATION":
            raise
        result = "uncertain"
    after = active(client, c, aid, before=False)
    seen = after["participated"] is True and after["type_id"] == 2
    return {
        "state": "verified" if seen else "rejected" if result == "rejected" else "uncertain",
        "verified": seen,
        "response": result,
        "message": "平台已记录本人参与。" if seen else "暂未核实签到，请在学习通查看本人记录。",
    }
