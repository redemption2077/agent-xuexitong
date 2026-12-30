use crate::schedule::{iso, parse_time};
use crate::{
    auth::Client,
    common::*,
    dom::{self, sel, text},
    net::ANS,
};
use regex::Regex;
use scraper::Html;
use serde_json::{Value, json};
use std::sync::LazyLock;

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
impl Client<'_> {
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
                    crate::exam::list_details(row, &mut v);
                    rows.push(v)
                }
                None => failed += 1,
                _ => {}
            }
        }
        Ok(json!({"items":rows,"unparsed":failed}))
    }
    pub fn mistakes(&self, course: &str, keyword: &str, kind: &str) -> Result {
        require(
            keyword == clean(keyword, 200) && kind == clean(kind, 40),
            "INVALID_INPUT",
            "错题筛选条件无效。",
        )?;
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
            .single()
            .send()?;
        require(page.status == 200, "NO_DETAIL", "错题入口发生跳转。")?;
        let p = dom::fields(page.text()?);
        let stu = dom::field(&p, "stuId")?;
        id(stu)?;
        for (key, want) in [
            ("courseid", &c.id),
            ("classid", &c.class),
            ("clazzid", &c.class),
            ("puid", &self.who.uid),
            ("uid", &self.who.uid),
        ] {
            require(
                !p.iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.is_empty() && v != want),
                "TARGET_CHANGED",
                "错题集与当前课程或本人账号不一致。",
            )?;
        }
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
                ("stuId", stu),
            ])
            .single()
            .send()?;
        require(html.status == 200, "NO_DETAIL", "未能读取当前课程错题。")?;
        let mut rows = crate::forms::visible::mistakes(html.text()?)?;
        self.review_mistakes(&c, &mut rows)?;
        Ok(rows)
    }
}
