//! Resolve the active discussion again through the enrolled course. Remote links only supply
//! identifiers. All requests are reconstructed on the fixed groupweb origin.
use super::*;

pub(super) struct Route {
    pub space: String,
    pub key: String,
    pub v3: bool,
}
pub(super) struct Target {
    pub space: String,
    pub key: String,
    pub number: String,
}

fn valid_key(v: &str) -> bool {
    (1..=96).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn mismatch() -> Problem {
    err("WRONG_ACTIVITY", "课堂讨论的课程、班级或编号不一致。")
}

pub(super) fn check_ids(object: &Value, names: &[&str], expected: &str) -> Result<()> {
    for key in names {
        let value = &object[*key];
        if !value.is_null() && value != "" && string(value) != expected {
            return Err(mismatch());
        }
    }
    Ok(())
}

pub(super) fn check_scope(c: &Course, aid: &str, d: &Value) -> Result<()> {
    check_detail(c, aid, d)?;
    check_ids(d, &["activeId", "activeid", "active_id"], aid)?;
    check_ids(
        d,
        &[
            "classId", "classid", "class_id", "clazzId", "clazzid", "clazz_id",
        ],
        &c.class,
    )?;
    check_ids(d, &["courseId", "courseid", "course_id"], &c.id)
}

fn accepted(raw: &Value) -> Result<bool> {
    let mut present = false;
    for key in ["status", "result", "success"] {
        if let Some(v) = raw.get(key) {
            require(truth(v), "NO_TOPIC", "平台未开放该讨论详情。")?;
            present = true;
        }
    }
    Ok(present)
}

pub(super) fn payload(raw: &Value) -> Result<&Value> {
    let data = match (raw.get("datas"), raw.get("data")) {
        (Some(x), None) | (None, Some(x)) if x.is_object() => x,
        _ => return Err(unknown()),
    };
    require(accepted(raw)?, "NO_TOPIC", "讨论详情状态不明确。")?;
    Ok(data)
}

impl Route {
    pub fn resolve(c: &Course, aid: &str, d: &Value) -> Result<Self> {
        check_scope(c, aid, d)?;
        let mut key = first(d, &["uuid", "topicUUID", "topicUuid"]);
        let mut space = first(d, &["bbsid", "bbsId"]);
        let link = &d["topicV3Url"];
        let v3 = !link.is_null() && link != "";
        if v3 {
            let url = net::safe(link.as_str().ok_or_else(mismatch)?, false)?;
            if url.host_str() != Some("groupweb.chaoxing.com") {
                return Err(mismatch());
            }
            let segments = url.path().split('/').collect::<Vec<_>>();
            let ["", "course", "topic", "v3", "bbs", s, k, "replysList"] = segments.as_slice()
            else {
                return Err(mismatch());
            };
            space = s.to_string();
            key = k.to_string();
            for (name, expected) in [
                ("courseId", c.id.as_str()),
                ("course_id", c.id.as_str()),
                ("classId", &c.class),
                ("class_id", &c.class),
                ("clazzId", &c.class),
                ("clazz_id", &c.class),
                ("activeId", aid),
                ("active_id", aid),
                ("uuid", &key),
                ("topicUUID", &key),
                ("topic_uuid", &key),
                ("bbsid", &space),
            ] {
                if dom::param(&url, name)?.is_some_and(|actual| actual != expected) {
                    return Err(mismatch());
                }
            }
            if dom::param(&url, "cpi")?.is_some_and(|actual| !actual.is_empty() && actual != c.cpi)
            {
                return Err(mismatch());
            }
        }
        check_ids(d, &["uuid", "topicUUID", "topicUuid"], &key)?;
        check_ids(d, &["bbsid", "bbsId"], &space)?;
        require(
            valid_key(&key) && (space.is_empty() || valid_key(&space)),
            "NO_TOPIC",
            "缺少课堂讨论编号。",
        )?;
        Ok(Self { key, space, v3 })
    }

    // Some legacy activity records contain only a UUID, with the bbsid in the correlated detail.
    // Only absent routes or unsupported shapes allow switching readers. Never retry a denial.
    pub fn topic(&self, client: &Client<'_>) -> Result<Value> {
        let mut paths = ["topic", "topicDiscuss"];
        if !self.v3 && self.space.is_empty() {
            paths.reverse();
        }
        for path in paths {
            let request = client
                .http
                .get(format!("{GROUP}/course/{path}/{}/getTopic", self.key))
                .single()
                .send();
            let page = match request {
                Err(e) if unavailable(&e) => continue,
                other => other?,
            };
            require(page.status == 200, "NO_TOPIC", "讨论详情发生跳转。")?;
            let Ok(raw) = page.json() else { continue };
            if !accepted(&raw)? {
                continue;
            }
            if raw.get("datas").is_none() && raw.get("data").is_none() {
                continue;
            }
            let data = payload(&raw)?;
            return Ok(data.clone());
        }
        Err(err("NO_TOPIC", "没有读到可核实的课堂讨论。"))
    }
}

fn unavailable(e: &Problem) -> bool {
    e.code == "HTTP_ERROR" && matches!(int(&e.details["status"]), Some(404 | 405))
}

impl Target {
    pub fn bind(route: &Route, c: &Course, row: &Value, d: &Value, topic: &Value) -> Result<Self> {
        let aid = string(&row["id"]);
        check_scope(c, &aid, topic)?;
        let space = first(topic, &["bbsid", "bbsId"]);
        let number = first(topic, &["id", "topicId", "topic_id"]);
        if !valid_key(&space)
            || !is_id(&number)
            || number == "0"
            || !route.space.is_empty() && route.space != space
        {
            return Err(mismatch());
        }
        let target = Target {
            space,
            number,
            key: route.key.clone(),
        };
        target.check_topic(topic)?;
        for hint in [&row["_topic"], &d["topicId"], &d["topic_id"]] {
            let id = string(hint);
            if !matches!(id.as_str(), "" | "0") && id != target.number && id != target.key {
                return Err(mismatch());
            }
        }
        Ok(target)
    }
    pub fn check_topic(&self, topic: &Value) -> Result<()> {
        let aliases = [
            (&["uuid", "topicUUID", "topicUuid"][..], &self.key),
            (&["id", "topicId", "topic_id"][..], &self.number),
            (&["bbsid", "bbsId"][..], &self.space),
        ];
        for (keys, expected) in aliases {
            if first(topic, keys) != *expected {
                return Err(mismatch());
            }
            check_ids(topic, keys, expected)?;
        }
        if !topic["topicType"].is_null() && int(&topic["topicType"]) != Some(10) {
            return Err(mismatch());
        }
        Ok(())
    }
    pub fn editor(
        &self,
        client: &Client<'_>,
        c: &Course,
        aid: &str,
        v3: bool,
    ) -> Result<Option<Editor>> {
        let mut use_v3 = v3;
        // The old info endpoint may redirect to the matching v3 page. Inspect and rebuild the
        // single expected redirect instead of sending a session or referer to an arbitrary URL.
        for attempt in 0..2 {
            let page = if use_v3 {
                client
                    .http
                    .get(format!(
                        "{GROUP}/course/topic/v3/bbs/{}/{}/replysList",
                        self.space, self.key
                    ))
                    .query(&[("courseId", &c.id), ("classId", &c.class), ("cpi", &c.cpi)])
            } else {
                client
                    .http
                    .get(format!("{GROUP}/course/topicDiscuss/info"))
                    .query(&[
                        ("uuid", self.key.as_str()),
                        ("activeId", aid),
                        ("courseId", &c.id),
                        ("classId", &c.class),
                    ])
            }
            .single()
            .limit(2 * 1024 * 1024)
            .send();
            let page = match page {
                Err(e) if unavailable(&e) => {
                    use_v3 = !use_v3;
                    continue;
                }
                other => other?,
            };
            if (300..400).contains(&page.status) && !use_v3 && attempt == 0 {
                let location = page
                    .headers
                    .get("Location")
                    .and_then(|h| h.to_str().ok())
                    .ok_or_else(mismatch)?;
                let url = net::join(page.url.as_str(), location, false)?;
                let _ = Route::resolve(
                    c,
                    aid,
                    &json!({"topicV3Url":url.as_str(),"uuid":self.key,"bbsid":self.space}),
                )?;
                use_v3 = true;
                continue;
            }
            return match Editor::parse(&page, c, aid, &client.who.uid, self) {
                Err(e) if e.code == "NO_EDITOR" => Ok(None),
                result => result.map(Some),
            };
        }
        Ok(None)
    }
}
