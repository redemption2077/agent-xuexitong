//! Course feed and disambiguation. Protocol attribution in THIRD_PARTY.md.
use crate::{
    auth::Client,
    common::*,
    dom::{self, attr, sel, text},
    net::*,
};
use regex::Regex;
use scraper::Html;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
pub(crate) struct Course {
    pub key: String,
    pub name: String,
    pub teacher: String,
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub class: String,
    #[serde(skip)]
    pub cpi: String,
}
pub(crate) fn parse(html: &str) -> Result<Vec<Course>> {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"stucoursemiddle\?([^"'\s<>]+)"#).unwrap());
    let raw = html.replace("&amp;", "&");
    let links = LINK.captures_iter(&raw).collect::<Vec<_>>();
    let mut rows = Vec::new();
    let mut seen = BTreeMap::<String, String>::new();
    for (i, cap) in links.iter().enumerate() {
        let url = url::Url::parse(&format!("{MOOC}/visit/stucoursemiddle?{}", &cap[1]))
            .map_err(|_| unknown())?;
        let get = |key| {
            dom::param(&url, key)?
                .filter(|s| is_id(s))
                .ok_or_else(unknown)
        };
        let id = get("courseid")?;
        let class = get("clazzid")?;
        let key = format!("{id}:{class}");
        let cpi = get("cpi")?;
        let start = cap.get(0).unwrap().end();
        let end = links
            .get(i + 1)
            .and_then(|x| x.get(0))
            .map(|x| x.start())
            .unwrap_or(raw.len());
        let fragment = raw[start..end].chars().take(6000).collect::<String>();
        let doc = Html::parse_fragment(&fragment);
        let title = |s| {
            doc.select(&sel(s))
                .next()
                .map(|node| {
                    if attr(node, "title").trim().is_empty() {
                        text(node)
                    } else {
                        attr(node, "title").trim().to_owned()
                    }
                })
                .unwrap_or_default()
        };
        let name = title(".course-name,[class*='course-name'][title]");
        let mut teacher = title("p.line2.color3");
        if teacher.is_empty() {
            teacher = doc
                .select(&sel("p.overHidden2"))
                .map(text)
                .find(|s| !s.is_empty() && s != &name)
                .unwrap_or_default();
        }
        if let Some(previous) = seen.insert(key.clone(), cpi.clone()) {
            require(
                previous == cpi,
                "COURSE_AMBIGUOUS",
                "同一班级出现多个身份，请在平台核对。",
            )?;
            if let Some(row) = rows.iter_mut().find(|x: &&mut Course| x.key == key)
                && row.name.is_empty()
            {
                row.name = name;
                row.teacher = teacher;
            }
            continue;
        }
        rows.push(Course {
            key,
            name,
            teacher,
            id,
            class,
            cpi,
        });
    }
    if rows.is_empty() {
        let t = dom::plain(html);
        if !["暂无课程", "没有课程", "暂无相关课程", "还没有加入"]
            .iter()
            .any(|s| t.contains(s))
        {
            return Err(unknown());
        }
    }
    Ok(rows)
}
fn select(list: Vec<Course>, selector: &str) -> Result<Course> {
    let s = selector.trim();
    require(!s.is_empty(), "NO_COURSE", "请提供课程名或编号。")?;
    let key = s.to_lowercase();
    let is_exact = |c: &Course| c.key == s || c.class == s || c.name == s;
    let exact = list.iter().any(is_exact);
    let mut hits = list
        .into_iter()
        .filter(|c| {
            if exact {
                is_exact(c)
            } else {
                c.name.to_lowercase().contains(&key)
            }
        })
        .take(11)
        .collect::<Vec<_>>();
    if hits.len() == 1 {
        return hits.pop().ok_or_else(unknown);
    }
    Err(err(
        if hits.is_empty() {
            "COURSE_MISSING"
        } else {
            "COURSE_AMBIGUOUS"
        },
        "课程未唯一匹配，请使用 courses 返回的 key。",
    )
    .with(json!({"candidates":hits})))
}

impl Client<'_> {
    pub fn courses(&self) -> Result<Vec<Course>> {
        self.all_student_courses()
    }
    pub(crate) fn web_courses(&self) -> Result<Vec<Course>> {
        parse(
            &self
                .http
                .get(format!("{ANS}/visit/courselistdata"))
                .query(&[
                    ("courseType", "1"),
                    ("courseFid", self.who.fid.as_str()),
                    ("courseTeacherid", "0"),
                    ("courseOrderBy", "0"),
                ])
                .text()?,
        )
    }
    pub fn course(&self, selector: &str) -> Result<Course> {
        select(self.courses()?, selector)
    }
    pub fn course_page(&self, c: &Course) -> Result<String> {
        self.http
            .get(format!("{MOOC}/visit/stucoursemiddle"))
            .query(&[
                ("courseid", c.id.as_str()),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("ismooc2", "1"),
                ("v", "2"),
            ])
            .text()
    }
    pub(crate) fn selection(&self) -> Result<Vec<String>> {
        Ok(self.app.paths.get(&self.term_file())?.unwrap_or_default())
    }
    pub fn scoped(&self) -> Result<Vec<Course>> {
        let selection = self.selection()?;
        let courses = self.courses()?;
        if selection.is_empty() {
            return Ok(courses);
        }
        selected(courses, &selection)
    }
    pub fn term(&self, keys: Option<Vec<String>>) -> Result {
        let set = keys.is_some();
        let selection = match keys {
            Some(v) => v,
            None => self.selection()?,
        };
        let mut list = self.courses()?;
        if !selection.is_empty() {
            require(
                selection.iter().collect::<BTreeSet<_>>().len() == selection.len(),
                "INVALID_COURSES",
                "选课编号不能重复。",
            )?;
            list = selected(list, &selection).map_err(|e| {
                if set {
                    err("INVALID_COURSES", "选课范围包含未知课程。")
                } else {
                    e
                }
            })?;
        }
        if set {
            self.verify_generation()?;
            self.app.paths.put(&self.term_file(), &selection)?;
        }
        let picked = if selection.is_empty() {
            Value::String("all".into())
        } else {
            json!(selection)
        };
        Ok(json!({"selection":picked,"items":list}))
    }
}
fn selected(list: Vec<Course>, keys: &[String]) -> Result<Vec<Course>> {
    let mut by_key = list
        .into_iter()
        .map(|c| (c.key.clone(), c))
        .collect::<BTreeMap<_, _>>();
    keys.iter()
        .map(|k| {
            by_key
                .remove(k)
                .ok_or_else(|| err("TERM_CHANGED", "选课范围已失效，请核对后重新设置。"))
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_and_select() {
        let html = |n| {
            format!(
                r#"<a href="/visit/stucoursemiddle?courseid=1&amp;clazzid={n}&amp;cpi=300"><i title="数学 &amp; 物理" class="course-name"></i><p class="line2 color2" title="学院"></p><p title="张老师" class="color3 line2"></p></a>"#
            )
        };
        let rows = parse(&[html(1), html(2), html(1)].join("")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "数学 & 物理");
        assert_eq!(rows[0].teacher, "张老师");
        assert_eq!(
            select(rows.clone(), "数学").unwrap_err().code,
            "COURSE_AMBIGUOUS"
        );
        assert_eq!(select(rows, "1:2").unwrap().class, "2");
        assert!(parse("<html>server failed</html>").is_err());
        assert!(parse("<p>暂无课程</p>").unwrap().is_empty());
    }
}
