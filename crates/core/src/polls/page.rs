//! Restricted fallback for an open exercise whose detail contains no questions.
//! Follow only student display routes supplied by this course's activity feed.
use super::*;
use crate::net::{self, Http};
use scraper::Html;
use url::Url;

pub(super) fn student_url(raw: &str, course: &Course, aid: &str, uid: &str) -> Result<Url> {
    let url = net::safe(raw, false)?;
    require(
        url.host_str() == Some("mobilelearn.chaoxing.com")
            && matches!(
                url.path(),
                "/pptTestPaperStu/quiz"
                    | "/pptTestPaperStu/quiz2"
                    | "/widget/quiz/stu"
                    | "/widget/question/toAnswer"
                    | "/page/quiz/stu/answerQuestion2"
            ),
        "BAD_URL",
        "仅支持当前活动提供的学生练习页面。",
    )?;
    require(
        dom::param(&url, "activeId")?.as_deref() == Some(aid),
        "ACTIVITY_CHANGED",
        "页面中的活动编号不匹配。",
    )?;
    for (key, expected) in [
        ("courseId", &course.id[..]),
        ("classId", &course.class),
        ("clazzId", &course.class),
        ("activePrimaryId", aid),
        ("puid", uid),
        ("uid", uid),
        ("userId", uid),
        ("cpi", &course.cpi),
    ] {
        require(
            dom::param(&url, key)?.is_none_or(|v| v == expected),
            "ACTIVITY_CHANGED",
            "页面中的课程、班级或账号不匹配。",
        )?;
    }
    for (key, _) in url.query_pairs() {
        require(
            matches!(
                key.to_ascii_lowercase().as_str(),
                "activeid"
                    | "courseid"
                    | "classid"
                    | "clazzid"
                    | "activeprimaryid"
                    | "puid"
                    | "uid"
                    | "userid"
                    | "fid"
                    | "cpi"
                    | "from"
                    | "apptype"
                    | "t"
                    | "v"
                    | "enc"
                    | "moreclassattendenc"
                    | "db_strategy"
                    | "strategy_para"
            ),
            "BAD_URL",
            "练习页面含有未识别的操作参数。",
        )?;
    }
    Ok(url)
}

pub(super) fn load(http: &Http, url: &str, course: &Course, aid: &str, uid: &str) -> Result {
    let mut next = student_url(url, course, aid, uid)?;
    for _ in 0..=3 {
        let res = http.get(&next).single().send()?;
        if res.status == 200 {
            let html = res.text()?;
            require(
                !html.contains("API_ACCESS_BLOCKED"),
                "VERIFICATION",
                "请在官方页面完成验证。",
            )?;
            return parse(html, uid);
        }
        require(
            matches!(res.status, 301 | 302 | 303 | 307 | 308),
            "NO_QUESTIONS",
            "未能读取本次练习页面。",
        )?;
        let dest = res
            .headers
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(net::invalid_url)?;
        let target = net::join(next.as_str(), dest, false)?;
        next = student_url(target.as_str(), course, aid, uid)?;
    }
    Err(net::invalid_url())
}

fn literal(value: &str) -> Result {
    let text = value.trim();
    let inner = text
        .strip_prefix("JSON.parse(")
        .and_then(|s| s.strip_suffix(')'))
        .map(str::trim);
    let raw = inner.unwrap_or(text);
    let parsed = if let Some(literal) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        // Only a single literal, never interpolation, concatenation or a JS expression.
        require(
            !literal.contains('\''),
            "UNKNOWN_PAGE",
            "无法识别练习页面的题目数据。",
        )?;
        Value::String(literal.into())
    } else {
        serde_json::from_str(raw).map_err(|_| unknown())?
    };
    match parsed {
        Value::String(v) => serde_json::from_str(&v).map_err(|_| unknown()),
        v if inner.is_none() => Ok(v),
        _ => Err(unknown()),
    }
}

/// Visit complete top-level statements only. Ignore comments and semicolons inside strings.
/// The only supported declarations have a literal JSON right hand side.
fn declarations(script: &str, data: &mut Value) -> Result<()> {
    let bytes = script.as_bytes();
    let (mut start, mut i, mut depth) = (0usize, 0usize, 0usize);
    while i <= bytes.len() {
        let c = bytes.get(i).copied().unwrap_or(b';');
        if c == b'/' && matches!(bytes.get(i + 1), Some(b'/') | Some(b'*')) {
            let line = bytes[i + 1] == b'/';
            let delimiter = if line { "\n" } else { "*/" };
            let Some(end) = script[i + 2..].find(delimiter) else {
                break;
            };
            let stop = i + 2 + end + delimiter.len();
            if script[start..i].trim().is_empty() {
                start = stop
            }
            i = stop;
            continue;
        }
        match c {
            b'"' | b'\'' | b'\x60' => {
                i += 1;
                while i < bytes.len() && bytes[i] != c {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'[' | b'{' | b'(' => depth += 1,
            b']' | b'}' | b')' => depth = depth.saturating_sub(1),
            b';' if depth == 0 => {
                let stmt = script[start..i].trim();
                start = i + 1;
                if let Some((lhs, rhs)) = stmt.split_once('=') {
                    let name = lhs.trim();
                    let name = name
                        .strip_prefix("window.")
                        .or_else(|| {
                            let (prefix, field) = name.split_once(char::is_whitespace)?;
                            matches!(prefix, "let" | "var" | "const").then_some(field.trim())
                        })
                        .unwrap_or(name);
                    let key = match name {
                        "questionList" | "quizList" => Some("questionlist"),
                        "active"
                        | "puid"
                        | "hasAnswerPermission"
                        | "isTeacher"
                        | "pptUserAttend" => Some(name),
                        _ => None,
                    };
                    if let Some(k) = key {
                        let value = literal(rhs)?;
                        require(
                            data.get(k).is_none_or(|old| *old == value),
                            "AMBIGUOUS",
                            "页面包含不一致的题目或活动。",
                        )?;
                        data[k] = value;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    Ok(())
}
fn parse(html: &str, uid: &str) -> Result {
    let doc = Html::parse_document(html);
    require(
        doc.select(&dom::sel(
            ".verify-mask,.captcha:not([hidden]),iframe[src*='antispiderShowVerify']",
        ))
        .next()
        .is_none(),
        "VERIFICATION",
        "请在官方页面完成验证。",
    )?;
    for field in doc.select(&dom::sel("input#puid,input[name=puid]")) {
        require(
            field.attr("value") == Some(uid),
            "ACCOUNT_CHANGED",
            "练习页面账号不匹配。",
        )?;
    }
    let mut data = json!({});
    for node in doc.select(&dom::sel("script:not([src])")) {
        if !matches!(
            node.attr("type").unwrap_or_default().trim(),
            "" | "text/javascript" | "application/javascript" | "module"
        ) {
            continue;
        }
        if node
            .ancestors()
            .filter_map(scraper::ElementRef::wrap)
            .any(|el| matches!(el.value().name(), "template" | "noscript"))
        {
            continue;
        }
        declarations(&node.text().collect::<String>(), &mut data)?;
    }
    require(
        data["active"].is_object() && data["questionlist"].is_array(),
        "NO_QUESTIONS",
        "未能读取完整练习，请在官方课堂页面查看。",
    )?;
    Ok(data)
}
