//! Chapter and task cards. Adapted protocol, see C010s2 in THIRD_PARTY.md.
use crate::{
    auth::Client,
    common::*,
    courses::Course,
    dom::{self, attr, sel, text},
    net::{ANS, MOOC},
};
use regex::Regex;
use scraper::Html;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};
use url::Url;

mod content;
mod directory;
pub(crate) mod receipts;

#[cfg(test)]
fn tree(html: &str) -> Result {
    directory::parse(html, None)
}

const MAX_PAGES: usize = 32;
const DISCOVERY_LIMIT: usize = 7;

struct CardPage {
    rows: Vec<Value>,
    total: Option<usize>,
    summary: Option<Value>,
    signature: Option<String>,
    end: bool,
}
struct Chapter {
    rows: Vec<Value>,
    pages: usize,
    complete: bool,
    content_pages: Vec<Value>,
    coverage: &'static str,
    record_issue: Option<&'static str>,
}
#[cfg(test)]
fn cards(html: &str, c: &Course, ch: &str) -> Result<Vec<Value>> {
    Ok(parse_page(html, c, ch, 0)?.rows)
}

fn parse_page(html: &str, c: &Course, ch: &str, page: usize) -> Result<CardPage> {
    let doc = Html::parse_document(html);
    let evidence = content::collect(&doc, page)?;
    let data = content::arguments(&doc, html)?;
    let mut total = None;
    let mut read_total = |count: i64| -> Result<()> {
        let count = usize::try_from(count).map_err(|_| unknown())?;
        require(
            (1..=MAX_PAGES).contains(&count) && count > page && total.is_none_or(|n| n == count),
            "CARDS_CHANGED",
            "任务分页数量异常或已改变，请刷新章节。",
        )?;
        total = Some(count);
        Ok(())
    };
    // A rendered chapter navigation control exposes its ordinal, page count,
    // chapter, course and class. Read numbers only. Never run site-supplied code.
    static PAGES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"^(?:return\s+)?changeDisplayContent\(\s*['"]?\d+['"]?\s*,\s*['"]?(\d+)['"]?\s*,\s*['"]?(\d+)['"]?\s*,\s*['"]?(\d+)['"]?\s*,\s*['"]?(\d+)['"]?\s*[,)]"#
    ).unwrap()
    });
    for control in doc.select(&sel("[onclick*='changeDisplayContent']")) {
        if !crate::forms::visible::shown(control)
            || control
                .ancestors()
                .filter_map(scraper::ElementRef::wrap)
                .any(|parent| parent.attr("id") == Some("pageDiv"))
        {
            continue;
        }
        if let Some(row) = PAGES.captures(attr(control, "onclick").trim())
            && &row[2] == ch
            && row[3] == c.id
            && row[4] == c.class
        {
            read_total(row[1].parse().map_err(|_| unknown())?)?;
        }
    }
    if let Some(data) = data {
        let list = data["attachments"].as_array().ok_or_else(unknown)?;
        require(
            list.is_empty() || !evidence.empty,
            "CARDS_CHANGED",
            "页面同时显示空白提示与任务点，请查看官方页面。",
        )?;
        let defaults = &data["defaults"];
        for (k, want) in [
            ("courseid", c.id.as_str()),
            ("courseId", &c.id),
            ("clazzId", &c.class),
            ("clazzid", &c.class),
            ("classId", &c.class),
            ("classid", &c.class),
            ("knowledgeid", ch),
            ("knowledgeId", ch),
        ] {
            let found = string(&defaults[k]);
            require(
                found.is_empty() || found == want,
                "CHAPTER_CHANGED",
                "课程、章节或班级不匹配。",
            )?;
        }
        require(
            !truth(&data["notOpen"]) && !truth(&defaults["notOpen"]),
            "CHAPTER_UNAVAILABLE",
            "本章节尚未开放。",
        )?;
        for field in ["cardCount", "totalCards", "totalNum"] {
            for obj in [&data, defaults] {
                if !obj[field].is_null() {
                    read_total(int(&obj[field]).ok_or_else(unknown)?)?;
                }
            }
        }
        let raw_id = first(defaults, &["cardid", "cardId"]);
        let template_id = (!raw_id.is_empty()).then(|| digest(&raw_id));
        require(
            !matches!((&evidence.id,&template_id),(Some(a),Some(b)) if a!=b),
            "CARDS_CHANGED",
            "任务卡片编号冲突。",
        )?;
        let mut rows = vec![];
        // Shared defaults are narrowed to avoid multiplying an arbitrarily large page by its row count.
        let ktoken = string(&defaults["ktoken"]);
        require(
            ktoken.len() <= 2048 && list.len() <= 512,
            "TOO_LARGE",
            "任务点数量或元数据异常。",
        )?;
        for (card_index, item) in list.iter().enumerate() {
            if !item.is_object() {
                return Err(unknown());
            }
            let prop = &item["property"];
            let kind = match prop["module"].as_str() {
                Some("insertimage") => "image",
                Some("insertreadV2") => "read",
                Some("hyperlink") => "hyperlink",
                Some("insertvote") => "vote",
                Some("insertbook") => "book",
                Some("insertaudio") => "audio",
                Some("insertvideo") => "video",
                Some("insertdoc" | "insertdocument" | "insertppt") => "document",
                Some("insertlive") => "live",
                Some("insertwork" | "work") => "quiz",
                _ => match item["type"].as_str() {
                    Some("workid" | "work") => "quiz",
                    Some("doc" | "ppt" | "pdf") => "document",
                    Some(k) => k,
                    _ => "other",
                },
            };
            let mut name = first(prop, &["name", "title", "bookname"]);
            if name.is_empty() {
                name = match kind {
                    "image" => "图片",
                    "vote" => "投票问卷",
                    "read" => "阅读",
                    "hyperlink" => "超链接",
                    _ => kind,
                }
                .to_owned();
            }
            let mut job = first(item, &["jobid", "_jobid"]);
            if job.is_empty() {
                job = first(prop, &["_jobid", "jobid"]);
            }
            let direct_job = string(&item["jobid"]);
            if kind == "image" && direct_job.is_empty() && item["job"].is_null() {
                job.clear();
            }
            require(
                job.len() <= 180
                    && clean(&job, 180) == job
                    && !job.chars().any(char::is_whitespace),
                "INVALID_JOB",
                "任务点编号无法安全识别。",
            )?;
            let required = if truth(&item["job"]) {
                Some(true)
            } else if matches!(string(&item["job"]).as_str(), "false" | "0" | "False") {
                Some(false)
            } else {
                None
            };
            let state = if truth(&item["isPassed"]) {
                "passed"
            } else if truth(&item["job"])
                && (item["isPassed"].is_null()
                    || matches!(string(&item["isPassed"]).as_str(), "false" | "0"))
                && !job.is_empty()
            {
                "pending"
            } else if kind == "image" && job.is_empty() && item["job"].is_null() {
                "resource"
            } else if job.is_empty()
                && (item["job"].is_null() || required == Some(false))
                && item["isPassed"].is_null()
            {
                "optional"
            } else {
                "unknown"
            };
            let live_id = if !string(&prop["liveId"]).is_empty() {
                string(&prop["liveId"])
            } else {
                string(&item["liveId"])
            };
            let live_job = if !string(&item["jobid"]).is_empty() {
                string(&item["jobid"])
            } else {
                string(&prop["jobid"])
            };
            let duration = int(&item["attDuration"])
                .or_else(|| int(&prop["duration"]))
                .filter(|n| (1..=864000).contains(n));
            let play_ms = (kind == "video")
                .then(|| int(&item["playTime"]))
                .flatten()
                .filter(|ms| *ms >= 0);
            let receipt = receipts::identity(&json!(ch), &item["jobid"], &item["aid"]);
            let manual_preview = state == "unknown"
                && direct_job.is_empty()
                && item["job"].is_null()
                && (item["isPassed"].is_null()
                    || matches!(string(&item["isPassed"]).as_str(), "0" | "false"))
                && !job.is_empty()
                && matches!(kind, "video" | "audio" | "document" | "book")
                && !first(prop, &["objectid", "objectId", "bookid"]).is_empty();
            let resource = fingerprint(&(
                &prop["objectid"],
                &prop["objectId"],
                &item["objectId"],
                &prop["bookid"],
                &prop["workid"],
                (kind == "microCourse").then_some(&prop["url"]),
            ))?;
            rows.push(json!({"job_id":job,"kind":clean(kind,48),"state":state,"name":clean(&name,256),"duration":duration,
                "page":page,"card_index":card_index,"required":required,"play_time_ms":play_ms,
                "_receipt":receipt,"_no_pass_flag":item["isPassed"].is_null(),
                "manual_preview":manual_preview,
                "document_pages":if kind=="document" {int(&prop["pagenum"]).filter(|n|*n>0)} else {None},
                "requires_person":item["randomFaceCaptureTimeList"].as_array().is_some_and(|a|!a.is_empty()),
                "_resource":resource,"_live_job":live_job,"_live_id":live_id,"_module":string(&prop["module"]),
                "_work":string(&prop["workid"]),"_enc":string(&item["enc"]),"_ktoken":ktoken}));
        }
        let signature = if let Some(card) = template_id.or(evidence.id) {
            Some(card)
        } else if !rows.is_empty() {
            Some(fingerprint(
                &rows
                    .iter()
                    .map(|r| (&r["job_id"], &r["kind"], &r["name"], &r["_resource"]))
                    .collect::<Vec<_>>(),
            )?)
        } else {
            evidence.signature
        };
        let end = rows.is_empty() && signature.is_none() && evidence.empty;
        return Ok(CardPage {
            rows,
            total,
            summary: evidence.summary,
            signature,
            end,
        });
    }
    require(evidence.empty, "CARDS_UNKNOWN", "无法确认任务点结构。")?;
    Ok(CardPage {
        rows: Vec::new(),
        total,
        summary: None,
        signature: None,
        end: true,
    })
}

pub(crate) fn cards_url(c: &Course, ch: &str) -> Result<Url> {
    cards_page(c, ch, 0)
}
pub(crate) fn cards_page(c: &Course, ch: &str, page: usize) -> Result<Url> {
    require(page < MAX_PAGES, "INVALID_PAGE", "章节分页编号超出范围。")?;
    for value in [&c.id, &c.class, &c.cpi] {
        id(value)?;
    }
    Url::parse_with_params(
        &format!("{MOOC}/mooc-ans/knowledge/cards"),
        [
            ("clazzid", c.class.as_str()),
            ("courseid", &c.id),
            ("knowledgeid", id(ch)?),
            ("num", &page.to_string()),
            ("ut", "s"),
            ("cpi", &c.cpi),
            ("mooc2", "1"),
        ],
    )
    .map_err(|_| unknown())
}
pub(crate) fn find_task<'a>(rows: &'a [Value], job: &str) -> Result<&'a Value> {
    let mut hits = rows
        .iter()
        .filter(|r| !job.is_empty() && r["job_id"] == job);
    let missing = || err("JOB_MISSING", "无法唯一定位指定任务点。");
    let first = hits.next().ok_or_else(missing)?;
    if hits.next().is_some() {
        return Err(missing());
    }
    Ok(first)
}
impl Client<'_> {
    pub fn tree_for(&self, c: &Course) -> Result {
        let vars = dom::fields(&self.course_page(c)?);
        let enc = vars.get("enc").map(String::as_str).unwrap_or_default();
        let page = self
            .http
            .get(format!("{ANS}/mycourse/studentcourse"))
            .query(&[
                ("courseid", c.id.as_str()),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("enc", enc),
                (
                    "openc",
                    vars.get("openc").map(String::as_str).unwrap_or_default(),
                ),
                ("fromMiddle", "1"),
                ("ut", "s"),
            ])
            .text()?;
        let first = directory::parse(&page, Some(c));
        let old = vars
            .get("oldenc")
            .map(String::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(enc);
        if old.is_empty()
            || first.as_ref().is_ok_and(|v| {
                v["complete"] == true || v["unparsed"] != 0 || v["more_pages"] == true
            })
        {
            return first;
        }
        let page = self
            .http
            .get(format!("{MOOC}/mooc-ans/mycourse/studentcourse"))
            .query(&[
                ("courseId", c.id.as_str()),
                ("clazzid", &c.class),
                ("enc", old),
            ])
            .text()?;
        match directory::parse(&page, Some(c)) {
            Ok(mut second) => {
                if let Ok(v) = first
                    && v["progress"].is_object()
                {
                    second["progress"] = v["progress"].clone();
                    if second["empty"] == true && second["progress"]["total"] != 0 {
                        second["empty"] = json!(false);
                        second["complete"] = json!(false);
                        second["warning"] = json!("进度和目录不一致，请到课程页核对。");
                    }
                }
                Ok(second)
            }
            Err(e) if e.code == "TREE_UNKNOWN" && first.is_ok() => first,
            Err(e) => Err(e),
        }
    }
    pub fn chapters(&self, course: &str) -> Result {
        let c = self.course(course)?;
        let mut t = self.tree_for(&c)?;
        t["course"] = json!(c);
        Ok(t)
    }
    pub fn jobs(&self, c: &Course, ch: &str, check: bool) -> Result<Vec<Value>> {
        let chapter = self.chapter(c, ch, check)?;
        require(
            chapter.complete,
            "CARDS_INCOMPLETE",
            "任务分页未读取完整，请从官方课程页核对。",
        )?;
        Ok(chapter.rows)
    }
    fn chapter(&self, c: &Course, ch: &str, check: bool) -> Result<Chapter> {
        id(ch)?;
        let mut expected_pending = None;
        if check {
            let t = self.tree_for(c)?;
            require(
                t["complete"] == true,
                "TREE_INCOMPLETE",
                "章节目录不完整，不能确认章节归属。",
            )?;
            let item = t["items"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .find(|e| e["chapter_id"] == ch && e["locked"] == false)
                })
                .ok_or_else(|| err("CHAPTER_UNAVAILABLE", "章节未开放或不在指定课程。"))?;
            expected_pending = item["pending_count"].as_u64();
        }
        let mut rows = Vec::new();
        let mut pages = 0;
        let mut total = None;
        let mut content_pages = Vec::new();
        let mut seen = BTreeSet::new();
        let (mut complete, mut coverage) = loop {
            if total.is_some_and(|n| pages >= n) {
                break (true, "reported_total");
            }
            if total.is_none() && pages >= DISCOVERY_LIMIT {
                break (false, "page_limit");
            }
            let address = if pages == 0 {
                cards_url(c, ch)?
            } else {
                self.pause(120);
                cards_page(c, ch, pages)?
            };
            let text = match self.http.get(address.as_str()).text() {
                Ok(text) => text,
                Err(e) if pages > 0 && total.is_none() && e.details["status"] == 404 => {
                    break (false, "not_found_after_page");
                }
                Err(e) => return Err(e),
            };
            if pages > 0 && total.is_none() && text.trim().is_empty() {
                break (false, "empty_response");
            }
            let page = parse_page(&text, c, ch, pages)?;
            if let Some(n) = page.total {
                require(
                    total.is_none_or(|prior| prior == n),
                    "CARDS_CHANGED",
                    "章节卡片数量已改变。",
                )?;
                total = Some(n);
            }
            if page.end && total.is_none() {
                pages = pages.max(1);
                break (true, "empty_marker");
            }
            if let Some(signature) = page.signature {
                if !seen.insert(signature) {
                    break (false, "repeated_page");
                }
            } else if total.is_none() {
                pages += 1;
                break (false, "unidentified_page");
            }
            if let Some(summary) = page.summary {
                content_pages.push(summary);
            }
            pages += 1;
            rows.extend(page.rows);
            require(rows.len() <= 512, "TOO_LARGE", "单个章节的任务点过多。")?;
        };
        if expected_pending.is_some_and(|expected| {
            expected != rows.iter().filter(|r| r["state"] == "pending").count() as u64
        }) {
            complete = false;
            coverage = "pending_mismatch";
        }
        let mut record_issue = None;
        if complete && rows.iter().any(receipts::needs) {
            match self
                .chapter_receipts(c, ch)
                .and_then(|e| receipts::reconcile(&mut rows, &e))
            {
                Ok(()) => {}
                Err(e) if e.fatal() || matches!(e.code, "BAD_URL" | "TARGET_CHANGED") => {
                    return Err(e);
                }
                Err(e) => {
                    if e.code == "RECORD_CONFLICT" {
                        complete = false;
                    }
                    record_issue = Some(e.code);
                }
            }
        }
        Ok(Chapter {
            record_issue,
            rows,
            pages,
            complete,
            content_pages,
            coverage,
        })
    }
    pub fn tasks(&self, s: &str, ch: &str, pending: bool) -> Result {
        let c = self.course(s)?;
        let Chapter {
            record_issue,
            mut rows,
            pages,
            complete,
            content_pages,
            coverage,
        } = self.chapter(&c, ch, true)?;
        let unknown = rows.iter().filter(|r| r["state"] == "unknown").count();
        if pending {
            rows.retain(|r| matches!(r["state"].as_str(), Some("pending" | "unknown")));
        }
        for row in &mut rows {
            // A live job identifier can itself contain a private room code.
            // Live details use the revalidated page and card position instead.
            if matches!(row["kind"].as_str(), Some("live" | "microCourse")) {
                row["job_id"] = json!("");
            }
        }
        Ok(
            json!({"items":rows,"chapter_id":ch,"unknown":unknown,"pages":pages,"complete":complete,"content_pages":content_pages,"coverage":coverage,"record_issue":record_issue}),
        )
    }
    pub fn progress(&self, offset: usize, limit: usize) -> Result {
        let courses = self.scoped()?;
        let end = offset.saturating_add(limit);
        let mut complete = offset == 0 && end >= courses.len();
        let mut rows = vec![];
        for c in courses.iter().skip(offset).take(limit) {
            if !rows.is_empty() {
                self.pause(350);
            }
            let mut entry = json!({"course":c,"progress":null});
            match self.tree_for(c) {
                Ok(v) => entry["progress"] = v["progress"].clone(),
                Err(e) if e.fatal() => return Err(e),
                Err(e) => entry["reason"] = json!(e.code),
            }
            if entry["progress"].is_null() {
                complete = false;
            }
            rows.push(entry);
        }
        Ok(
            json!({"items":rows,"complete":complete,"next_offset":(end<courses.len()).then_some(end)}),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_completeness() {
        let c = Course {
            key: "1:2".into(),
            id: "1".into(),
            class: "2".into(),
            cpi: "3".into(),
            name: "课程".into(),
            teacher: "".into(),
        };
        let page = r#"<script>mArg={"defaults":{"courseid":"1","clazzId":"2","knowledgeid":"8","ktoken":"private"},"attachments":[{"jobid":"a","type":"workid"},{"jobid":"b","type":"video","job":true},{"jobid":"c","isPassed":true}]};</script>"#;
        let rows = cards(page, &c, "8").unwrap();
        assert_eq!(rows[0]["state"], "unknown");
        assert_eq!(rows[1]["state"], "pending");
        assert_eq!(rows[2]["state"], "passed");
        assert_eq!(rows[0]["kind"], "quiz");
        assert!(!public(json!(rows)).to_string().contains("private"));
        assert!(cards(page, &c, "10").is_err());
        assert!(cards("oops", &c, "8").is_err());
    }
    #[test]
    fn empty_is_confirmed_only_by_the_visible_directory() {
        let page = "<div class='chapter_body'><div class='nodata'>暂无章节</div></div><b>已完成任务点：0 / 0</b><script>let tpl='chapter_item'</script>";
        let status = tree(page).unwrap();
        assert_eq!(status["empty"], true);
        assert_eq!(status["complete"], true);
        assert_eq!(
            tree(&page.replace("0 / 0", "3 / 8")).unwrap()["complete"],
            false
        );
        assert_eq!(tree("<b>已完成任务点：0 / 0</b>").unwrap()["empty"], false);
        assert!(tree("<p hidden>暂无章节</p>").is_err());
        assert!(tree("<p>无权限</p>").is_err());
    }
    #[test]
    fn tree_layout() {
        let t=tree(r#"<div>已完成任务点：2 / 8</div><span class="chapter_item" id="cur13"><span class="articlename">代数</span>暂未开放</span>"#).unwrap();
        assert_eq!(t["progress"]["total"], 8);
        assert_eq!(t["items"][0]["locked"], true);
    }
}

#[cfg(test)]
#[path = "chapters_qa.rs"]
mod qa;
