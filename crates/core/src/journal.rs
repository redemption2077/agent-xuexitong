//! SQLite gives every process the same single-use action state. Only a claim reads the body.
use crate::{Core, auth::Client, common::*, net::Response, storage};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

const DB: &str = "rust-actions.sqlite3";

pub(crate) struct Preview<'a> {
    pub kind: &'static str,
    pub target: Value,
    pub label: String,
    pub payload: Value,
    pub display: Value,
    pub ttl: i64,
    pub client: &'a Client<'a>,
}

impl Core {
    pub(crate) fn transact<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let file = self.paths.root.join(DB);
        let _file = storage::private_rw(&file)?;
        let mut db = Connection::open(file)?;
        db.busy_timeout(std::time::Duration::from_secs(4))?;
        db.execute_batch("PRAGMA secure_delete=ON; PRAGMA trusted_schema=OFF;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS actions(
            ticket TEXT PRIMARY KEY,owner TEXT NOT NULL,scope TEXT NOT NULL,
            target TEXT NOT NULL,kind TEXT NOT NULL,label TEXT NOT NULL,
            issued INTEGER NOT NULL,expires INTEGER NOT NULL,state TEXT NOT NULL,
            body TEXT,result TEXT);
            CREATE INDEX IF NOT EXISTS by_target ON actions(owner,target,state);",
        )?;
        let t = now();
        tx.execute(
            "UPDATE actions SET state='expired',body=NULL WHERE state='pending' AND expires<=?1",
            [t],
        )?;
        tx.execute(
            "UPDATE actions SET state='uncertain',body=NULL WHERE state='running' AND issued<?1",
            [t - 1800],
        )?;
        tx.execute(
            "DELETE FROM actions WHERE issued<?1 AND state NOT IN('running','uncertain')",
            [t - 604800],
        )?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }
    /// Keep all receipts, including unresolved ones. Only unclaimed previews
    /// become invalid when the user replaces a login with the same identity.
    pub(crate) fn retire_previews(&self) -> Result<()> {
        if !self.paths.root.join(DB).try_exists()? {
            return Ok(());
        }
        self.transact(|tx| {
            tx.execute(
                "UPDATE actions SET state='expired',body=NULL WHERE state='pending'",
                [],
            )?;
            Ok(())
        })
    }
    pub(crate) fn clear_history(&self) -> Result<()> {
        if !self.paths.root.join(DB).try_exists()? {
            return Ok(());
        }
        self.transact(|tx| {
            let active = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM actions WHERE state='running')",
                [],
                |r| r.get::<_, bool>(0),
            )?;
            require(!active, "BUSY", "请等待正在执行的操作结束。")?;
            tx.execute("DELETE FROM actions", [])?;
            Ok(())
        })
    }
    /// Local CLI only, after the user has checked the platform record. Never replay.
    pub fn reviewed(&self, ticket: &str, target: &str) -> Result {
        if self.account_id().is_empty() {
            return self.account_core("")?.reviewed(ticket, target);
        }
        let _guard = self.lock_account()?;
        let owner = self.session()?.identity.owner()?;
        self.transact(|tx|{
            let count=tx.execute("UPDATE actions SET state='reviewed' WHERE ticket=?1 AND owner=?2 AND label=?3 AND state='uncertain'",params![ticket,owner,target])?;
            require(count==1,"NOT_UNCERTAIN","未找到对应的待核实记录。")?;
            Ok(json!({"state":"reviewed","replayed":false}))
        })
    }
}
/// Projection for the batch coordinator. Never copy action bodies into the batch log.
pub(crate) struct BatchBinding {
    pub label: String,
    pub dedup: String,
    pub expires: i64,
    pub seal: String,
}

impl Core {
    /// Also works after a session change. Only the private batch scope can match.
    pub(crate) fn discard_batch_children(&self, batch_id: &str) -> Result<()> {
        if !self.paths.root.join(DB).try_exists()? {
            return Ok(());
        }
        let prefix = format!("batch:{batch_id}:");
        self.transact(|tx| {
            tx.execute(
                "UPDATE actions SET state='cancelled', body=NULL
                 WHERE state='pending' AND substr(scope,1,length(?1))=?1",
                [prefix],
            )?;
            Ok(())
        })
    }
}

impl Client<'_> {
    fn identify_action(&self, data: &mut Value) {
        // Unscoped clients created directly by embedded callers and tests
        // point at the primary directory, regardless of the active selection.
        let primary = self
            .app
            .account_id()
            .is_empty()
            .then(|| self.app.account_core("primary").ok())
            .flatten();
        let profile = primary.as_ref().unwrap_or(self.app);
        data["account_id"] = json!(if profile.account_id().is_empty() {
            "primary"
        } else {
            profile.account_id()
        });
        data["account_name"] = json!(profile.account_name());
        data["account"] = json!(self.who.name);
        if data["action"]
            .as_str()
            .is_some_and(|kind| kind.starts_with("profile_"))
        {
            data["account_name"] = json!(crate::profile::safe_text(profile.account_name(), 40));
            data["account"] = json!(crate::profile::safe_text(&self.who.name, 60));
        }
    }

    // Keep content revisions and one-time location requests on the original
    // login scope. Only the action journal needs a narrower batch binding.
    fn ticket_scope(&self) -> &str {
        self.action_scope.as_deref().unwrap_or(&self.scope)
    }

    pub(crate) fn batch_binding(&self, ticket: &str) -> Result<BatchBinding> {
        self.app.transact(|tx| {
            let (label, target, kind, issued, expires, body) = tx
                .query_row(
                    "SELECT label,target,kind,issued,expires,body FROM actions
                 WHERE ticket=?1 AND owner=?2 AND scope=?3 AND state='pending'",
                    params![ticket, self.owner, self.ticket_scope()],
                    |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, i64>(3)?,
                            r.get::<_, i64>(4)?,
                            r.get::<_, String>(5)?,
                        ))
                    },
                )
                .optional()?
                .ok_or_else(|| err("NOT_PENDING", "账号、会话或预览已变化，请重新预览。"))?;
            require(
                (issued..expires).contains(&now()),
                "EXPIRED",
                "预览已过期。",
            )?;
            // A shared group answer has one destination even if multiple
            // members have permission to submit on its behalf.
            let mut dedup = fingerprint(&(&self.owner, &target))?;
            if kind == "group_submit" {
                let data: Value = serde_json::from_str(&body).map_err(|_| bad())?;
                if data["grouped"] == true {
                    let group = data["group_id"].as_str().ok_or_else(bad)?;
                    dedup = fingerprint(&("group", &target, id(group)?))?;
                }
            }
            let seal = fingerprint(&(
                self.ticket_scope(),
                ticket,
                &label,
                &target,
                kind,
                issued,
                expires,
                digest(body),
            ))?;
            Ok(BatchBinding {
                label,
                dedup,
                expires,
                seal,
            })
        })
    }
}

impl Preview<'_> {
    pub fn save(self) -> Result {
        let Self {
            kind,
            target,
            label,
            payload,
            display,
            ttl,
            client: c,
        } = self;
        require(
            !label.is_empty()
                && !label.contains(['\n', '\r'])
                && label == clean(&label, 512)
                && public(display.clone()) == display,
            "INVALID_PREVIEW",
            "对象或预览含有无法完整显示的字段。",
        )?;
        let body = payload.to_string();
        require(body.len() <= 1024 * 1024, "TOO_LARGE", "预览过大。")?;
        c.verify_generation()?;
        let target = fingerprint(&target)?;
        let now = now();
        let ticket = random_id()?;
        c.app.transact(|tx|{
            let blocked=tx.query_row("SELECT ticket FROM actions WHERE owner=?1 AND target=?2 AND state IN ('running','uncertain') LIMIT 1",params![c.owner,target],|r|r.get::<_,String>(0)).optional()?;
            if let Some(old)=blocked {return Err(err("CHECK_PREVIOUS","请先核实同一目标的历史记录。").with(json!({"ticket":old})));}
            tx.execute("UPDATE actions SET state='replaced',body=NULL WHERE owner=?1 AND target=?2 AND state='pending'",params![c.owner,target])?;
            tx.execute("INSERT INTO actions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'pending',?9,NULL)",
                params![ticket,c.owner,c.ticket_scope(),target,kind,label,now,now+ttl,body])?;
            Ok(())
        })?;
        let mut preview = json!({"state":"preview","ticket":ticket,"action":kind,"target":label,
            "valid_seconds":ttl,"preview":display,"instruction":"请核对账号、对象与内容，确认本人授权后执行一次。"});
        c.identify_action(&mut preview);
        Ok(preview)
    }
}
impl Client<'_> {
    pub fn actions(&self, ticket: &str) -> Result {
        self.app.transact(|tx|{
            let mut q=tx.prepare("SELECT ticket,kind,label,issued,expires,state,result FROM actions
                WHERE owner=?1 AND (?2='' OR ticket=?2) ORDER BY issued DESC,rowid DESC LIMIT 30")?;
            let rows=q.query_map(params![self.owner,ticket],|r|{
                let result=r.get::<_,Option<String>>(6)?.and_then(|s|serde_json::from_str::<Value>(&s).ok());
                Ok(json!({"ticket":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"label":r.get::<_,String>(2)?,
                    "issued":r.get::<_,i64>(3)?,"expires":r.get::<_,i64>(4)?,"state":r.get::<_,String>(5)?,"result":result}))
            })?.collect::<std::result::Result<Vec<_>,_>>()?;
            Ok(json!(rows))
        })
    }
    pub fn cancel(&self, ticket: &str) -> Result {
        self.app.transact(|tx|{
            let n=tx.execute("UPDATE actions SET state='cancelled',body=NULL WHERE ticket=?1 AND owner=?2 AND state='pending'",params![ticket,self.owner])?;
            require(n==1,"NOT_PENDING","只能取消尚未执行的预览。")?;
            Ok(json!({"state":"cancelled"}))
        })
    }
    fn claim(&self, ticket: &str, label: &str) -> Result<(String, Value)> {
        self.app.transact(|tx|{
            let row=tx.query_row("SELECT label,kind,body,state,issued,expires FROM actions WHERE ticket=?1 AND owner=?2 AND scope=?3",
                params![ticket,self.owner,self.ticket_scope()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,String>(3)?,r.get::<_,i64>(4)?,r.get::<_,i64>(5)?))).optional()?;
            let (expected,kind,body,state,issued,expires)=row.ok_or_else(||err("UNKNOWN_TICKET","当前账号和登录会话下找不到该预览。"))?;
            require(expected==label,"TARGET_CHANGED","对象必须和预览完全一致。")?;
            require(state=="pending"&&(issued..expires).contains(&now()),"NOT_PENDING","预览已失效或已使用。")?;
            let payload=serde_json::from_str(&body.ok_or_else(bad)?).map_err(|_|bad())?;
            tx.execute("UPDATE actions SET state='running',body=NULL WHERE ticket=?1",[ticket])?;
            Ok((kind,payload))
        })
    }
    pub fn confirm(&self, ticket: &str, label: &str) -> Result {
        let (kind, body) = self.claim(ticket, label)?;
        let result = match kind.as_str() {
            "draft" | "submit" | "quiz" => self.commit_work(&kind, &body),
            "message" | "message_reply" | "message_file" | "chat_read" => {
                self.commit_message(&kind, &body)
            }
            "chat_follow" => self.commit_chat_follow(&body),
            "chat_mute" | "chat_pin" | "chat_invite" | "chat_remove" | "message_recall" => {
                self.commit_im_control(&kind, &body)
            }
            "chat_create" | "chat_rename" => self.commit_chat_change(&kind, &body),
            #[cfg(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "ios",
                target_os = "android"
            ))]
            "window" | "study" => self.open_window(&kind, &body),
            "exam_open" | "exam_review_open" => {
                self.commit_exam_open(&body, kind == "exam_review_open")
            }
            "exam_start"
            | "exam_page"
            | "exam_save"
            | "exam_submit"
            | "exam_image_upload"
            | "exam_review_details" => self.commit_exam(&kind, &body),
            "poll" | "class_quiz" => self.commit_poll(&kind, &body),
            "class_form" => self.commit_class_form(&body),
            "buzz" => self.commit_buzz(&body),
            "liveclass" => self.commit_live_class(&body),
            "rating" => self.commit_rating(&body),
            "discussion" => self.commit_discussion(&body),
            "forum_open" | "forum_post" | "forum_reply" | "forum_like" | "forum_delete" => {
                self.commit_forum(&kind, &body)
            }
            "peer_review" => self.commit_peer_review(&body),
            "group_open" | "group_fill" | "group_submit" | "group_draft" | "group_join"
            | "group_create" => self.commit_group(&kind, &body),
            "checkin" => self.commit_checkin(&body),
            "profile_window" | "profile_bio" | "profile_avatar" | "profile_privacy" => {
                self.commit_profile(&kind, &body)
            }
            "drive_mkdir" | "drive_upload" | "drive_rename" | "drive_move" | "drive_trash"
            | "drive_restore" | "drive_purge" | "drive_pin" | "drive_share" => {
                self.commit_drive(&kind, &body)
            }
            "course_join"
            | "course_leave"
            | "course_pin"
            | "course_move"
            | "course_folder_create"
            | "course_folder_rename"
            | "course_archive" => self.commit_enrollment(&kind, &body),
            "notice" => self.commit_notice(&body),
            "cloud_notebook" | "cloud_note" => self.commit_cloud(&kind, &body),
            "community_follow" | "community_topic" | "community_reply" => {
                self.commit_community(&kind, &body)
            }
            _ => Err(err("UNKNOWN", "未知操作类型。")),
        };
        let mut result = match result {
            Ok(r)
                if matches!(
                    r["state"].as_str(),
                    Some(
                        "verified"
                            | "recorded"
                            | "uncertain"
                            | "accepted"
                            | "rejected"
                            | "opened"
                            | "stale"
                    )
                ) =>
            {
                r
            }
            Err(e) if !self.started.get() => {
                json!({"state":"stale","message":e.message,"code":e.code})
            }
            _ => {
                json!({"state":"uncertain","message":"操作可能已经生效。请核对平台记录，不要重复操作。","verified":false})
            }
        };
        let mut summary = json!({});
        if matches!(kind.as_str(), "draft" | "submit" | "quiz") {
            if result["verification"].is_null() {
                result["verification"] = json!("unverified");
                result["verified"] = json!(false);
                result["draft"] = json!(kind == "draft");
            }
            for key in [
                "response",
                "verification",
                "submission_recorded",
                "answers_matched",
                "draft",
            ] {
                summary[key] = result[key].clone();
            }
        }
        if kind == "exam_submit" || kind == "exam_save" {
            for k in [
                "submission_recorded",
                "answers_matched",
                "page_matched",
                "save_indicator",
                "server_saved",
            ] {
                if let Some(v) = result.get(k).filter(|v| v.is_boolean() || v.is_null()) {
                    summary[k] = v.clone();
                }
            }
        }
        for k in ["state", "message", "code", "verified", "window_id", "phase"] {
            if !result[k].is_null() {
                summary[k] = result[k].clone();
            }
        }
        // Preserve the two facts, never the original platform body or attendance details.
        if result["code"] == "RECEIPT_CONFLICT" {
            summary["response"] = json!("rejected");
            summary["personal_record"] = json!(true);
        }
        self.app
            .transact(|tx| {
                let n = tx.execute(
                    "UPDATE actions SET state=?1,result=?2 WHERE ticket=?3 AND state='running'",
                    params![string(&result["state"]), summary.to_string(), ticket],
                )?;
                require(n == 1, "UNCERTAIN", "操作记录写入异常，请核实结果。")
            })
            .map_err(|_| {
                err(
                    "UNCERTAIN",
                    "结果未能写入本机记录。请核实平台状态，勿重复执行。",
                )
            })?;
        result["ticket"] = json!(ticket);
        result["action"] = json!(kind);
        result["target"] = json!(label);
        self.identify_action(&mut result);
        Ok(result)
    }
}
pub(crate) fn receipt(response: Result<Response>) -> Result<&'static str> {
    match response {
        Ok(r) if r.status == 200 => Ok(parse_receipt(r.text().unwrap_or_default())),
        Err(e) if e.fatal() => Err(e),
        _ => Ok("uncertain"),
    }
}
fn parse_receipt(s: &str) -> &'static str {
    let success = |s: &str| {
        matches!(
            s,
            "success" | "操作成功" | "提交成功" | "保存成功" | "暂存成功" | "签到成功" | "已签到"
        )
    };
    if success(s.trim()) {
        return "accepted";
    }
    let Ok(v) = serde_json::from_str::<Value>(s) else {
        return "uncertain";
    };
    let flags = [&v["success"], &v["result"], &v["status"]];
    let message = first(&v, &["msg", "message"]).trim().to_lowercase();
    if flags
        .iter()
        .any(|v| matches!(string(v).as_str(), "0" | "false"))
        || [
            "unsuccess",
            "fail",
            "error",
            "失败",
            "未成功",
            "不成功",
            "无此",
            "拒绝",
            "超时",
            "截止",
            "错误",
        ]
        .iter()
        .any(|s| message.contains(s))
    {
        "rejected"
    } else if flags.iter().any(|v| truth(v)) || success(&message) {
        "accepted"
    } else {
        "uncertain"
    }
}
pub(crate) fn readback(reply: &str, verified: bool) -> Value {
    personal_readback(reply, verified, verified)
}

/// A personal record can prove the current state without identifying the request
/// that created it. A concurrent submission must never override an explicit refusal.
pub(crate) fn personal_readback(reply: &str, recorded: bool, matches: bool) -> Value {
    if recorded && reply == "rejected" {
        return json!({"state":"uncertain","verified":false,"response":reply,
            "code":"RECEIPT_CONFLICT","personal_record":true,
            "message":"平台拒绝了本次请求，但已查到本人记录。无法确认记录来自本次操作，请核对，勿重复提交。"});
    }
    let verified = recorded && matches;
    let state = if verified {
        "verified"
    } else if reply == "rejected" {
        "rejected"
    } else {
        "uncertain"
    };
    json!({"state":state,"verified":verified,"response":reply,"message":match state{
        "verified"=>"平台已记录本人操作。","rejected"=>"平台拒绝了操作。",_=>"未能核实平台记录，请勿重复操作。"
    }})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn acknowledgements_are_not_verification() {
        assert_eq!(
            parse_receipt(r#"{"success":true,"msg":"操作失败"}"#),
            "rejected"
        );
        assert_eq!(parse_receipt("<html>提交成功</html>"), "uncertain");
        assert_eq!(readback("accepted", false)["state"], "uncertain");
        assert_eq!(readback("uncertain", true)["state"], "verified");
        assert_eq!(readback("rejected", false)["state"], "rejected");
        assert_eq!(readback("rejected", true)["state"], "uncertain");
        assert_eq!(
            personal_readback("rejected", true, false)["response"],
            "rejected"
        );
        assert_eq!(
            personal_readback("accepted", true, false)["verified"],
            false
        );
    }

    #[test]
    fn refusal_and_concurrent_personal_record_are_kept_separate() {
        use crate::{
            Core,
            demo::Campus,
            net::{Stream, Wire},
        };
        use std::{
            io::Cursor,
            sync::{Arc, atomic::Ordering::SeqCst},
        };
        struct Refusal(Arc<Campus>);
        impl Wire for Refusal {
            fn exchange(&self, req: reqwest::blocking::Request) -> Result<Stream> {
                let refused = matches!(
                    req.url().path(),
                    "/pptSign/stuSignajax" | "/v2/apis/answer/stuAnswer"
                );
                let mut stream = self.0.exchange(req)?;
                if refused {
                    // The demo has a new record, as if another client just participated.
                    stream.body = Box::new(Cursor::new(r#"{"result":0,"msg":"拒绝本次请求"}"#));
                }
                Ok(stream)
            }
        }
        for (tool, id, read) in [
            ("prepare_checkin", "50", "checkin_info"),
            ("prepare_buzz", "65", "buzz"),
        ] {
            let (mut app, campus) = Core::simulated().unwrap();
            app.fixture = Some(Arc::new(Refusal(campus.clone())));
            let args = json!({"course":"11:21","activity_id":id});
            let p = app.call(tool, args.clone());
            assert_eq!(p["ok"], true, "{p}");
            let confirm = json!({"ticket":p["data"]["ticket"],"target":p["data"]["target"]});
            let result = app.call("confirm", confirm.clone());
            assert_eq!(result["error"]["code"], "UNCERTAIN", "{result}");
            let data = &result["data"];
            assert_eq!(data["verified"], false);
            assert_eq!(data["response"], "rejected");
            assert_eq!(data["personal_record"], true);
            assert_eq!(app.call(read, args)["data"]["participated"], true);
            let log = app.call("actions", json!({"ticket":confirm["ticket"]}));
            let saved = &log["data"][0]["result"];
            assert_eq!(saved["code"], "RECEIPT_CONFLICT");
            assert_eq!(saved["response"], "rejected");
            assert_eq!(saved["personal_record"], true);
            assert!(saved["record"].is_null());
            assert_eq!(app.call("confirm", confirm)["error"]["code"], "NOT_PENDING");
            assert_eq!(campus.writes.load(SeqCst), 1);
        }
    }
}
