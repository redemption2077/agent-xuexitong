//! The student's course dashboard. No arbitrary URL, user, teacher view, roster or write action.
use crate::{
    auth::Client,
    common::*,
    courses::Course,
    dom,
    forms::visible,
    net::{self, BASE},
};
use regex::Regex;
use scraper::Html;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};
use url::Url;
mod distribution;
pub(crate) use distribution::Category;
mod records;
mod score;
#[cfg(test)]
mod tests;

const HOST: &str = "https://stat2-ans.chaoxing.com";
const API: &str = "https://stat2-ans.chaoxing.com/stat2";
type Params<'a> = Vec<(&'a str, &'a str)>;

fn check_scope(c: &Course, uid: &str, key: &str, value: &str) -> Result<()> {
    let expected = match key.to_ascii_lowercase().as_str() {
        "courseid" => c.id.as_str(),
        "classid" | "clazzid" => &c.class,
        "cpi" | "personid" => &c.cpi,
        "userid" | "uid" | "puid" => uid,
        "ut" => "s",
        _ => return Ok(()),
    };
    require(
        value.is_empty() || value == expected,
        "ACCOUNT_CHANGED",
        "学习记录与本人、课程或班级不一致，已停止读取。",
    )
}

fn check_json(c: &Course, uid: &str, value: &Value) -> Result<()> {
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            if !v.is_null() && !v.is_object() && !v.is_array() {
                check_scope(c, uid, k, &string(v))?;
            }
        }
    }
    Ok(())
}
fn check_html(c: &Course, uid: &str, doc: &Html) -> Result<()> {
    for e in doc.select(&dom::sel("input[id],input[name]")) {
        for k in [e.attr("id"), e.attr("name")].into_iter().flatten() {
            check_scope(c, uid, k, dom::attr(e, "value"))?;
        }
    }
    require(
        doc.select(&dom::sel(
            ".verify-mask,.captcha:not([hidden]),iframe[src*='antispiderShowVerify']",
        ))
        .next()
        .is_none(),
        "VERIFICATION",
        "请在官方客户端完成本人验证。",
    )
}
fn controls(doc: &Html) -> Result<BTreeMap<String, String>> {
    // Extract a small fixed set of scalar declarations only. Never evaluate platform scripts.
    static DECL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?m)(?:^|;)[ \t]*(?:(?:var|let|const)\s+|window\.)?(pEnc|jobEnc|showScore|showSelfExam|showCxClass|haveLivePlaybackTime|mixtureType|isDigitalTextbook|v)\s*=\s*(?:"([a-zA-Z0-9_.-]{1,256})"|'([a-zA-Z0-9_.-]{1,256})'|(true|false|[0-9]+))"#).unwrap()
    });
    let mut values = BTreeMap::<String, String>::new();
    let mut insert = |k: &str, s: &str| -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        require(
            s.len() <= 256
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
                && values.get(k).is_none_or(|old| old == s),
            "AMBIGUOUS",
            "学习记录页面的参数不完整或冲突。",
        )?;
        values.insert(k.into(), s.into());
        Ok(())
    };
    for el in doc.select(&dom::sel("input[id],input[name]")) {
        for name in [el.attr("id"), el.attr("name")].into_iter().flatten() {
            if matches!(
                name,
                "pEnc"
                    | "jobEnc"
                    | "showScore"
                    | "showSelfExam"
                    | "showCxClass"
                    | "haveLivePlaybackTime"
                    | "mixtureType"
                    | "enc-ut"
                    | "v"
                    | "isDigitalTextbook"
            ) {
                insert(name, dom::attr(el, "value"))?;
            }
        }
    }
    for script in doc.select(&dom::sel("script:not([src])")) {
        let src = script.text().collect::<String>();
        for m in DECL.captures_iter(&src) {
            let tail = src[m.get(0).unwrap().end()..].trim_start_matches([' ', '\t']);
            if (tail.is_empty()
                || tail.starts_with([';', ',', '\r', '\n'])
                || tail.starts_with("//"))
                && let Some(value) = m.get(2).or_else(|| m.get(3)).or_else(|| m.get(4))
            {
                insert(&m[1], value.as_str())?;
            }
        }
    }
    Ok(values)
}

struct Portal<'a, 'b> {
    client: &'a Client<'b>,
    course: Course,
    page: Url,
    config: BTreeMap<String, String>,
}
impl<'a, 'b> Portal<'a, 'b> {
    fn open(client: &'a Client<'b>, selector: &str) -> Result<Self> {
        let c = client.course(selector)?;
        for key in [&c.id, &c.class, &c.cpi] {
            require(
                is_id(key) && key != "0",
                "NO_ACCESS",
                "课程没有可核对的学生身份。",
            )?
        }
        let mut index = Url::parse(&format!("{HOST}/study-data/index")).map_err(|_| bad())?;
        index.query_pairs_mut().extend_pairs([
            ("courseid", &c.id),
            ("clazzid", &c.class),
            ("cpi", &c.cpi),
        ]);
        for _ in 0..=2 {
            let reply = client
                .http
                .get(&index)
                .header("Referer", BASE)
                .single()
                .send()?;
            if reply.status == 200 {
                let doc = Html::parse_document(reply.text()?);
                check_html(&c, &client.who.uid, &doc)?;
                let config = controls(&doc)?;
                require(
                    config.contains_key("pEnc"),
                    "STATS_UNAVAILABLE",
                    "课程没有开放可识别的本人学习记录，或当前页需要重新登录。",
                )?;
                return Ok(Self {
                    client,
                    course: c,
                    page: reply.url,
                    config,
                });
            }
            let target = reply
                .headers
                .get("location")
                .and_then(|s| s.to_str().ok())
                .ok_or_else(net::invalid_url)?;
            let next = net::join(index.as_str(), target, false)?;
            require(
                next.host_str() == Some("stat2-ans.chaoxing.com")
                    && matches!(next.path(), "/study-data/index" | "/stat2/study-data/index"),
                "BAD_URL",
                "学习记录入口发生非预期跳转。",
            )?;
            for (key, expected) in [("courseid", &c.id), ("clazzid", &c.class), ("cpi", &c.cpi)] {
                require(
                    dom::param(&next, key)?.as_ref() == Some(expected),
                    "TARGET_CHANGED",
                    "学习记录跳转的课程或身份不匹配。",
                )?;
            }
            for (k, v) in next.query_pairs() {
                check_scope(&c, &client.who.uid, &k, &v)?;
            }
            index = next;
        }
        Err(net::invalid_url())
    }
    fn enabled(&self, key: &str) -> bool {
        self.config
            .get(key)
            .is_some_and(|s| s.eq_ignore_ascii_case("true") || s == "1")
    }
    fn params(&self, job: bool) -> Params<'_> {
        let c = &self.course;
        let opaque =
            if job { self.config.get("jobEnc") } else { None }.unwrap_or(&self.config["pEnc"]);
        vec![
            ("courseid", &c.id),
            ("clazzid", &c.class),
            ("cpi", &c.cpi),
            ("ut", "s"),
            ("pEnc", opaque),
        ]
    }
    fn html(&self, path: &str, job: bool) -> Result<(Url, Html)> {
        self.client.pause(120);
        let reply = self
            .client
            .http
            .get(format!("{API}{path}"))
            .query(&self.params(job))
            .header("Referer", self.page.as_str())
            .single()
            .send()?;
        require(
            reply.status == 200,
            "STATS_UNAVAILABLE",
            "未能打开本人统计页。",
        )?;
        let doc = Html::parse_document(reply.text()?);
        check_html(&self.course, &self.client.who.uid, &doc)?;
        Ok((reply.url, doc))
    }
    fn check(&self, item: &Value) -> Result<()> {
        check_json(&self.course, &self.client.who.uid, item)
    }
    fn json(&self, path: &str, referer: &str, params: &Params<'_>, post: bool) -> Result {
        self.client.pause(120);
        let address = format!("{API}{path}");
        let req = if post {
            self.client.http.post(address).form(params)
        } else {
            self.client.http.get(address).query(params)
        };
        let reply = req
            .header("Referer", referer)
            .header("X-Requested-With", "XMLHttpRequest")
            .single()
            .send()?;
        require(
            reply.status == 200,
            "STATS_UNAVAILABLE",
            "统计模块需要重新核对登录状态。",
        )?;
        let raw = reply.json()?;
        self.check(&raw)?;
        self.check(&raw["data"])?;
        if path == "/study-data/score"
            && (raw["status"] == false
                || raw["status"] == "false"
                || raw.get("showScore").is_some_and(|v| !truth(v))
                || raw.get("allowScore").is_some_and(|v| !truth(v)))
        {
            return Err(err("SCORE_HIDDEN", "平台未开放当前课程成绩。"));
        }
        require(
            raw.is_object()
                && raw.get("success").is_none_or(truth)
                && raw
                    .get("result")
                    .is_none_or(|v| v.is_object() || v.is_array() || truth(v))
                && raw["status"] != false
                && raw["status"] != "false",
            "STATS_UNAVAILABLE",
            "平台未提供这一项学习统计。",
        )?;
        Ok(raw)
    }
    fn module(&self, name: &str) -> Result {
        let mut fields = self.params(false);
        if matches!(name, "job" | "work" | "test" | "weekPv" | "score") {
            let role = self.config.get("enc-ut").map_or("", String::as_str);
            require(
                matches!(role, "" | "s"),
                "NO_ACCESS",
                "仅提供本人学习统计。",
            )?;
            if let Some(field) = fields.iter_mut().find(|(k, _)| *k == "ut") {
                field.1 = role;
            }
        }
        if name == "score" {
            require(
                self.enabled("showScore"),
                "SCORE_HIDDEN",
                "课程尚未明确开放本人综合成绩。",
            )?;
            fields.push(("fromData", "true"));
        }
        if name == "sign" {
            fields.push(("semesterName", ""));
            fields.push((
                "mixtureType",
                self.config.get("mixtureType").map_or("0", String::as_str),
            ));
        }
        let mut raw = self.json(
            &format!("/study-data/{name}"),
            self.page.as_str(),
            &fields,
            matches!(name, "point" | "sign" | "live" | "cxclass"),
        )?;
        if raw["data"].is_object() {
            for k in ["allowScore", "showScore"] {
                if raw.get(k).is_some_and(|v| !truth(v)) {
                    raw["data"][k] = json!(false);
                }
            }
            Ok(raw["data"].take())
        } else {
            Ok(raw)
        }
    }
}

fn number(raw: &Value) -> Option<f64> {
    let value = string(raw);
    let text = value.trim().trim_end_matches(['%', '％', '分']).trim();
    if text.len() > 18 || !text.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    text.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && (0.0..=1.0e12).contains(n))
}
fn count(v: &Value) -> Option<i64> {
    int(v).filter(|i| (0..=1_000_000_000).contains(i))
}
fn percentage(v: &Value) -> Option<f64> {
    number(v).filter(|n| *n <= 100.0)
}
fn label(v: &Value) -> String {
    plain(v, 200)
}
fn plain(v: &Value, max: usize) -> String {
    let doc = Html::parse_fragment(&string(v));
    clean(&visible::text_of(doc.root_element()), max)
}
fn partial<T>(errors: &mut Vec<Value>, part: &str, result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.fatal() || matches!(e.code, "TARGET_CHANGED" | "BAD_URL") => Err(e),
        Err(e) => {
            errors.push(json!({"section":part,"code":e.code,"message":e.message}));
            Ok(None)
        }
    }
}

pub(crate) fn first_page() -> usize {
    1
}
