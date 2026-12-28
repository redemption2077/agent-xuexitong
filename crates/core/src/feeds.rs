use crate::schedule::{iso, parse_time};
use crate::{
    auth::Client,
    common::*,
    courses::Course,
    dom::{self, sel, text},
    net::{ANS, MOBILE},
    schedule::time_string,
};
use regex::Regex;
use scraper::Html;
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};

fn attachments(raw: &Value) -> Vec<Value> {
    let obj = if let Some(s) = raw.as_str() {
        serde_json::from_str(s).unwrap_or(Value::Null)
    } else {
        raw.clone()
    };
    let items = match obj {
        Value::Array(v) => v,
        Value::Object(_) => vec![obj],
        _ => vec![],
    };
    items
        .into_iter()
        .filter(|a| a.is_object())
        .map(|a| {
            let web = &a["att_web"];
            let file = &a["att_clouddisk"];
            let mut kind = string(&web["examOrWork"]).to_lowercase();
            if kind.is_empty() {
                kind = if file.is_object() {
                    "file"
                } else if int(&a["attachmentType"]) == Some(25) {
                    "task"
                } else {
                    "other"
                }
                .to_string();
            }
            let title = [&web["title"], &file["name"], &a["title"]]
                .into_iter()
                .map(string)
                .find(|t| !t.is_empty())
                .unwrap_or_default();
            let mut row = json!({"kind":kind,"title":dom::plain(&title)});
            for (name, source) in [
                ("course_id", &web["courseId"]),
                ("clazz_id", &web["clazzId"]),
                ("target_id", &web["examOrWorkId"]),
                ("target_id", &a["examOrTextId"]),
            ] {
                if row[name].is_null() && is_id(&string(source)) {
                    row[name] = json!(string(source));
                }
            }
            row
        })
        .collect()
}
fn notice(n: &Value) -> Value {
    let stamp = first(n, &["sendTime", "completeTime"]);
    let mut time = time_string(&json!(stamp));
    if time.is_empty() {
        time = stamp.chars().take(16).collect();
    }
    json!({"title":dom::plain(&string(&n["title"])),"time":time,"sender":first(n,&["createrName","sendName","name"]),"unread":string(&n["isread"])=="0",
        "body":clean(&dom::plain(&string(&n["content"])),3000),"attachments":attachments(&n["attachment"])})
}
fn exam(cells: &[String]) -> Option<Value> {
    static PATTERN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\d{4}-\d{2}-\d{2}\s+\d{1,2}:\d{2}").unwrap());
    if cells.len() < 8 || cells[1].is_empty() {
        return None;
    }
    let mut times = PATTERN
        .find_iter(&cells[2])
        .filter_map(|m| parse_time(m.as_str()).map(iso));
    let start = times.next()?;
    Some(
        json!({"name":cells[1],"start":start,"end":times.next(),"durationMin":cells[3],"status":cells[4],"answer":cells[5],"score":cells[6],"mode":cells[7]}),
    )
}
fn activity(row: &Value) -> Result {
    let key = first(row, &["id", "activeId"]);
    id(&key)?;
    let kind = int(&row["activeType"])
        .or_else(|| int(&row["type"]))
        .ok_or_else(unknown)?;
    let sub = string(&row["otherId"]);
    let label = match kind {
        2 => match sub.as_str() {
            "0" => "普通签到",
            "2" => "二维码签到",
            "3" => "手势签到",
            "4" => "位置签到",
            "5" => "签到码签到",
            _ => "签到",
        },
        4 => "抢答",
        5 => "主题讨论",
        11 => "选人",
        14 => "问卷",
        23 => "评分",
        35 => "分组任务",
        42 => "随堂测验",
        43 => "投票",
        45 => "通知",
        _ => "活动",
    };
    let status = int(&row["status"]).unwrap_or(-1);
    let title = dom::plain(&string(&row["nameOne"]));
    let participated = match int(&row["userStatus"]) {
        Some(1) => Some(true),
        Some(0) => Some(false),
        _ => None,
    };
    let start = time_string(&row["startTime"]);
    Ok(
        json!({"id":key,"type_id":kind,"type_name":label,"title":if title.is_empty(){label}else{&title},
        "status_code":status,"status":match status{0=>"未开始",1=>"进行中",2=>"已结束",_=>"未知"},"participated":participated,
        "subtype":sub,"time":if start.is_empty(){string(&row["nameFour"])}else{start.clone()},"start_time":start,"end_time":time_string(&row["endTime"]),
        "attend_num":int(&row["attendNum"]),"release_num":int(&row["releaseNum"])}),
    )
}
impl Client<'_> {
    pub fn notices(&self, kw: &str, unread: bool, limit: usize) -> Result {
        let mut all = Vec::new();
        let mut last = String::new();
        let mut seen = BTreeSet::new();
        let keyword = kw.trim().to_lowercase();
        for _ in 0..5 {
            let resp = self
                .http
                .post("https://notice.chaoxing.com/pc/notice/getNoticeList")
                .form(&[
                    ("type", "0"),
                    ("notice_type", "0"),
                    ("lastValue", last.as_str()),
                    ("sort", "0"),
                    ("folderUUID", ""),
                    ("kw", ""),
                    ("startTime", ""),
                    ("endTime", ""),
                    ("gKw", ""),
                    ("gName", ""),
                    ("year", ""),
                    ("tag", ""),
                    ("fidsCode", ""),
                    ("filterSenderPuids", ""),
                    ("filterTags", ""),
                ])
                .json()?;
            if !truth(&resp["status"]) {
                return Err(unknown());
            }
            let data = &resp["notices"];
            let list = data["list"].as_array().ok_or_else(unknown)?;
            for item in list.iter().take(100) {
                if unread && string(&item["isread"]) != "0" {
                    continue;
                }
                let row = notice(item);
                if !keyword.is_empty()
                    && !format!("{} {}", string(&row["title"]), string(&row["body"]))
                        .to_lowercase()
                        .contains(&keyword)
                {
                    continue;
                }
                all.push(row);
                if all.len() == limit {
                    return Ok(json!(all));
                }
            }
            last = string(&data["lastGetId"]);
            if list.is_empty() || truth(&data["lastPage"]) || last.is_empty() {
                break;
            }
            require(
                seen.insert(last.clone()),
                "INCOMPLETE_LIST",
                "通知翻页标记重复。",
            )?;
        }
        Ok(json!(all))
    }
    pub fn activity_list(&self, c: &Course, upcoming: bool) -> Result<Vec<Value>> {
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/student/activelist"))
            .query(&[
                ("fid", "0"),
                ("courseId", &c.id),
                ("classId", &c.class),
                ("showNotStartedActive", if upcoming { "1" } else { "0" }),
            ])
            .json()?;
        if !truth(&raw["result"]) {
            return Err(unknown());
        }
        raw["data"]["activeList"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .map(activity)
            .collect()
    }
    pub fn activities(&self, course: &str, ongoing: bool) -> Result {
        let c = self.course(course)?;
        let mut rows = self.activity_list(&c, true)?;
        if ongoing {
            rows.retain(|r| r["status_code"] == 1);
        }
        Ok(json!(rows))
    }
    pub fn exams(&self, query: &str) -> Result {
        let page = self.http.get(crate::exam::LIST).single().send()?;
        require(
            page.status == 200,
            "EXAM_LIST",
            "考试列表发生跳转，请核对登录状态。",
        )?;
        let page = page.text()?;
        let doc = Html::parse_document(page);
        let (mut rows, mut failed) = (Vec::new(), 0);
        let tr = sel("tr.dataTr");
        let td = sel("td");
        if doc.select(&tr).next().is_none()
            && !page.contains("暂无")
            && !page.contains("没有考试")
            && !page.contains("考试名称")
        {
            return Err(unknown());
        }
        for row in doc.select(&tr) {
            let cells = row.select(&td).map(text).collect::<Vec<_>>();
            match exam(&cells) {
                Some(mut v) if string(&v["name"]).contains(query) => {
                    v["exam_key"] = json!(crate::exam::exam_key(&self.owner, &v)?);
                    rows.push(v)
                }
                None => failed += 1,
                _ => {}
            }
        }
        Ok(json!({"items":rows,"unparsed":failed}))
    }
    pub fn announcements(&self, course: &str) -> Result {
        let c = self.course(course)?;
        let html = self
            .http
            .get(format!("{ANS}/mycourse/coursenotices"))
            .query(&[("courseId", &c.id), ("clazzId", &c.class), ("cpi", &c.cpi)])
            .text()?;
        let doc = Html::parse_fragment(&html);
        let mut rows = vec![];
        for li in doc.select(&sel(".course-details li")) {
            let label = li
                .select(&sel(".label"))
                .next()
                .map(text)
                .unwrap_or_else(|| "课程公告".to_string());
            let content = text(li.select(&sel(".right-box")).next().unwrap_or(li));
            if !content.is_empty() {
                rows.push(json!({"label":label.trim_end_matches(['：',':']),"content":content}));
            }
        }
        if rows.is_empty() && !html.contains("course-details") && !html.contains("暂无") {
            return Err(unknown());
        }
        Ok(json!(rows))
    }
    pub fn mistakes(&self, course: &str, keyword: &str, kind: &str) -> Result {
        let c = self.course(course)?;
        let fields = dom::fields(&self.course_page(&c)?);
        let page = self
            .http
            .get(format!("{ANS}/wrongque/page"))
            .query(&[
                ("courseid", c.id.as_str()),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("enc", dom::field(&fields, "enc")?),
                (
                    "openc",
                    fields.get("openc").map(String::as_str).unwrap_or(""),
                ),
                ("ut", "s"),
                ("t", &(now() * 1000).to_string()),
            ])
            .send()?;
        let p = dom::fields(page.text()?);
        let html = self
            .http
            .post(format!("{ANS}/wrongque/data"))
            .header("Referer", page.url.as_str())
            .form(&[
                ("clazzid", c.class.as_str()),
                ("courseid", &c.id),
                ("cpi", &c.cpi),
                ("keyWord", keyword.trim()),
                ("topicArr", ""),
                ("type", kind.trim()),
                ("stuId", dom::field(&p, "stuId")?),
            ])
            .text()?;
        let doc = Html::parse_fragment(&html);
        let mut rows = vec![];
        for block in doc.select(&sel(".questionLi,.question-item,.wrong-item,.mark_item")) {
            let get = |s| block.select(&sel(s)).next().map(text);
            let ty = get(".colorShallow,.questionType,.type").unwrap_or_default();
            let stem = get(".qtContent,.mark_name,.question-title,.Zy_TItle,.stem")
                .unwrap_or_else(|| text(block));
            let options = block
                .select(&sel(".num_option,.option-content,.optionContent"))
                .map(text)
                .collect::<Vec<_>>();
            let answer = get(".mark_answer,.answer,.correctAnswer").unwrap_or_default();
            rows.push(json!({"index":rows.len()+1,"type":ty.trim_matches(['(',')','（','）',' ']),"stem":stem,"options":options,"answer":answer}));
        }
        if rows.is_empty() && !html.contains("empty-date") && !html.contains("暂无") {
            return Err(unknown());
        }
        Ok(json!(rows))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notices_parse_untrusted_content() {
        let n = notice(
            &json!({"title":"<i>新作业</i>","isread":"0","attachment":[{"att_web":{"title":"例题","courseId":17,"url":"secret","examOrWork":"work"}}],"content":"<script>leak()</script>正文"}),
        );
        assert_eq!(n["body"], "正文");
        assert_eq!(n["unread"], true);
        assert_eq!(n["attachments"][0]["course_id"], "17");
        assert!(!n.to_string().contains("secret"));
    }
    #[test]
    fn participation_unknown_is_not_false() {
        let n = activity(&json!({"activeId":10,"activeType":2,"status":"1","otherId":5})).unwrap();
        assert_eq!(n["type_name"], "签到码签到");
        assert!(n["participated"].is_null());
    }
}
