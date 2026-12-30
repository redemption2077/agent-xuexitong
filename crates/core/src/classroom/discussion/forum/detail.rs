//! Full thread access is a separate, confirmed action: the official page may mark it read.
use super::*;

impl Topic {
    fn check_body(&self, board: &Board, body: &Value) -> Result<()> {
        require(
            body.is_object()
                && !removed(body)
                && flag(&body["visible"]) != Some(false)
                && !truth(&body["isHide"]),
            "FORUM_CHANGED",
            "话题已经删除或不可见。",
        )?;
        check_ids(body, &["courseId", "courseid"], &board.c.id)?;
        check_ids(body, &["classId", "clazzId", "clazzid"], &board.c.class)?;
        check_ids(body, &["uuid", "topicUuid", "topicUUID"], &self.target.key)?;
        check_ids(body, &["topic_id", "id", "topicId"], &self.target.number)?;
        check_ids(body, &["bbsId", "bbsid"], &board.space)?;
        check_ids(body, &["create_puid"], &self.author)?;
        check_ids(body, &["tags"], &string(&self.raw["tags"]))?;
        require(
            string(&body["uuid"]) == self.target.key
                && string(&body["id"]) == self.target.number
                && string(&body["bbsid"]) == board.space
                && matches!(string(&body["activeId"]).as_str(), "" | "0")
                && !matches!(int(&body["topicType"]), Some(10 | 20 | 25)),
            "FORUM_CHANGED",
            "话题、作者、分区或课程已改变。",
        )?;
        Ok(())
    }

    // Only the confirmed detail supplies a revision that can authorize a subsequent
    // fresh editor read. An invented key or an ordinary listing cannot mark a topic read.
    fn open_tag(&self, c: &Client<'_>, peers: bool) -> Result<String> {
        fingerprint(&(
            &c.scope,
            "forum-open",
            peers,
            &self.view["topic_key"],
            &self.view["revision"],
        ))
    }

    pub(super) fn thread(
        &self,
        client: &Client<'_>,
        board: &Board,
        include: bool,
        prior: Option<&str>,
    ) -> Result<Thread> {
        let mut opened = self.open_tag(client, include)?;
        if let Some(revision) = prior {
            let peers = self.open_tag(client, true)?;
            let (tag, data) = revision
                .split_once('.')
                .ok_or_else(|| err("STALE", "请先确认阅读话题。"))?;
            require(
                (tag == opened || tag == peers)
                    && data.len() == 64
                    && data.bytes().all(|b| b.is_ascii_hexdigit()),
                "STALE",
                "请先打开本人已核对的话题，引用同学发言还需确认查看同学回复。",
            )?;
            opened = tag.to_owned();
        }
        let c = &board.c;
        let target = Target {
            space: board.space.clone(),
            number: self.target.number.clone(),
            key: self.target.key.clone(),
        };
        let knowledge = dom::param(&board.entry, "knowledgeEnc")?.unwrap_or_default();
        let page = client
            .http
            .get(format!(
                "{GROUP}/course/topic/v3/bbs/{}/{}/replysList",
                board.space, target.key
            ))
            .query(&[
                ("courseId", c.id.as_str()),
                ("classId", &c.class),
                ("cpi", &c.cpi),
                ("ut", "s"),
                ("knowledgeEnc", &knowledge),
                ("isLearnSilver", if board.learning { "1" } else { "0" }),
            ])
            .header("Referer", board.entry.as_str())
            .single()
            .limit(2 * 1024 * 1024)
            .send()?;
        require(
            page.status == 200,
            "FORUM_CHANGED",
            "话题详情发生跳转，请在官方页面核对。",
        )?;
        let obj = editor::initializer(page.text()?)?;
        require(
            string(&obj["user"]["puid"]) == client.who.uid,
            "ACCOUNT_CHANGED",
            "讨论页账号不一致。",
        )?;
        require(
            string(&obj["circle"]["bbsid"]) == board.space
                && string(&obj["course"]["courseId"]) == c.id
                && string(&obj["course"]["classId"]) == c.class
                && (obj["isManager"].is_null() || flag(&obj["isManager"]) == Some(false))
                && matches!(string(&obj["activityInfo"]["activeId"]).as_str(), "" | "0"),
            "FORUM_CHANGED",
            "讨论页并非当前课程的学生端普通话题。",
        )?;
        self.check_body(board, &obj["topic"])?;
        let editor = Editor {
            token: access::token(&obj["urlToken"]),
            referer: page.url.to_string(),
            topic: obj["topic"].clone(),
            activity: Value::Null,
        };
        let detail = client
            .http
            .get(format!("{GROUP}/course/topic/{}/getTopic", target.key))
            .header("Referer", &editor.referer)
            .header("X-Requested-With", "XMLHttpRequest")
            .single()
            .send()?;
        require(detail.status == 200, "FORUM_CHANGED", "未能读取讨论全文。")?;
        let raw = detail.json()?;
        let body = payload(&raw)?;
        self.check_body(board, body)?;
        let mut policy = Policy::resolve(c, "0", body, &Value::Null, Some(&editor))?;
        let count = int(&body["myReplysCount"]).filter(|n| *n >= 0);
        let mut maximum = 3000;
        let mut attempts = None;
        for object in [body, &editor.topic] {
            let quote = quote_info(&object["quoteInfo"])?;
            let settings = quote_info(&quote["replySetting"])?;
            for source in [object, &settings, &object["replySetting"]] {
                for (key, mutate) in [
                    ("replyWordsLimit", 0),
                    ("replyWordsMax", 1),
                    ("replyTimesLimit", 2),
                ] {
                    if !source[key].is_null() {
                        match int(&source[key]) {
                            Some(0) => {}
                            Some(n) if n > 0 => match mutate {
                                0 => policy.minimum = policy.minimum.max(n),
                                1 => maximum = maximum.min(n),
                                _ => attempts = Some(attempts.map_or(n, |old: i64| old.min(n))),
                            },
                            _ => policy.writable = false,
                        }
                    }
                }
            }
        }
        let can_view = policy.allow == Some(true) || count.is_some_and(|n| n > 0);
        let mut replies = Replies::load(client, c, "0", &target, include, can_view, count)?;
        if policy.allow != Some(true) && replies.found() == 0 {
            replies.hide_class();
        }
        let writable = policy.writable
            && replies.own_complete
            && policy.minimum <= maximum
            && !board.banned
            && !board.prohibit_reply
            && !truth(&obj["circleExtend"]["sign_ban"])
            && !truth(&obj["circle"]["sign_ban"])
            && !truth(&obj["circle"]["prohibitReplyPasting"])
            && policy.deadline.is_none_or(|end| end > now() * 1000)
            && attempts.is_none_or(|limit| count.is_some_and(|n| n < limit));
        let plain = ["rtf_content", "text_content", "content"]
            .iter()
            .filter_map(|k| body[*k].as_str())
            .map(dom::plain)
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let content = redact(&clean(&plain, 60000));
        let mut data = self.view.clone();
        let checksum = fingerprint(&json!([
            opened,
            body["title"],
            body["content"],
            body["text_content"],
            body["rtf_content"],
            body["attachment"],
            body["content_imgs"],
            policy.allow,
            policy.minimum,
            maximum,
            attempts,
            policy.deadline,
            writable
        ]))?;
        data["revision"] = json!(format!("{opened}.{checksum}"));
        data["content_truncated"] =
            json!(plain.chars().count() > 60000 || content.chars().count() > 60000);
        data["content"] = json!(clean(&content, 60000));
        data["has_attachment"] = json!(attachments(body));
        data["minimum"] = json!(policy.minimum);
        data["maximum"] = json!(maximum);
        data["attempts_limit"] = json!(attempts);
        data["ends"] = json!(policy.deadline);
        data["writable"] = json!(writable);
        data["course"] = json!(c);
        data["activity"] = json!("0");
        data["include_class"] = json!(include);
        Ok(Thread {
            target,
            editor: Some(editor),
            data,
            replies,
        })
    }
}

impl Client<'_> {
    pub(crate) fn prepare_forum_open(&self, q: PrepareForumOpen) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let item = list.item(&q.topic_key)?;
        match_revision(&item.view, &q.revision)?;
        let c = &list.board.c;
        Preview {
            client: self,
            kind: "forum_open",
            ttl: TTL,
            target: json!(["forum_open", c.key, q.topic_key]),
            label: label_for("查看课程话题", c, &item.view),
            display: json!({"topic":item.view,"include_class":q.include_class,
                "effect":"打开全文可能产生平台阅读记录。只显示获准查看的回复，不发布内容。"}),
            payload: json!({"deadline":now()+TTL,"course":c.key,"folder":q.folder,"topic_key":q.topic_key,
                "revision":q.revision,"include_class":q.include_class}),
        }
        .save()
    }
    pub(super) fn forum_open(&self, list: &Listing, t: &Topic, b: &Value) -> Result {
        valid_until(b)?;
        self.begin_write()?;
        let thread = t.thread(self, &list.board, b["include_class"] == true, None)?;
        let mut data = thread.view();
        data["reply_revision"] = data["revision"].take();
        data["revision"] = t.view["revision"].clone();
        data.as_object_mut().ok_or_else(unknown)?.remove("activity");
        Ok(json!({"state":"opened","verified":false,"topic":data,
            "message":"已读取话题，平台可能记录本次阅读。是否标为已读请刷新讨论列表核对。"}))
    }
}
