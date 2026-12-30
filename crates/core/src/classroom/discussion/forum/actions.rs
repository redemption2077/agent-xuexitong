use super::*;

impl Listing {
    fn check_post(&self, revision: &str, title: &str, text: &str) -> Result<()> {
        let board = &self.board;
        require(
            board.revision == revision,
            "STALE",
            "讨论区或发布条件有变化，请重新读取。",
        )?;
        require(
            board.can_post && self.folder.is_empty(),
            "FORUM_READ_ONLY",
            "当前讨论区未开放学生发帖，或需到官方页面手动输入。",
        )?;
        check_text(title, 200)?;
        check_text(text, 3000)?;
        require(
            !title.contains('\n') && title.encode_utf16().count() <= 200,
            "INVALID_TEXT",
            "标题须为 200 字以内的单行文字。",
        )?;
        require(
            !self.items.iter().any(|row| {
                row.view["mine"] == true
                    && row.view["title"] == title
                    && row.view["summary"] == clean(&comment_text(text), 100)
            }),
            "DUPLICATE",
            "当前目录已有本人相同的话题。",
        )?;
        Ok(())
    }

    fn check_delete(&self, t: &Topic) -> Result<()> {
        require(
            self.complete && t.view["can_delete"] == true && t.view["mine"] == true,
            "FORUM_DELETE_DENIED",
            "只能删除本账号在当前完整目录中发布的普通话题。",
        )
    }
}
fn check_like(t: &Topic, liked: bool) -> Result<()> {
    require(
        t.view["can_like"] == true && t.view["liked"].as_bool() == Some(!liked),
        "FORUM_LIKE_DENIED",
        "当前点赞状态不明确、已是所选状态或讨论区已禁言。",
    )
}

impl Client<'_> {
    pub(crate) fn prepare_forum_post(&self, q: PrepareForumPost) -> Result {
        let list = Listing::load(self, &q.course, "")?;
        list.check_post(&q.revision, &q.title, &q.message)?;
        let c = &list.board.c;
        Preview {
            client: self,
            kind:"forum_post",
            ttl:TTL,
            target:json!(["forum_post",c.key]),
            label:label_for("发布课程话题",c,&json!({"title":q.title})),
            payload:json!({"deadline":now()+TTL,"course":c.key,"revision":q.revision,"title":q.title,"message":q.message}),
            display:json!({"title":q.title,"message":q.message,"visibility":"以本人身份发布到当前班级的课程讨论区。"}),
        }
        .save()
    }
    pub(crate) fn prepare_forum_reply(&self, q: PrepareForumReply) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let item = list.item(&q.topic_key)?;
        let c = &list.board.c;
        let thread = item.thread(
            self,
            &list.board,
            !q.reply_id.is_empty(),
            Some(&q.reply_revision),
        )?;
        check_text(
            &q.message,
            int(&thread.data["maximum"]).unwrap_or(3000) as usize,
        )?;
        let parent = thread.validate(&q.reply_revision, &q.reply_id, &q.message)?;
        Preview {
            client: self,
            kind: "forum_reply",
            ttl: TTL,
            target: json!(["forum_reply", c.key, q.topic_key, q.reply_id]),
            label: label_for("回复课程话题", c, &item.view),
            payload: json!({"deadline":now()+TTL,"course":c.key,"folder":q.folder,"topic_key":q.topic_key,
                "revision":item.view["revision"],"parent":q.reply_id,"message":q.message,
                "parent_hash":parent.map(|p|&p.fingerprint),"reply_revision":q.reply_revision}),
            display: json!({"topic":item.view,"message":q.message,"reply_to":parent.map(|p|&p.view),
                "visibility":"以本人身份回复，话题可见范围内的师生可能看到此发言。"}),
        }
        .save()
    }
    pub(crate) fn prepare_forum_delete(&self, q: PrepareForumDelete) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let item = list.item(&q.topic_key)?;
        match_revision(&item.view, &q.revision)?;
        list.check_delete(item)?;
        let c = &list.board.c;
        Preview {
            client:self,
            kind:"forum_delete",
            ttl:TTL,
            target:json!(["forum_delete",c.key,q.topic_key]),
            label:label_for("删除本人话题",c,&item.view),
            payload:json!({"deadline":now()+TTL,"course":c.key,"folder":q.folder,"topic_key":q.topic_key,"revision":q.revision,
                "replies":item.view["reply_count"]}),
            display:json!({"topic":item.view,"effect":"删除本人的整条话题，已有回复和附件可能一并无法查看。此操作可能无法撤销。"}),
        }
        .save()
    }
    pub(crate) fn prepare_forum_like(&self, q: PrepareForumLike) -> Result {
        let list = Listing::load(self, &q.course, &q.folder)?;
        let item = list.item(&q.topic_key)?;
        match_revision(&item.view, &q.revision)?;
        check_like(item, q.liked)?;
        let c = &list.board.c;
        Preview {
            client:self,
            kind:"forum_like",
            ttl:TTL,
            target:json!(["forum_like",c.key,q.topic_key]),
            label:label_for(if q.liked{"点赞课程话题"}else{"取消话题点赞"},c,&item.view),
            payload:json!({"deadline":now()+TTL,"course":c.key,"folder":q.folder,"topic_key":q.topic_key,"revision":q.revision,"liked":q.liked}),
            display:json!({"topic":item.view,"liked":q.liked,"effect":"在课程讨论区更新本人点赞状态，其他师生可能看到。"}),
        }
        .save()
    }

    fn forum_post(&self, list: &Listing, b: &Value) -> Result {
        let board = &list.board;
        let c = &board.c;
        let title = string(&b["title"]);
        let text = string(&b["message"]);
        list.check_post(&string(&b["revision"]), &title, &text)?;
        let uuid = nonce()?;
        let mut form = BTreeMap::from([
            ("topicTitle", encode_content(&title)),
            ("topicContent", encode_content(&text)),
            ("files_url", String::new()),
            ("files_attr", String::new()),
            ("bbsid", board.space.clone()),
            ("courseId", c.id.clone()),
            ("folder_uuid", String::new()),
            ("anonymous", String::new()),
            ("label", String::new()),
            ("tags", format!("classId{}", c.class)),
            ("urlToken", board.secret.clone()),
        ]);
        if board.rich {
            let body = format!(
                "<p>{}</p>",
                html_escape::encode_text(&text).replace('\n', "<br/>")
            );
            form.insert("isRichText", "1".into());
            form.insert("rtf_content", encode_content(&body));
            form.insert("sendNoticeToStu", "0".into());
        }
        valid_until(b)?;
        self.begin_write()?;
        let result = self
            .http
            .post(format!("{GROUP}/pc/topic/{}/addTopic", board.space))
            .query(&[("uuid", &uuid)])
            .header("Origin", GROUP)
            .header("Referer", board.entry.as_str())
            .header("X-Requested-With", "XMLHttpRequest")
            .form(&form)
            .single()
            .send();
        let raw = result.as_ref().ok().and_then(|r| r.json().ok());
        let reply = receipt(result)?;
        if reply == "rejected" {
            return Ok(readback(reply, false));
        }
        let after = Listing::load(self, &c.key, "")?;
        let found = after.items.iter().find(|row| {
            row.target.key == uuid
                && row.target.space == board.space
                && row.author == self.who.uid
                && row.view["scope"] == "本班"
                && !attachments(&row.raw)
                && !list
                    .items
                    .iter()
                    .any(|prior| prior.target.number == row.target.number)
                && same_text(&row.raw["title"], &title)
                && same_text(&row.raw["content"], &text)
        });
        let receipt_matches = raw.as_ref().is_none_or(|v| {
            [&v["objs"], &v["datas"]].iter().all(|data| {
                check_ids(data, &["uuid", "topicUUID"], &uuid).is_ok()
                    && check_ids(data, &["bbsid"], &board.space).is_ok()
                    && check_ids(data, &["create_puid"], &self.who.uid).is_ok()
            })
        });
        let pending = raw.is_some_and(|v| {
            truth(&v["status"]) && v["objs"].is_null() && string(&v["msg"]).contains("审核")
        });
        let mut output = readback(reply, found.is_some() && !pending && receipt_matches);
        if pending {
            output["message"] = json!("话题可能正在审核，暂未核实公开显示。请勿重复发布。");
        } else if let Some(row) = found
            && receipt_matches
        {
            output["topic_key"] = row.view["topic_key"].clone();
        }
        Ok(output)
    }

    pub(crate) fn commit_forum(&self, kind: &str, b: &Value) -> Result {
        valid_until(b)?;
        let path = string(&b["folder"]);
        let list = Listing::load(self, &string(&b["course"]), &path)?;
        if kind == "forum_post" {
            return self.forum_post(&list, b);
        }
        let t = list.item(&string(&b["topic_key"]))?;
        match_revision(&t.view, &string(&b["revision"]))?;
        let board = &list.board;
        let c = &board.c;
        valid_until(b)?;
        match kind {
            "forum_open" => self.forum_open(&list, t, b),
            "forum_reply" => {
                let parent = string(&b["parent"]);
                let message = string(&b["message"]);
                let revision = string(&b["reply_revision"]);
                let thread = t.thread(self, board, !parent.is_empty(), Some(&revision))?;
                check_text(
                    &message,
                    int(&thread.data["maximum"]).unwrap_or(3000) as usize,
                )?;
                let recipient = thread.validate(&revision, &parent, &message)?;
                require(
                    json!(recipient.map(|p| &p.fingerprint)) == b["parent_hash"],
                    "STALE",
                    "原回复或作者已经变化。",
                )?;
                valid_until(b)?;
                self.send_discussion_reply(c, &thread, &parent, &message, || {
                    t.thread(self, board, false, None)
                })
            }
            "forum_like" => {
                let liked = b["liked"].as_bool().ok_or_else(bad)?;
                check_like(t, liked)?;
                let action = if liked {
                    "addTopicPraise"
                } else {
                    "cancelTopicPraise"
                };
                valid_until(b)?;
                self.begin_write()?;
                let res = self
                    .http
                    .get(format!("{GROUP}/pc/praise/{}/{action}", t.target.key))
                    .header("Referer", board.entry.as_str())
                    .header("X-Requested-With", "XMLHttpRequest")
                    .single()
                    .send();
                let echoed = res
                    .as_ref()
                    .ok()
                    .and_then(|r| r.json().ok())
                    .map(|v| string(&v["datas"]["topicId"]))
                    .unwrap_or_default();
                let reply = receipt(res)?;
                if reply == "rejected" {
                    return Ok(readback(reply, false));
                }
                let updated = Listing::load(self, &c.key, &path)?;
                let row = updated.item(&string(&b["topic_key"]))?;
                let verified = (echoed.is_empty() || echoed == t.target.number)
                    && row.view["revision"] == t.view["revision"]
                    && row.author == t.author
                    && row.view["liked"] == liked;
                Ok(readback(reply, verified))
            }
            "forum_delete" => {
                list.check_delete(t)?;
                require(
                    b["replies"] == t.view["reply_count"],
                    "STALE",
                    "回复数量有变化，请重新核对删除影响。",
                )?;
                valid_until(b)?;
                self.begin_write()?;
                // The student listing uses a single non-redirecting GET for its delete control.
                let reply = receipt(
                    self.http
                        .get(format!(
                            "{GROUP}/pc/topic/{}/{}/deleteTopic",
                            board.space, t.target.key
                        ))
                        .query(&[(
                            "_t",
                            time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000,
                        )])
                        .header("Referer", board.entry.as_str())
                        .header("X-Requested-With", "XMLHttpRequest")
                        .single()
                        .send(),
                )?;
                if reply == "rejected" {
                    return Ok(readback(reply, false));
                }
                let after = Listing::load(self, &c.key, &path)?;
                let verified = reply == "accepted"
                    && after.complete
                    && after.board.space == board.space
                    && after.folder == list.folder
                    && after.omitted == list.omitted
                    && !after.items.iter().any(|row| {
                        row.target.key == t.target.key || row.target.number == t.target.number
                    })
                    && list
                        .items
                        .iter()
                        .filter(|old| old.target.key != t.target.key)
                        .all(|old| {
                            after.items.iter().any(|new| {
                                new.target.key == old.target.key
                                    && old.target.number == new.target.number
                            })
                        });
                let mut out = readback(reply, verified);
                if verified {
                    out["message"] =
                        json!("平台接受删除，已核实本人话题不在该目录的完整可见列表中。");
                }
                Ok(out)
            }
            _ => Err(bad()),
        }
    }
}

fn same_text(v: &Value, expected: &str) -> bool {
    let plain = string(v)
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("<br/>", "\n");
    plain == expected || dom::unescape(&plain) == expected
}
