//! Read literal fields from the page initializer. Never run script or scan the page for a token.
use super::*;
use scraper::Html;

pub(super) struct Editor {
    pub token: String,
    pub referer: String,
    pub topic: Value,
    pub activity: Value,
}

fn no_editor() -> Problem {
    err(
        "NO_EDITOR",
        "无法确认当前账号的讨论表单，请打开官方讨论页核对。",
    )
}

// The page uses unquoted object keys, JSON subobjects and a single-quoted form field.
// Only read literals. Reject interpolations, duplicate keys and expression-valued properties.
fn trim(mut s: &str) -> Result<&str> {
    loop {
        s = s.trim_start();
        if let Some(comment) = s.strip_prefix("//") {
            s = comment.split_once('\n').map_or("", |(_, rest)| rest);
        } else if let Some(comment) = s.strip_prefix("/*") {
            s = comment.split_once("*/").ok_or_else(no_editor)?.1;
        } else {
            return Ok(s);
        }
    }
}
fn literal(s: &mut &str, depth: usize) -> Result<Value> {
    require(depth <= 32, "NO_EDITOR", "讨论表单结构过深。")?;
    *s = trim(s)?;
    if let Some(rest) = s.strip_prefix('{') {
        *s = trim(rest)?;
        let mut values = serde_json::Map::new();
        while !s.starts_with('}') {
            let key = if s.starts_with(['"', '\'']) {
                string(&literal(s, depth + 1)?)
            } else {
                let len = s
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || b"_$".contains(b))
                    .count();
                let key = s[..len].to_owned();
                *s = &s[len..];
                key
            };
            *s = trim(s)?.strip_prefix(':').ok_or_else(no_editor)?;
            if key.is_empty() || key == "__proto__" || values.contains_key(&key) {
                return Err(no_editor());
            }
            values.insert(key, literal(s, depth + 1)?);
            *s = trim(s)?;
            if let Some(rest) = s.strip_prefix(',') {
                *s = trim(rest)?;
            } else if !s.starts_with('}') {
                return Err(no_editor());
            }
        }
        *s = &s[1..];
        return Ok(Value::Object(values));
    }
    if let Some(rest) = s.strip_prefix('\'') {
        let (value, tail) = rest.split_once('\'').ok_or_else(no_editor)?;
        if value.contains(['\\', '\n', '\r']) {
            return Err(no_editor());
        }
        *s = tail;
        return Ok(json!(value));
    }
    if let Some(rest) = s.strip_prefix("undefined") {
        *s = rest;
        return Ok(Value::Null);
    }
    let mut parser = serde_json::Deserializer::from_str(s).into_iter::<Value>();
    let value = parser.next().and_then(|v| v.ok()).ok_or_else(no_editor)?;
    *s = &s[parser.byte_offset()..];
    Ok(value)
}

pub(super) fn initializer(page: &str) -> Result<Value> {
    static REASSIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bwindow\s*\.\s*obj\s*(?:\.\s*urlToken\s*)?=").unwrap());
    let doc = Html::parse_document(page);
    let mut result = None;
    for node in doc.select(&dom::sel(
        "head > script:not([src]), body > script:not([src])",
    )) {
        if !matches!(
            dom::attr(node, "type").trim(),
            "" | "text/javascript" | "application/javascript"
        ) {
            continue;
        }
        let script = node.text().collect::<String>();
        let Ok(start) = trim(&script) else { continue };
        let Some(rest) = start.strip_prefix("window.obj") else {
            if REASSIGN.is_match(start) {
                return Err(no_editor());
            }
            continue;
        };
        let Some(mut rest) = trim(rest)?.strip_prefix('=') else {
            if REASSIGN.is_match(start) {
                return Err(no_editor());
            }
            continue;
        };
        let obj = literal(&mut rest, 0)?;
        let rest = trim(rest)?;
        if !(rest.is_empty() || rest.starts_with(';'))
            || REASSIGN.is_match(rest)
            || result.replace(obj).is_some()
        {
            return Err(no_editor());
        }
    }
    result.ok_or_else(no_editor)
}

impl Editor {
    pub fn parse(
        page: &net::Response,
        c: &Course,
        aid: &str,
        uid: &str,
        target: &Target,
    ) -> Result<Self> {
        require(page.status == 200, "NO_EDITOR", "讨论页面需要进一步核实。")?;
        let mut obj = initializer(page.text()?)?;
        let user = &obj["user"];
        let course = &obj["course"];
        let topic = &obj["topic"];
        let circle = &obj["circle"];
        let activity = &obj["activityInfo"];
        if ![user, course, topic, circle].iter().all(|v| v.is_object()) {
            return Err(no_editor());
        }
        require(
            string(&user["puid"]) == uid,
            "ACCOUNT_CHANGED",
            "讨论表单的账号与当前账号不一致。",
        )?;
        check_scope(c, aid, course)?;
        check_scope(c, aid, topic)?;
        if !activity.is_null() {
            check_scope(c, aid, activity)?;
            check_ids(activity, &["id"], aid)?;
        }
        require(
            string(&course["courseId"]) == c.id
                && string(&course["classId"]) == c.class
                && string(&circle["bbsid"]) == target.space,
            "WRONG_ACTIVITY",
            "讨论表单的课程或班级不一致。",
        )?;
        target.check_topic(topic)?;
        // Read-only pages can omit the posting field while retaining visibility restrictions.
        let token = obj["urlToken"]
            .as_str()
            .filter(|token| {
                (1..=2048).contains(&token.len())
                    && token
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_./=+-".contains(&b))
            })
            .unwrap_or_default()
            .to_owned();
        Ok(Self {
            token,
            referer: page.url.to_string(),
            topic: obj["topic"].take(),
            activity: obj["activityInfo"].take(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_one_literal_initializer() {
        let good = r#"<script>/* init */ window.obj = {user:{"puid":101}, topic:{title:"fake urlToken:'bad'"}, urlToken:'a-b',};</script>"#;
        assert_eq!(initializer(good).unwrap()["urlToken"], "a-b");
        for bad in [
            "<p>urlToken:'fake'</p>",
            "<script>const sample = \"window.obj={urlToken:'fake'}\"</script>",
            "<script>/* window.obj={urlToken:'fake'} */</script>",
            "<script type='application/json'>window.obj={urlToken:'fake'}</script>",
            "<script src='other.js'>window.obj={urlToken:'fake'}</script>",
            "<div><script>window.obj={urlToken:'fake'}</script></div>",
            "<script>window.obj={urlToken:'a',urlToken:'a'}</script>",
            "<script>window.obj={user:{puid:101,puid:202},urlToken:'a'}</script>",
            "<script>window.obj={urlToken:call()}</script>",
            "<script>window.obj={urlToken:'a'+'b'}</script>",
            "<script>window.obj={urlToken:'a'};window.obj={urlToken:'b'}</script>",
            "<script>window.obj={urlToken:'a'};window.obj.urlToken='b'</script>",
            "<script>window.obj={urlToken:'a'}; </script><script>window.obj={urlToken:'b'}</script>",
        ] {
            assert!(initializer(bad).is_err(), "{bad}");
        }
    }
}
