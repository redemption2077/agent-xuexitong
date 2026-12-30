use super::*;
const MAX_PAGES: usize = 15;
const MAX_ROWS: usize = 600;

impl Board {
    fn tags(&self) -> String {
        format!(
            "classId0000001,classId{},courseId{}",
            self.c.class, self.c.id
        )
    }
    pub(super) fn audience(&self, tag: &str) -> Option<&'static str> {
        if tag == format!("classId{}", self.c.class) {
            Some("本班")
        } else if tag == "classId0000001" || tag == format!("courseId{}", self.c.id) {
            Some("全课")
        } else {
            None
        }
    }
    fn page(
        &self,
        client: &Client<'_>,
        folder: &str,
        page: usize,
        last: &str,
        aux: &str,
    ) -> Result {
        let action = if page == 0 {
            "getTopTopicList"
        } else {
            "getTopicList"
        };
        let mut args = BTreeMap::from([
            ("folder_uuid", folder),
            ("courseId", &self.c.id),
            ("isSetTop", ""),
            ("learnSilverStartTime", &self.period[0]),
            ("learnSilverEndTime", &self.period[1]),
        ]);
        let number = page.to_string();
        if page > 0 {
            args.extend([
                ("page", number.as_str()),
                ("pageSize", "20"),
                ("kw", ""),
                ("selectedStartTime", ""),
                ("selectedEndTime", ""),
                ("selectedType", "0"),
                ("lastAuxValue", aux),
            ]);
            if !last.is_empty() {
                args.insert("last_reply_time", last);
            }
        }
        let response = client
            .http
            .post(format!("{GROUP}/course/topic/{}/{action}", self.space))
            .query(&args)
            .header("Referer", self.entry.as_str())
            .header("Origin", GROUP)
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&[("tags", self.tags())])
            .single()
            .send()?;
        require(
            response.status == 200,
            "FORUM_UNAVAILABLE",
            "话题列表发生跳转。",
        )?;
        let raw = response.json()?;
        ok(&raw)?;
        check_ids(&raw, &["bbsid", "bbsId"], &self.space)?;
        check_ids(&raw, &["courseId", "courseid"], &self.c.id)?;
        check_ids(&raw, &["classId", "clazzid"], &self.c.class)?;
        require(
            raw["datas"].is_array(),
            "FORUM_UNAVAILABLE",
            "未能核实讨论列表。",
        )?;
        Ok(raw)
    }

    fn folders(&self, raw: &Value, path: &str) -> Result<Vec<(String, Value)>> {
        if raw["folder_list"].is_null() {
            return Ok(Vec::new());
        }
        let mut folders = Vec::new();
        let mut seen = BTreeSet::new();
        for row in raw["folder_list"].as_array().ok_or_else(unknown)? {
            let key = string(&row["folder_uuid"]);
            let Some(scope) = self.audience(&string(&row["ftag"])) else {
                continue;
            };
            require(
                valid(&key) && seen.insert(key.clone()),
                "FORUM_CHANGED",
                "讨论目录编号重复或无效。",
            )?;
            let marker = fingerprint(&(&self.revision, &key))?;
            let folder = if path.is_empty() {
                marker
            } else {
                format!("{path}/{marker}")
            };
            folders.push((
                key,
                json!({"folder":folder,"name":comment_text(&string(&row["name"])),"scope":scope}),
            ));
        }
        Ok(folders)
    }

    fn item(
        &self,
        client: &Client<'_>,
        row: &Value,
        pinned: bool,
        path: &str,
        follows: &BTreeSet<String>,
    ) -> Result<Option<Topic>> {
        if removed(row)
            || truth(&row["isHide"])
            || flag(&row["visible"]) == Some(false)
            || matches!(int(&row["topicType"]), Some(10 | 20 | 25))
            || !matches!(string(&row["activeId"]).as_str(), "" | "0")
        {
            return Ok(None);
        }
        let Some(scope) = self.audience(&string(&row["tags"])) else {
            return Ok(None);
        };
        check_ids(row, &["bbsid", "bbsId"], &self.space)?;
        check_ids(row, &["courseId", "courseid", "course_id"], &self.c.id)?;
        check_ids(row, &["clazzId", "classId", "clazzid"], &self.c.class)?;
        let key = string(&row["uuid"]);
        let number = string(&row["id"]);
        let author = string(&row["create_puid"]);
        require(
            valid(&key) && is_id(&number) && number != "0",
            "FORUM_CHANGED",
            "无法唯一定位话题。",
        )?;
        check_ids(row, &["topicId", "topic_id"], &number)?;
        check_ids(row, &["topicUUID", "topicUuid"], &key)?;
        let external = fingerprint(&(&client.scope, &self.c.key, &self.space, &key, &number))?;
        let follow_key = fingerprint(&(&client.owner, &self.c.key, &self.space, &key, &number))?;
        let created = int(&row["create_time"]);
        let mine = author == client.who.uid;
        let read = match int(&row["topicReadTime"]) {
            Some(n) if n > 0 => Some(true),
            _ if created
                .zip(self.last_visit)
                .is_some_and(|(a, b)| b > 0 && a > b) =>
            {
                Some(false)
            }
            _ => None,
        };
        let liked = flag(&row["isPraise"]);
        let title = clean(&comment_text(&string(&row["title"])), 200);
        let summary = clean(&comment_text(&string(&row["content"])), 100);
        let revision = fingerprint(&json!([
            self.revision,
            path,
            external,
            author,
            row["tags"],
            row["title"],
            row["content"],
            row["create_time"],
            row["attachment"],
            row["content_imgs"],
            row["topicType"],
            row["lock_reply"]
        ]))?;
        let replies = int(&row["reply_count"]).filter(|n| *n >= 0);
        let view = json!({"topic_key":external,"folder":path,"revision":revision,"title":if title.is_empty(){"未命名话题"}else{&title},
            "summary":summary,"scope":scope,"time":display_time(&row["create_time"]),"mine":mine,"read":read,
            "pinned":pinned||truth(&row["top"]),"featured":truth(&row["choice"]),"has_attachment":attachments(row),
            "reply_count":replies,"replied":int(&row["topicReplyTime"]).map(|v|v>0),
            "unread_replies":int(&row["replyUnreadCount"]).filter(|n|*n>=0),
            "praise_count":int(&row["praise_count"]).filter(|n|*n>=0),"liked":liked,
            "following_local":follows.contains(&follow_key),"can_like":liked.is_some()&&!self.banned,
            "can_delete":mine && !self.banned && replies.is_some()});
        Ok(Some(Topic {
            target: Target {
                space: self.space.clone(),
                number,
                key,
            },
            author,
            view,
            raw: row.clone(),
            follow_key,
        }))
    }
}

impl Listing {
    pub(super) fn load(client: &Client<'_>, course: &str, path: &str) -> Result<Self> {
        let board = Board::open(client, client.course(course)?)?;
        let follows = client
            .app
            .paths
            .get::<BTreeSet<String>>(FOLLOWS)?
            .unwrap_or_default();
        let mut folder = String::new();
        let mut prefix = String::new();
        if !path.is_empty() {
            require(
                path.len() <= 4 * 65 && path.split('/').count() <= 4,
                "INVALID_INPUT",
                "仅支持四层以内的讨论目录。",
            )?;
            for part in path.split('/') {
                require(
                    part.len() == 64 && part.bytes().all(|b| b.is_ascii_hexdigit()),
                    "INVALID_INPUT",
                    "目录编号无效。",
                )?;
                let raw = board.page(client, &folder, 1, "", "")?;
                let entries = board.folders(&raw, &prefix)?;
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(part);
                folder = entries
                    .into_iter()
                    .find(|(_, v)| v["folder"] == prefix)
                    .ok_or_else(|| err("FORUM_CHANGED", "当前目录在本课程中不可见。"))?
                    .0;
            }
        }
        let mut items = vec![];
        let mut folders = vec![];
        let mut omitted = 0;
        let mut complete = false;
        let mut ids = BTreeMap::new();
        let mut uuids = BTreeMap::new();
        let mut cursors = BTreeSet::new();
        let (mut last, mut aux) = (String::new(), String::new());
        for page in 0..=MAX_PAGES {
            if page > 1 {
                client.pause(120);
            }
            let raw = board.page(client, &folder, page, &last, &aux)?;
            if page == 1 {
                folders = board
                    .folders(&raw, path)?
                    .into_iter()
                    .map(|(_, row)| row)
                    .collect();
            }
            let rows = raw["datas"].as_array().ok_or_else(unknown)?;
            require(rows.len() <= MAX_ROWS, "TOO_LARGE", "讨论列表过长。")?;
            for row in rows {
                let Some(item) = board.item(client, row, page == 0, path, &follows)? else {
                    omitted += 1;
                    continue;
                };
                let previous = ids.insert(item.target.number.clone(), item.target.key.clone());
                let prior = uuids.insert(item.target.key.clone(), item.view["revision"].clone());
                if previous.is_some() || prior.is_some() {
                    require(
                        previous.as_ref() == Some(&item.target.key)
                            && prior.as_ref() == Some(&item.view["revision"]),
                        "FORUM_CHANGED",
                        "话题列表存在相互冲突的记录。",
                    )?;
                    continue;
                }
                items.push(item);
            }
            if page == 0 {
                continue;
            }
            if truth(&raw["poff"]["lastPage"]) {
                complete = true;
                break;
            }
            last = string(&raw["poff"]["lastValue"]);
            aux = string(&raw["poff"]["lastAuxValue"]);
            if rows.is_empty()
                || items.len() >= MAX_ROWS
                || !is_id(&last)
                || aux.len() > 512
                || !cursors.insert((last.clone(), aux.clone()))
            {
                break;
            }
        }
        if !complete {
            for item in &mut items {
                item.view["can_delete"] = json!(false);
            }
        }
        Ok(Self {
            board,
            folder,
            items,
            folders,
            complete,
            omitted,
        })
    }
}
