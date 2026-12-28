# Adapted from DanMo661/xuexitong-cli 5ca08d6, MIT (c) 2026 Wu Jiale.
# See ../licenses/DanMo661.txt. Local changes documented in THIRD_PARTY.md.
"""Read-only service methods and parsers without upstream credential handling."""

from __future__ import annotations

import html as html_mod
import json
import re
import time
from datetime import date, datetime, timedelta, timezone
from datetime import time as dtime
from urllib.parse import unquote, urlsplit

COURSES_CACHE_TTL = 300.0  # 课程列表缓存 5 分钟（同一对话内反复查课名免重复拉全页）
HOMEWORK_CACHE_TTL = 120.0  # 单课作业列表缓存 2 分钟（截止看板会连查多课，重复调用免重拉）
SCHEDULE_FULL_TTL = 600.0  # 全学期课表（逐周合并）缓存 10 分钟（一次要拉 ~20 周数据）
_TZ_CN = timezone(timedelta(hours=8))  # 学习通时间戳均为北京时间

URL_ACCOUNT_MANAGE = "https://passport2.chaoxing.com/mooc/accountManage"
URL_BASE = "https://i.chaoxing.com/base"
URL_SCHEDULE = "https://kb.chaoxing.com/pc/curriculum/getMyLessons"
URL_COURSELIST = "https://mooc2-ans.chaoxing.com/mooc2-ans/visit/courselistdata"
URL_STUMIDDLE = "https://mooc1.chaoxing.com/visit/stucoursemiddle"
URL_COURSE_NOTICES = "https://mooc2-ans.chaoxing.com/mooc2-ans/mycourse/coursenotices"
URL_WRONG_PAGE = "https://mooc2-ans.chaoxing.com/mooc2-ans/wrongque/page"
URL_WRONG_DATA = "https://mooc2-ans.chaoxing.com/mooc2-ans/wrongque/data"
URL_DATALIST = "https://mooc2-ans.chaoxing.com/mooc2-ans/coursedata/stu-datalist"
URL_DOWNLOAD = "https://mooc1.chaoxing.com/coursedata/downloadData"
URL_WORKLIST = "https://mooc1.chaoxing.com/mooc2/work/list"
URL_EXAMLIST = "https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist"
URL_CHAPTER = "https://mooc2-ans.chaoxing.com/mooc2-ans/mycourse/studentcourse"
URL_NOTICELIST = "https://notice.chaoxing.com/pc/notice/getNoticeList"
URL_PAN_INDEX = "https://pan-yz.cldisk.com/pcuserpan/index"
URL_PAN_LIST = "https://pan-yz.cldisk.com/opt/listres"
URL_PAN_DOWNLOAD = "https://pan-yz.cldisk.com/download/downloadFileV2"
URL_ACTIVELIST = "https://mobilelearn.chaoxing.com/v2/apis/active/student/activelist"


def strip_tags(text: str) -> str:
    """去掉 script/style/HTML 标签并压缩空白，得到可读纯文本。"""
    text = re.sub(r"<script[\s\S]*?</script>|<style[\s\S]*?</style>", " ", text)
    text = re.sub(r"<[^>]+>", " ", text)
    return html_mod.unescape(" ".join(text.split()))


def hidden_value(page_html: str, input_id: str) -> str:
    """提取页面里 <input type="hidden" id="X" value="Y"> 的 value。"""
    esc = re.escape(str(input_id))
    m = re.search(rf'id="{esc}"[^>]*value="([^"]*)"', page_html) or re.search(
        rf'value="([^"]*)"[^>]*id="{esc}"', page_html
    )
    return m.group(1) if m else ""


def parse_courses(html: str) -> list[dict]:
    """从 courselistdata 页面 HTML 解析课程列表。

    返回 [{name, teacher, courseid, clazzid, cpi}]，按出现顺序去重。
    """
    courses, seen = [], set()
    for m in re.finditer(r"stucoursemiddle\?courseid=(\d+)&clazzid=(\d+)&cpi=(\d+)", html):
        cid, clazz, cpi = m.groups()
        if (cid, clazz, cpi) in seen:
            continue
        seen.add((cid, clazz, cpi))
        seg = html[m.end() : m.end() + 2500]
        nm = re.search(r'course-name[^>]*title="([^"]+)"', seg)
        # 老师在 <p class="line2 color3" title="姓名">（color2 是学校名，别取错）；
        # 旧版页面用 <p class="overHidden2">，留作兜底
        teacher = ""
        tp = re.search(r'<p class="line2 color3"[^>]*title="([^"]+)"', seg)
        if tp:
            teacher = tp.group(1).strip()
        else:
            for pm in re.finditer(r'<p class="overHidden2"[^>]*>([^<]{2,15})</p>', seg):
                txt = pm.group(1).strip()
                if txt and txt != (nm.group(1) if nm else ""):
                    teacher = txt
                    break
        courses.append(
            {
                "name": html_mod.unescape(nm.group(1)) if nm else "?",
                "teacher": html_mod.unescape(teacher),
                "courseid": cid,
                "clazzid": clazz,
                "cpi": cpi,
            }
        )
    return courses


def parse_materials(html: str) -> list[dict]:
    """解析资料区 datalist 页面，返回 [{type, name, data_id, enc}]。

    type 为 "afolder"（文件夹，enc 用于下钻）或文件类型名（如 doc/pdf/ppt）。
    """
    items = []
    for m in re.finditer(
        r"<dt onclick=\"toOpen\('([^']*)','([^']*)',(\d+),'([^']*)',\s*"
        r"'([^']*)','([^']*)',([^,]+),([^,]+),'([^']*)','([^']*)'",
        html,
    ):
        raw_name, dtype, dataid, fenc = m.group(1), m.group(2), m.group(3), m.group(10)
        items.append({"type": dtype, "name": unquote(raw_name), "data_id": int(dataid), "enc": fenc})
    return items


def parse_cd_filename(content_disposition: str) -> str:
    """从 Content-Disposition 还原文件名。

    学习通 CDN 的 filename* 常是"裸 UTF-8 字节"而非标准百分号编码，
    requests 按 latin-1 解码后需还原 bytes 再按 utf-8 解一次。
    """
    m = re.search(r"filename\*=(?:UTF-8|utf-8)''([^;]+)", content_disposition)
    if not m:
        m = re.search(r'filename="?([^";]+)"?', content_disposition)
    if not m:
        return ""
    raw = m.group(1).strip()
    try:
        return unquote(raw.encode("latin-1").decode("utf-8"))
    except (UnicodeEncodeError, UnicodeDecodeError):
        return unquote(raw)


def parse_homework_detail(html: str) -> dict:
    """从作业详情页（mooc-ans/mooc2/work/task）提取结构化信息。

    页面为服务端渲染 + 前端填充混合，strip 后文本形如：
    "作业详情 实验4 整体调试实验报告 题量: 1 满分: 100
     作答时间: 06-21 18:51 至 07-01 18:51 智能分析 68 分 ..."
    解析不到的字段保持 None（不同题型页面结构有差异，尽力而为不报错）。
    """
    text = strip_tags(html)
    out = {
        "title": None,
        "question_count": None,
        "full_score": None,
        "start_time": None,
        "deadline": None,
        "score": None,
    }
    # 标题夹在最后一个"作业详情"标记与"题量"之间（页面 <title> 也含"作业详情"，
    # 所以不能直接取第一个标记）
    m = re.search(r"题量[:：]", text)
    if m:
        head = text[: m.start()]
        k = head.rfind("作业详情")
        if k >= 0:
            title = head[k + 4 :].strip()
            if title:
                out["title"] = title
    m = re.search(r"题量[:：]\s*(\d+)", text)
    if m:
        out["question_count"] = int(m.group(1))
    m = re.search(r"满分[:：]\s*(\d+)", text)
    if m:
        out["full_score"] = int(m.group(1))
    m = re.search(
        r"作答时间[:：]\s*((?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2})\s*至\s*"
        r"((?:\d{4}-)?\d{1,2}-\d{1,2}\s+\d{1,2}:\d{2})",
        text,
    )
    if m:
        out["start_time"], out["deadline"] = m.group(1), m.group(2)
    m = re.search(r"智能分析\s*(\d+(?:\.\d+)?)\s*分", text) or re.search(
        r"(?:得分|总评|成绩|批阅)[:：]?\s*(\d+(?:\.\d+)?)\s*分", text
    )
    if m:
        out["score"] = m.group(1)
    return out


def expand_weeks(weeks_str: str) -> list[int]:
    """课表 weeks 字段展开为周数列表（"1,2,3" / "1-16" / "1-5,8,10-12"）。"""
    weeks: list[int] = []
    for part in str(weeks_str or "").split(","):
        part = part.strip()
        if "-" in part:
            a, _, b = part.partition("-")
            if a.strip().isdigit() and b.strip().isdigit():
                if 1 <= int(a) <= int(b) <= 60:
                    weeks.extend(range(int(a), int(b) + 1))
        elif part.isdigit() and 1 <= int(part) <= 60:
            weeks.append(int(part))
    return sorted(set(weeks))


def compress_weeks(weeks) -> str:
    """expand_weeks 的逆运算：[1,2,3,5,8,9] → "1-3,5,8-9"。
    全学期逐周合并课表时，把重复出现的同一节课压回周次串。"""
    out: list[str] = []
    start = prev = None
    for w in sorted({int(x) for x in weeks}):
        if prev is not None and w == prev + 1:
            out[-1] = f"{start}-{w}"
        else:
            start = w
            out.append(str(w))
        prev = w
    return ",".join(out)


def ms_to_date(ms) -> date:
    """毫秒时间戳 → 北京时间日期（课表 firstWeekDate 等服务端时间戳均为北京时区）。"""
    return datetime.fromtimestamp(int(ms) / 1000, tz=_TZ_CN).date()


def parse_section_times(config_array) -> list[tuple[dtime, dtime]]:
    """curriculum.lessonTimeConfigArray（["8:00-8:50", ...]）→ 按节次排列的
    [(上课时间, 下课时间)]，是学校真实节次表，供日历导出与日期显示使用。"""
    out: list[tuple[dtime, dtime]] = []
    for item in config_array or []:
        m = re.match(r"(\d{1,2}):(\d{2})-(\d{1,2}):(\d{2})", str(item).strip())
        if m:
            h1, m1, h2, m2 = map(int, m.groups())
            out.append((dtime(h1, m1), dtime(h2, m2)))
    return out


def parse_exam_rows(raw_rows, now=None) -> list[dict]:
    """fetch_exams 的 tds 行 → 结构化行（含 start/end datetime）。

    列序以 server.py 排版为准：tds[1]名称 tds[2]时间 tds[3]时长
    tds[4]考试状态 tds[5]作答状态 tds[6]分数 tds[7]方式。
    解析失败整行跳过——页面格式漂移时不至于拖垮整块看板。
    """
    now = now or datetime.now(_TZ_CN)
    out = []
    for tds in raw_rows:
        if not isinstance(tds, list) or len(tds) < 8:
            continue
        name, time_s = (tds[1] or "").strip(), (tds[2] or "").strip()
        m = re.match(r"(\d{4}-\d{2}-\d{2})\s+(\d{1,2}:\d{2})", time_s)
        e = re.search(r"至\s*(\d{4}-\d{2}-\d{2})\s+(\d{1,2}:\d{2})", time_s)
        if not name or not m:
            continue
        try:
            start = datetime.strptime(f"{m.group(1)} {m.group(2)}", "%Y-%m-%d %H:%M")
            end = datetime.strptime(f"{e.group(1)} {e.group(2)}", "%Y-%m-%d %H:%M") if e else start
        except ValueError:
            continue
        out.append(
            {
                "name": name,
                "start": start,
                "end": end,
                "durationMin": (tds[3] or "").strip(),
                "status": (tds[4] or "").strip(),
                "answer": (tds[5] or "").strip(),
                "score": (tds[6] or "").strip(),
                "mode": (tds[7] or "").strip(),
            }
        )
    return out


def nearest_datetime_for(month_day: str, today: date) -> datetime | None:
    """解析作业作答时间："YYYY-MM-DD HH:MM" 或无年份的 "MM-DD HH:MM"。

    无年份时取与今天最接近的年份（去年/今年/明年三选一）补全，跨年作业
    （12 月留的作业 1 月截止）才能排对顺序。解析失败返回 None。
    """
    s = str(month_day or "").strip()
    m_full = re.match(r"(\d{4})-(\d{1,2})-(\d{1,2})\s+(\d{1,2}):(\d{2})", s)
    if m_full:
        try:
            yr, mo, d, hh, mm = map(int, m_full.groups())
            return datetime(yr, mo, d, hh, mm)
        except ValueError:
            return None
    m = re.match(r"(\d{1,2})-(\d{1,2})\s+(\d{1,2}):(\d{2})", s)
    if not m:
        return None
    mo, d, hh, mm = map(int, m.groups())
    best: datetime | None = None
    for year in (today.year - 1, today.year, today.year + 1):
        try:
            cand = datetime(year, mo, d, hh, mm)
        except ValueError:  # 2月30日之类的不存在日期
            continue
        if best is None or abs((cand.date() - today).days) < abs((best.date() - today).days):
            best = cand
    return best


_ACTIVITY_TYPES = {
    2: "签到",
    4: "抢答",
    5: "主题讨论",
    11: "选人",
    14: "问卷",
    23: "评分",
    35: "分组任务",
    42: "随堂测验",
    43: "投票",
    45: "通知",
}
_SIGN_SUBTYPES = {
    "0": "普通签到",
    "2": "二维码签到",
    "3": "手势签到",
    "4": "位置签到",
    "5": "签到码签到",
}
_ACTIVITY_STATUS = {0: "未开始", 1: "进行中", 2: "已结束"}


def _ms_to_str(ms) -> str:
    """毫秒时间戳（int 或数字串）→ 北京时间 "YYYY-MM-DD HH:MM"，无效返回空串。"""
    if ms is None or ms == "":
        return ""
    s = str(ms).strip()
    if s.isdigit() and len(s) >= 13:
        try:
            return datetime.fromtimestamp(int(s) / 1000, tz=_TZ_CN).strftime("%Y-%m-%d %H:%M")
        except (OverflowError, OSError, ValueError):
            return ""
    return ""


def notice_time_str(it: dict) -> str:
    """统一提取通知时间（优先 sendTime，其次 completeTime）→ "YYYY-MM-DD HH:MM"。"""
    for key in ("sendTime", "completeTime"):
        v = it.get(key)
        if v in (None, ""):
            continue
        ms_s = _ms_to_str(v)
        if ms_s:
            return ms_s
        s = str(v).strip()
        if s:
            return s[:16]
    return ""


def parse_notice_attachments(raw) -> list[dict]:
    """解析通知 attachment 字段（JSON 串或 list/dict）为结构化附件列表。"""
    if not raw:
        return []
    obj = raw
    if isinstance(raw, str):
        try:
            obj = json.loads(raw)
        except (ValueError, TypeError):
            return []
    items = obj if isinstance(obj, list) else ([obj] if isinstance(obj, dict) else [])
    out: list[dict] = []
    for item in items:
        if not isinstance(item, dict):
            continue
        att_type = item.get("attachmentType")
        web = item.get("att_web") if isinstance(item.get("att_web"), dict) else {}
        cloud = item.get("att_clouddisk") if isinstance(item.get("att_clouddisk"), dict) else {}
        kind = str(web.get("examOrWork") or "").strip().lower()
        if not kind:
            if cloud:
                kind = "file"
            elif att_type == 25:
                kind = "task"
            else:
                kind = f"type_{att_type}" if att_type is not None else "other"
        title = strip_tags(web.get("title") or cloud.get("name") or item.get("title") or "")
        entry: dict = {"kind": kind, "title": title}
        if web.get("courseId"):
            entry["course_id"] = str(web["courseId"])
        if web.get("clazzId"):
            entry["clazz_id"] = str(web["clazzId"])
        if web.get("examOrWorkId") or item.get("examOrTextId"):
            entry["target_id"] = str(web.get("examOrWorkId") or item.get("examOrTextId"))
        out.append(entry)
    return out


def _safe_int(value, default: int = 0) -> int:
    """安全转整型，兼容 None / 空串 / '--' 等非数字值。"""
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def parse_student_id(html: str) -> str:
    """从 passport2 accountManage 页面提取学号/工号（优先未脱敏项）。"""
    if not html:
        return ""
    candidates: list[str] = []
    for raw in re.findall(r'<p[^>]*class="[^"]*\bxuehao\b[^"]*"[^>]*>([\s\S]*?)</p>', html):
        txt = strip_tags(raw)
        m = re.search(r"学号(?:/工号)?[:：]\s*([A-Za-z0-9*_-]+)", txt)
        if m:
            candidates.append(m.group(1).strip())
    for val in candidates:
        if "*" not in val:
            return val
    return candidates[0] if candidates else ""


def parse_course_notices(html: str) -> list[dict]:
    """解析 coursenotices 弹窗 HTML 为 [{label, content}] 列表。"""
    if not html:
        return []
    from bs4 import BeautifulSoup

    soup = BeautifulSoup(html, "html.parser")
    out: list[dict] = []
    for li in soup.select("ul.course-details > li, .course-details li"):
        lbl_el = li.select_one(".label")
        box_el = li.select_one(".right-box")
        label = strip_tags(str(lbl_el)).rstrip("：:") if lbl_el else ""
        content = strip_tags(str(box_el)) if box_el else strip_tags(str(li))
        if content:
            out.append({"label": label or "课程公告", "content": content})
    return out


def parse_wrong_questions(html: str) -> list[dict]:
    """解析 mooc2-ans/wrongque/data 返回的错题 HTML 片段为结构化列表。"""
    if not html:
        return []
    from bs4 import BeautifulSoup

    soup = BeautifulSoup(html, "html.parser")
    if soup.select_one(".empty-date") and not soup.select(".questionLi, .question-item, .wrong-item"):
        return []
    for bad in soup.select("script, style, template, noscript"):
        bad.decompose()
    blocks = soup.select(".questionLi, .question-item, .wrong-item, .mark_item")
    out: list[dict] = []
    for idx, blk in enumerate(blocks, 1):
        type_el = blk.select_one(".colorShallow, .questionType, .type")
        qtype = strip_tags(str(type_el)).strip("()（） ") if type_el else ""
        stem_el = blk.select_one(".qtContent, .mark_name, .question-title, .Zy_TItle, .stem")
        stem = strip_tags(str(stem_el)) if stem_el else strip_tags(str(blk))
        if qtype and stem.startswith(qtype):
            stem = stem[len(qtype) :].strip()
        options = [
            strip_tags(str(opt))
            for opt in blk.select(".num_option, .option-content, .optionContent")
            if strip_tags(str(opt))
        ]
        ans_el = blk.select_one(".mark_answer, .answer, .correctAnswer")
        answer = strip_tags(str(ans_el))[:200] if ans_el else ""
        if stem:
            out.append(
                {"index": idx, "type": qtype, "stem": stem, "options": options, "answer": answer}
            )
    return out


def parse_activities(payload: dict) -> list[dict]:
    """解析 mobilelearn activelist JSON 为结构化课堂活动列表（签到/测验/投票等）。"""
    if not isinstance(payload, dict):
        return []
    data = payload.get("data") or {}
    raw_list = data.get("activeList") if isinstance(data, dict) else []
    out: list[dict] = []
    for it in raw_list or []:
        if not isinstance(it, dict):
            continue
        t_raw = it.get("activeType")
        if t_raw is None:
            t_raw = it.get("type")
        t_id = _safe_int(t_raw, -1)
        base_name = _ACTIVITY_TYPES.get(t_id, f"活动({t_id})")
        if t_id == 2:
            sub = _SIGN_SUBTYPES.get(str(it.get("otherId", "")).strip())
            if sub:
                base_name = sub
        st_code = _safe_int(it.get("status", -1), -1)
        st_label = _ACTIVITY_STATUS.get(st_code, "未知")
        start_s = _ms_to_str(it.get("startTime"))
        end_s = _ms_to_str(it.get("endTime"))
        out.append(
            {
                "id": str(it.get("id") or it.get("activeId") or ""),
                "type_id": t_id,
                "type_name": base_name,
                "title": strip_tags(it.get("nameOne") or "") or base_name,
                "status_code": st_code,
                "status": st_label,
                "participated": (
                    str(it.get("userStatus")) == "1"
                    if str(it.get("userStatus")) in ("0", "1")
                    else None
                ),
                "subtype": str(it.get("otherId", "")),
                "time": start_s or str(it.get("nameFour") or "").strip(),
                "start_time": start_s,
                "end_time": end_s,
                "attend_num": _safe_int(it.get("attendNum"), 0),
                "release_num": _safe_int(it.get("releaseNum"), 0),
            }
        )
    return out


_DONE_MARKS = ("已完成", "已提交", "待批阅", "已批阅", "已批改")


def is_homework_pending(status: str) -> bool:
    """作业是否"还没交/需要关注"：已完成与已提交（待批阅/已批阅）不算；
    待提交、未提交、进行中、已截止（未交）、空状态都算。"""
    s = (status or "").strip()
    return not any(mark in s for mark in _DONE_MARKS)


def escape_ics(text: str) -> str:
    """RFC 5545 文本转义（反斜杠/分号/逗号/换行，防 CRLF 行注入）。"""
    s = str(text).replace("\r\n", "\n").replace("\r", "\n")
    return s.replace("\\", "\\\\").replace(";", "\\;").replace(",", "\\,").replace("\n", "\\n")


def build_ics(lessons: list[dict], curriculum: dict, cal_name: str = "课表") -> str:
    """学期课表 → RFC 5545 iCalendar 文本（CRLF 行尾，浮动本地时间）。

    日期来自 curriculum.firstWeekDate（第 1 周周一，毫秒时间戳），上课/
    下课钟点来自 curriculum.lessonTimeConfigArray（学校真实节次表）——
    全是服务端下发的数据，不本地猜时间。每节课自带 30 分钟前提醒。
    """
    first = curriculum.get("firstWeekDate") or curriculum.get("firstWeekDateReal")
    if not first:
        raise RuntimeError("课表缺少 firstWeekDate，无法确定学期起始日期")
    first_monday = ms_to_date(first)
    section_times = parse_section_times(curriculum.get("lessonTimeConfigArray"))
    if not section_times:
        raise RuntimeError("课表缺少 lessonTimeConfigArray（节次时间表），无法确定上下课时间")
    lines = [
        "BEGIN:VCALENDAR",
        "VERSION:2.0",
        "PRODID:-//xuexitong-cli//schedule//CN",
        f"X-WR-CALNAME:{escape_ics(cal_name)}",
    ]
    for les in lessons:
        begin = int(les.get("beginNumber") or 1)
        length = int(les.get("length") or 1)
        if begin < 1 or begin > len(section_times):
            continue
        start_t = section_times[begin - 1][0]
        end_t = section_times[min(begin + length - 2, len(section_times) - 1)][1]
        name = les.get("name") or les.get("displayCourseName") or "课程"
        where = les.get("location") or les.get("onlineLocation") or "待定"
        dow = int(les.get("dayOfWeek") or 1)
        for w in expand_weeks(les.get("weeks")):
            day = first_monday + timedelta(days=(w - 1) * 7 + dow - 1)
            uid = f"{les.get('lessonId') or 'l'}-{begin}-{w}@xuexitong-cli"
            lines += [
                "BEGIN:VEVENT",
                f"UID:{escape_ics(uid)}",
                f"SUMMARY:{escape_ics(name)}",
                f"DTSTART:{day:%Y%m%d}T{start_t:%H%M}00",
                f"DTEND:{day:%Y%m%d}T{end_t:%H%M}00",
                f"LOCATION:{escape_ics(where)}",
                f"DESCRIPTION:{escape_ics(les.get('teacherName') or '')} "
                f"第{begin}-{begin + length - 1}节 第{w}周",
                "BEGIN:VALARM",
                "TRIGGER:-PT30M",
                "ACTION:DISPLAY",
                "DESCRIPTION:30分钟后上课",
                "END:VALARM",
                "END:VEVENT",
            ]
    lines.append("END:VCALENDAR")
    return "\r\n".join(lines)


class Reader:
    """HTTP methods get and post are supplied by the authenticated client."""

    def __init__(self):
        self._base_html = None
        self._courses_cache = None
        self._courses_cache_at = 0.0
        self._sched_full_cache = None
        self._sched_full_cache_at = 0.0
        self._hw_cache = {}

    def fetch_courses(self, refresh: bool = False) -> list[dict]:
        """我学的课程列表（带 5 分钟缓存；refresh=True 强制重新拉取）。"""
        now = time.time()
        if (
            not refresh
            and self._courses_cache is not None
            and now - self._courses_cache_at < COURSES_CACHE_TTL
        ):
            return self._courses_cache
        # 复用登录探测拉过的 /base 页取 fid——同一条命令别对同一 URL 请求两次
        base = getattr(self, "_base_html", None) or self.get(URL_BASE).text
        m = re.search(r'"fid"\s*:\s*"?(\d+)"?', base) or re.search(r"var fid = '(\d+)'", base)
        if not m:  # 以前兜底成作者学校的 427，别人的账号会静默查空课程
            raise RuntimeError("无法从 /base 页面解析 fid（登录态可能已失效或页面改版）")
        fid = m.group(1)
        r = self.get(
            URL_COURSELIST,
            params={"courseType": 1, "courseFid": fid, "courseTeacherid": 0, "courseOrderBy": 0},
        )
        self._courses_cache = parse_courses(r.text.replace("&amp;", "&"))
        if not self._courses_cache and not re.search(
            r"暂无课程|没有课程|暂无相关课程|还没有加入", strip_tags(r.text)
        ):
            raise RuntimeError("未识别到课程列表结构")
        self._courses_cache_at = now
        return self._courses_cache

    def fetch_course_page(self, c: dict) -> str:
        """课程中间页 HTML（stucoursemiddle），含 enc/openc/workEnc 等隐藏域。"""
        return self.get(
            URL_STUMIDDLE,
            params={
                "courseid": c["courseid"],
                "clazzid": c["clazzid"],
                "cpi": c["cpi"],
                "ismooc2": 1,
                "v": 2,
            },
        ).text

    def fetch_schedule(self, week: int | None = None) -> dict:
        """课表：{curriculum: {...}, lessons: [...]}。

        关键协议：getMyLessons 不带参数只返回"当前周"的课（每条的 weeks
        就是当前周数，不是全学期！），带 {"week": N} 才返回第 N 周的课。
        week=None 走默认（当前周）。

        另注意 dayOfWeek 为 1 基（1=周一 … 7=周日），服务端下发的 day
        字段（首周日期）可交叉验证。
        """
        data = {"week": week} if week else {}
        j = self.post(URL_SCHEDULE, data=data).json()
        if j.get("result") != 1:
            raise RuntimeError("课表接口返回失败: " + str(j.get("msg")))
        body = j.get("data") or {}
        return {"curriculum": body.get("curriculum") or {}, "lessons": body.get("lessonArray") or []}

    def fetch_schedule_full(self, refresh: bool = False, max_empty_streak: int = 4) -> dict:
        """全学期课表：逐周调 fetch_schedule(week) 合并同一节课的各周出现。

        每周响应里同一节课只会出现一次且 weeks=该周数，所以按
        (lessonId, dayOfWeek, beginNumber, length, 教室, 老师) 聚合，
        把周数压缩回 "1-16" 串；教室/老师中途变动的课会自然拆成多行。
        连续 max_empty_streak 周无课即认定学期结束，提前止损；
        结果缓存 10 分钟。
        """
        now = time.time()
        if (
            not refresh
            and self._sched_full_cache is not None
            and now - self._sched_full_cache_at < SCHEDULE_FULL_TTL
        ):
            return self._sched_full_cache
        first_data = self.fetch_schedule()
        cur = first_data["curriculum"]
        cur_week = int(cur.get("realCurrentWeek") or cur.get("currentWeek") or 0)
        max_week = min(int(cur.get("maxWeek") or 25), 30)
        merged: dict[tuple, dict] = {}
        empty_streak = 0
        seen_any = False
        for w in range(1, max_week + 1):
            if cur_week and w == cur_week:
                lessons = first_data["lessons"]
            else:
                lessons = self.fetch_schedule(w)["lessons"]
            if not lessons:
                if seen_any:
                    empty_streak += 1
                    if empty_streak >= max_empty_streak:
                        break
                continue
            seen_any = True
            empty_streak = 0
            for les in lessons:
                key = (
                    les.get("lessonId"),
                    les.get("dayOfWeek"),
                    les.get("beginNumber"),
                    les.get("length"),
                    les.get("location") or "",
                    les.get("teacherName") or "",
                    les.get("name") or "",
                )
                if key in merged:
                    merged[key]["_weeknums"].append(w)
                else:
                    item = dict(les)
                    item["_weeknums"] = [w]
                    merged[key] = item
        for item in merged.values():
            item["weeks"] = compress_weeks(item.pop("_weeknums"))
        result = {"curriculum": cur, "lessons": list(merged.values())}
        self._sched_full_cache = result
        self._sched_full_cache_at = now
        return result

    def fetch_materials(self, c: dict, folder_data_id: int = 0, folder_enc: str = "") -> list[dict]:
        """课程资料区文件列表（folder_data_id+folder_enc 下钻子文件夹）。"""
        params = {"courseid": c["courseid"], "clazzid": c["clazzid"], "cpi": c["cpi"], "ut": "s"}
        if folder_data_id:
            params.update({"dataId": folder_data_id, "enc": folder_enc})
        r = self.get(URL_DATALIST, params=params)
        return parse_materials(r.text)

    @staticmethod
    def _parse_worklist_page(
        html: str,
    ) -> tuple[tuple[int, int] | None, list[tuple[str, str, str]], int]:
        """解析单页作业列表：返回 (progress, 作业条目, 总页数)，自动过滤互评入口。"""
        m_prog = re.search(r"<span>(\d+)/(\d+)</span>\s*</div>\s*</div>", html)
        progress = (int(m_prog.group(1)), int(m_prog.group(2))) if m_prog else None
        raw_items = re.findall(
            r'<li onclick="goTask\(this\);" data="([^"]+)"[\s\S]*?'
            r'<p class="overHidden2 fl">([^<]+)</p>[\s\S]*?<p class="status fl">([^<]*)</p>',
            html,
        )
        # 开启互评的课程会为每份作业额外插入 /work/eval-list 入口，不计入作业总数
        items = []
        for u, t, s in raw_items:
            raw_u = html_mod.unescape(u)
            if raw_u.lower().startswith(("https%3a", "%2f")):
                raw_u = unquote(raw_u)
            if "/work/eval-list" in urlsplit(raw_u).path:
                continue
            items.append((raw_u, t.strip(), s.strip()))
        scripts = "\n".join(re.findall(r"<script[\s\S]*?</script>", html, re.I))
        m_page = re.search(r"\bpageNum\s*:\s*(\d+)", scripts)
        total_pages = max(1, int(m_page.group(1))) if m_page else 1
        return progress, items, total_pages

    def fetch_homework(self, c: dict, refresh: bool = False) -> dict:
        """作业列表：{progress: (done,total)|None,
        items: [{index, title, status, url}]}，url 供 fetch_homework_detail 使用。

        作业列表的 enc 用课程页隐藏域 workEnc（页面 enc 不通用）。
        结果缓存 2 分钟（截止看板逐课连查、重复调用时免重拉），refresh=True 强制刷新。
        """
        key = (c["courseid"], c["clazzid"])
        now = time.time()
        cached = self._hw_cache.get(key)
        if not refresh and cached and now - cached[0] < HOMEWORK_CACHE_TTL:
            return cached[1]
        page = self.fetch_course_page(c)
        work_enc = hidden_value(page, "workEnc")
        openc = hidden_value(page, "openc")
        page_enc = hidden_value(page, "enc")
        if not work_enc:
            raise RuntimeError(
                "课程页未生成作业签名（workEnc），可能未开放作业功能；"
                "同名多班时可加 --clazzid 指定另一班（CLI），"
                "或换更完整的课名重试"
            )
        base_params = {
            "courseId": c["courseid"],
            "classId": c["clazzid"],
            "cpi": c["cpi"],
            "ut": "s",
            "openc": openc,
            "enc": work_enc,
            "t": int(time.time() * 1000),
            "stuenc": page_enc,
            "isdisplaytable": 2,
        }
        html = self.get(URL_WORKLIST, params=base_params).text
        if "没有此页面访问权限" in html:
            raise RuntimeError("作业页签名校验失败（动态 enc），请稍后重试")
        progress, items, total_pages = self._parse_worklist_page(html)
        if total_pages > 50:
            raise RuntimeError("作业列表超出单次分页上限")
        for page_num in range(2, total_pages + 1):
            p_html = self.get(URL_WORKLIST, params={**base_params, "pageNum": page_num}).text
            if "没有此页面访问权限" in p_html:
                raise RuntimeError("作业页签名校验失败（动态 enc），请稍后重试")
            _, p_items, _ = self._parse_worklist_page(p_html)
            if not p_items:
                raise RuntimeError("作业列表分页不完整")
            items.extend(p_items)
        if len({u for u, t, s in items}) != len(items):
            raise RuntimeError("作业列表中含有重复条目")
        if (progress and len(items) != progress[1]) or (
            not items
            and not progress
            and not re.search(r"暂无(?:相关|任何)?作业|没有作业", strip_tags(html))
        ):
            raise RuntimeError("无法核实完整作业列表。")
        result = {
            "progress": progress,
            "items": [
                {"index": i + 1, "title": t, "status": s, "url": u}
                for i, (u, t, s) in enumerate(items)
            ],
        }
        self._hw_cache[key] = (now, result)
        return result

    def fetch_exams(self) -> list[list[str]]:
        """全校考试安排表（每行已去掉 HTML 标签的单元格文本）。"""
        r = self.get(URL_EXAMLIST)
        rows = []
        for row in re.findall(r'<tr[^>]*class="dataTr"[^>]*>([\s\S]*?)</tr>', r.text):
            tds = [
                html_mod.unescape(re.sub(r"<[^>]+>", "", td)).strip()
                for td in re.findall(r"<td[^>]*>([\s\S]*?)</td>", row)
            ]
            if len(tds) >= 9:
                rows.append(tds)
        return rows

    def fetch_notices(
        self, limit: int = 20, unread_only: bool = False, keyword: str = "", attachment_type: str = ""
    ) -> list[dict]:
        """通知中心列表（最多翻 5 页 ≈ 100 条，列表 content 字段就是全文，
        无需再请求详情页）。

        keyword 为客户端过滤（大小写不敏感，服务端 kw 参数实测无效）；
        unread_only=True 只留未读；attachment_type 可按附件类型过滤（如 work/exam/file）。
        """
        kw = (keyword or "").strip().casefold()
        att_filter = (attachment_type or "").strip().casefold()

        def match(it: dict) -> bool:
            # isread 是 '0'/'1' 字符串（'0'=未读）——裸真值判断会把未读
            # '0' 当真值全部滤掉，统一 str 化比较
            if unread_only and str(it.get("isread", "1")) != "0":
                return False
            if kw:
                hay = f"{it.get('title') or ''} {it.get('content') or ''}".casefold()
                if kw not in hay:
                    return False
            if att_filter:
                atts = parse_notice_attachments(it.get("attachment"))
                if not any(a["kind"].casefold() == att_filter for a in atts):
                    return False
            return True

        matched: list[dict] = []
        last_id = ""
        for _ in range(5):
            prev_last = last_id
            r = self.post(
                URL_NOTICELIST,
                data={
                    "type": 0,
                    "notice_type": 0,
                    "lastValue": last_id,
                    "sort": 0,
                    "folderUUID": "",
                    "kw": "",
                    "startTime": "",
                    "endTime": "",
                    "gKw": "",
                    "gName": "",
                    "year": "",
                    "tag": "",
                    "fidsCode": "",
                    "filterSenderPuids": "",
                    "filterTags": "",
                },
            )
            j = r.json()
            if j.get("status") not in (True, 1, "1", "true"):
                raise RuntimeError("通知接口返回失败: " + str(j.get("msg") or j)[:120])
            data = j.get("notices") or {}
            page_items = data.get("list") or []
            matched.extend(it for it in page_items if match(it))
            last_id = data.get("lastGetId") or ""
            if (
                not page_items
                or data.get("lastPage")
                or len(matched) >= limit
                or not last_id
                or last_id == prev_last
            ):
                break
        return matched[:limit]

    def fetch_course_notices(self, c: dict) -> list[dict]:
        """某门课的课程公告/课程详情弹窗（mooc2-ans/mycourse/coursenotices）。"""
        r = self.get(
            URL_COURSE_NOTICES,
            params={
                "courseId": c["courseid"],
                "clazzId": c["clazzid"],
                "cpi": c["cpi"],
            },
        )
        return parse_course_notices(r.text)

    def fetch_wrong_questions(self, c: dict, keyword: str = "", qtype: str = "") -> list[dict]:
        """某门课的错题集（mooc2-ans/wrongque/page -> wrongque/data）。"""
        page = self.fetch_course_page(c)
        enc = hidden_value(page, "enc")
        openc = hidden_value(page, "openc")
        page_params = {
            "courseid": c["courseid"],
            "clazzid": c["clazzid"],
            "cpi": c["cpi"],
            "enc": enc,
            "openc": openc,
            "ut": "s",
            "t": int(time.time() * 1000),
        }
        wrong_page = self.get(URL_WRONG_PAGE, params=page_params)
        if "没有此页面访问权限" in wrong_page.text:
            raise RuntimeError("错题集页面签名校验失败，请稍后重试")
        stu_id = hidden_value(wrong_page.text, "stuId")
        r = self.post(
            URL_WRONG_DATA,
            data={
                "clazzid": c["clazzid"],
                "courseid": c["courseid"],
                "cpi": c["cpi"],
                "keyWord": (keyword or "").strip(),
                "topicArr": "",
                "type": (qtype or "").strip(),
                "stuId": stu_id,
            },
            headers={"Referer": wrong_page.url},
        )
        return parse_wrong_questions(r.text)

    def fetch_activities(self, c: dict, show_not_started: bool = False) -> list[dict]:
        """某门课的课堂活动列表（签到/随堂测验/投票/抢答等，纯 JSON 接口）。"""
        r = self.get(
            URL_ACTIVELIST,
            params={
                "fid": 0,
                "courseId": c["courseid"],
                "classId": c["clazzid"],
                "showNotStartedActive": 1 if show_not_started else 0,
            },
        )
        try:
            j = r.json()
        except Exception as e:
            raise RuntimeError(f"课堂活动接口返回非 JSON：{e}") from None
        if j.get("result") != 1:
            raise RuntimeError("课堂活动接口返回失败: " + str(j.get("msg") or j)[:120])
        return parse_activities(j)

    def fetch_pan_files(self, folder_id: str = "", max_pages: int = 10) -> dict:
        """个人云盘文件列表：{where, total, folder_id, puid, items: [{kind,name,size,filesize,id,puid,encrypted_id}]}。

        encstr/rootdir 每次会话都变，需从云盘首页提取。自动翻页至取完或达 max_pages。
        """
        index = self.get(URL_PAN_INDEX).text
        encstr = re.search(r'const encstr = "([0-9a-f]+)"', index)
        rootdir = re.search(r'const rootdir = "(\d+)"', index)
        puid = re.search(r'const currentPuid = "(\d+)"', index)
        if not (encstr and rootdir and puid):
            raise RuntimeError("云盘首页解析失败（签名字段缺失）")
        parent = folder_id or rootdir.group(1)
        items = []
        total = 0
        page_size = 100
        for page in range(1, max(1, int(max_pages)) + 1):
            r = self.get(
                URL_PAN_LIST,
                params={
                    "puid": puid.group(1),
                    "shareid": 0,
                    "parentId": parent,
                    "page": page,
                    "size": page_size,
                    "enc": encstr.group(1),
                    "filterType": "",
                    "orderField": "",
                    "orderType": "",
                },
                headers={"Referer": URL_PAN_INDEX},
            )
            j = r.json()
            if not isinstance(j.get("list"), list):
                raise RuntimeError("云盘列表缺失")
            lst = j["list"]
            total = j.get("totalCount", total or len(lst))
            for it in lst:
                if it.get("isfile"):
                    size = _safe_int(it.get("filesize"), 0)
                    size_h = f"{size / 1048576:.1f}MB" if size >= 1048576 else f"{size / 1024:.0f}KB"
                    items.append(
                        {
                            "kind": "file",
                            "name": it.get("name") or "?",
                            "size": size_h,
                            "filesize": size,
                            "id": str(it.get("id") or ""),
                            "puid": str(it.get("puid") or puid.group(1)),
                            "encrypted_id": str(it.get("encryptedId") or ""),
                            "object_id": str(it.get("objectId") or it.get("objectid") or ""),
                        }
                    )
                else:
                    items.append(
                        {
                            "kind": "folder",
                            "name": it.get("name") or "?",
                            "size": None,
                            "filesize": 0,
                            "id": str(it.get("id") or ""),
                        }
                    )
            if len(lst) < page_size or len(items) >= total:
                break
        return {
            "where": "根目录" if not folder_id else f"文件夹 {folder_id}",
            "folder_id": parent,
            "puid": puid.group(1),
            "total": total or len(items),
            "items": items,
        }
