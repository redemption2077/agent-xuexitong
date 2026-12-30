//! Only follow the current student's discussion entry from their own course navigation.
//! Signed navigation fields are opaque and stay within this request.
use super::*;
use crate::net::ANS;
use scraper::Html;
use url::Url;

const LIST: &str = "/course/topic/topicList";

fn route(raw: &str) -> Option<Url> {
    let url = net::join(ANS, raw, false).ok()?;
    (url.host_str() == Some("groupweb.chaoxing.com") && url.path() == LIST).then_some(url)
}
fn unique(links: Vec<Url>) -> Result<Option<Url>> {
    let mut links = links.into_iter();
    let first = links.next();
    require(
        links.all(|u| Some(&u) == first.as_ref()),
        "FORUM_AMBIGUOUS",
        "课程页面有多个讨论入口，请在官方页面核对。",
    )?;
    Ok(first)
}

fn legacy(c: &Course, html: &str) -> Result<Option<Url>> {
    let doc = Html::parse_document(html);
    let mut links = vec![];
    for node in doc.select(&dom::sel("iframe[src], a[href], input[value]")) {
        let key = match node.value().name() {
            "a" => "href",
            "iframe" => "src",
            _ => "value",
        };
        if let Some(link) = route(dom::attr(node, key)) {
            links.push(link)
        }
    }
    if !links.is_empty() {
        return unique(links);
    }
    let vars = dom::fields(html);
    let get = |name: &str| vars.get(name).map(String::as_str).unwrap_or_default();
    for node in doc.select(&dom::sel("a[data-url]")) {
        let Some(mut url) = route(dom::attr(node, "data-url")) else {
            continue;
        };
        for (k, want) in [("courseid", &c.id), ("clazzid", &c.class), ("cpi", &c.cpi)] {
            require(
                get(k).is_empty() || get(k) == want,
                "FORUM_CHANGED",
                "课程页面身份已改变。",
            )?;
        }
        let old = get("courseApp") == "2" && get("bbsUrlSwitch") == "false";
        let mut params = vec![
            (if old { "courseId" } else { "courseid" }, c.id.as_str()),
            ("clazzid", c.class.as_str()),
            ("cpi", &c.cpi),
            ("ut", "s"),
            ("pageHeader", "2"),
            ("t", get("t")),
            ("userId", get("userId")),
            ("enc2", get("enc2")),
            ("stuenc", get("enc")),
            ("enc", get(if old { "oldenc" } else { "enc" })),
            ("learnSilverStartTime", get("learnSilverStartTime")),
            ("learnSilverEndTime", get("learnSilverEndTime")),
            ("showAIEnc", get("showAIEnc")),
            ("supportAI", get("showAiAssistantTea")),
            ("microClassDiscuss", get("microClassDiscuss")),
        ];
        if old {
            params.extend([("openc", get("openc")), ("hideHead", "true")]);
        } else {
            params.push(("bbsid", get("bbsid")));
        }
        for (name, value) in params {
            if !value.is_empty() && dom::param(&url, name)?.is_none() {
                url.query_pairs_mut().append_pair(name, value);
            }
        }
        links.push(url);
    }
    unique(links)
}

fn modern(rows: &Value, depth: usize, links: &mut Vec<Url>) -> Result<()> {
    require(depth < 8, "FORUM_UNAVAILABLE", "课程导航层级异常。")?;
    for row in rows.as_array().ok_or_else(unknown)? {
        if let Some(url) = row["linkUrl"].as_str().and_then(route) {
            links.push(url);
        }
        if !row["children"].is_null() {
            modern(&row["children"], depth + 1, links)?;
        }
    }
    Ok(())
}

fn check_url(url: &Url, c: &Course, uid: &str) -> Result<()> {
    for (name, expected) in [
        ("courseid", c.id.as_str()),
        ("clazzid", &c.class),
        ("classid", &c.class),
        ("cpi", &c.cpi),
        ("ut", "s"),
        ("puid", uid),
        ("userId", uid),
        ("folder_uuid", ""),
    ] {
        require(
            dom::param(url, name)?.is_none_or(|v| v == expected),
            "FORUM_CHANGED",
            "讨论分区与当前学生身份或课程不一致。",
        )?;
    }
    for (k, _) in url.query_pairs() {
        require(
            !matches!(
                k.to_ascii_lowercase().as_str(),
                "redirect" | "returnurl" | "next" | "url" | "callback"
            ),
            "FORUM_CHANGED",
            "讨论入口包含额外跳转。",
        )?;
    }
    Ok(())
}
pub(super) fn token(v: &Value) -> String {
    v.as_str()
        .filter(|s| {
            (1..=2048).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.+/=-".contains(&b))
        })
        .unwrap_or_default()
        .to_owned()
}

impl Board {
    pub(super) fn open(client: &Client<'_>, c: Course) -> Result<Self> {
        let home = client.course_page(&c)?;
        let entry = if let Some(url) = legacy(&c, &home)? {
            url
        } else {
            let navigation = client
                .http
                .get(format!("{ANS}/coursemanagev3/stu-base-info"))
                .query(&[("courseId", &c.id), ("clazzId", &c.class), ("cpi", &c.cpi)])
                .single()
                .send()?;
            require(
                navigation.status == 200,
                "FORUM_UNAVAILABLE",
                "学生课程导航发生跳转，请在官方页面核对。",
            )?;
            let raw = navigation.json()?;
            ok(&raw)?;
            check_ids(&raw, &["courseId", "courseid"], &c.id)?;
            check_ids(&raw, &["clazzId", "classId", "clazzid"], &c.class)?;
            let mut links = Vec::new();
            modern(&raw["navigationList"], 0, &mut links)?;
            unique(links)?
                .ok_or_else(|| err("FORUM_UNAVAILABLE", "当前课程导航没有可核实的讨论入口。"))?
        };
        check_url(&entry, &c, &client.who.uid)?;
        let response = client
            .http
            .get(entry.as_str())
            .single()
            .limit(2 * 1024 * 1024)
            .send()?;
        require(
            response.status == 200,
            "FORUM_UNAVAILABLE",
            "当前讨论入口需要在官方页面核对。",
        )?;
        let obj = editor::initializer(response.text()?)?;
        let space = string(&obj["circle"]["bbsid"]);
        let tag = format!("classId{}", c.class);
        require(
            valid(&space)
                && dom::param(&entry, "bbsid")?.is_none_or(|v| v == space)
                && string(&obj["courseId"]) == c.id
                && string(&obj["classId"]) == c.class
                && (string(&obj["classTag"]) == tag
                    || matches!(string(&obj["classTag"]).as_str(), "" | "0"))
                && string(&obj["folder_uuid"]).is_empty()
                && !truth(&obj["isKnowledgeDiscussList"])
                && flag(&obj["isManager"]) == Some(false),
            "FORUM_CHANGED",
            "无法确认当前课程的学生讨论区。",
        )?;
        check_ids(&obj, &["cpi"], &c.cpi)?;
        require(
            string(&obj["authUser"]["puid"]) == client.who.uid,
            "ACCOUNT_CHANGED",
            "讨论区账号与当前账号不一致。",
        )?;
        let secret = token(&obj["urlToken"]);
        let banned = truth(&obj["circle"]["sign_ban"]) || truth(&obj["circleExtend"]["sign_ban"]);
        let no_paste = truth(&obj["circle"]["prohibitTopicPasting"]);
        let rich = truth(&obj["showRichTextEidtor"]);
        let can_post = truth(&obj["canAddTopic"]) && !banned && !no_paste && !secret.is_empty();
        let mut period = [String::new(), String::new()];
        for (index, key) in ["learnSilverStartTime", "learnSilverEndTime"]
            .iter()
            .enumerate()
        {
            let v = string(&obj[*key]);
            period[index] = if v.is_empty() {
                dom::param(&entry, key)?.unwrap_or_default()
            } else {
                v
            };
            require(
                period[index].is_empty() || is_id(&period[index]),
                "FORUM_CHANGED",
                "无法核实讨论区开放时间。",
            )?;
        }
        let revision = fingerprint(&(
            &client.scope,
            &c.key,
            &c.name,
            &space,
            &tag,
            can_post,
            rich,
            banned,
            &period,
        ))?;
        Ok(Self {
            c,
            space,
            entry,
            secret,
            can_post,
            rich,
            banned,
            period,
            revision,
            last_visit: int(&obj["lastGetTopicListTime"]),
            learning: truth(&obj["isLearnSilver"]),
            prohibit_reply: truth(&obj["circle"]["prohibitReplyPasting"]),
            post_reason: if banned {
                "讨论区处于禁言状态。"
            } else if no_paste {
                "课程限制粘贴，请在官方页面手动输入。"
            } else if !can_post {
                "当前账号未取得可核实的发帖权限。"
            } else {
                ""
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bound_navigation_preserves_only_the_student_course() {
        let c = Course {
            key: "11:21".into(),
            id: "11".into(),
            class: "21".into(),
            cpi: "300".into(),
            name: "示例".into(),
            teacher: String::new(),
        };
        let html = r#"<a data-url="https://groupweb.chaoxing.com/course/topic/topicList"></a><input id="enc" value="opaque"><input id="bbsid" value="classroom"><input id="userId" value="101">"#;
        let url = legacy(&c, html).unwrap().unwrap();
        assert_eq!(dom::param(&url, "stuenc").unwrap().unwrap(), "opaque");
        assert!(check_url(&url, &c, "101").is_ok());
        assert!(check_url(&url, &c, "102").is_err());
        for suffix in [
            "&clazzid=22",
            "&ut=t",
            "&redirect=x",
            "&classid=22",
            "&courseid=11",
        ] {
            let changed = Url::parse(&format!("{url}{suffix}")).unwrap();
            assert!(check_url(&changed, &c, "101").is_err());
        }
        for bad in [
            "https://groupweb.chaoxing.com.example.invalid/course/topic/topicList",
            "http://groupweb.chaoxing.com/course/topic/topicList",
            "https://groupweb.chaoxing.com/course/topic/not-list",
        ] {
            assert!(route(bad).is_none());
        }
    }
}
