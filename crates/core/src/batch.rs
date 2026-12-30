//! The batch log references the existing per-account action journals.
//! A child ticket is usable only in its batch-specific login scope. Persist the
//! claim before any send, so a dead process never leaves a retryable batch.
use crate::{
    Access, Client, Core,
    catalog::{self, Command},
    common::*,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
};

const LOG: &str = "rust-batches.json";
const LOCK: &str = "batch.lock";
const MAX_ITEMS: usize = 20;
const MAX_PENDING: usize = 20;
const MAX_HISTORY: usize = 30;
const MAX_OUTPUT: usize = 4 * 1024 * 1024;

// Explicit lists keep new tools and host-wide commands out until reviewed.
pub(crate) const READS: &[&str] = &[
    "status",
    "profile",
    "courses",
    "term",
    "schedule",
    "notices",
    "announcements",
    "exams",
    "mistakes",
    "classroom",
    "pick",
    "buzz",
    "rating",
    "discussion",
    "group_task",
    "class_quiz",
    "activities",
    "homework",
    "deadlines",
    "grades",
    "brief",
    "materials",
    "drive",
    "chapters",
    "tasks",
    "progress",
    "attendance",
    "checkin_info",
    "poll",
    "chats",
    "messages",
    "chat_group",
    "message_search",
    "message_receipt",
    "course_library",
    "course_info",
    "course_forum",
    "study_plans",
    "study_plan_chapter",
    "course_graph",
    "ai_practice",
    "work_review",
    "peer_reviews",
    "review_set",
    "message_bookmarks",
    "offline_bookmarks",
    "live_classes",
    "live_class",
    "agenda",
    "planner_events",
    "planner_reminders",
    "notice_inbox",
    "notice_reminders",
    "course_bulletins",
    "exam_result",
    "drive_search",
    "drive_trash",
    "drive_quota",
    "course_insights",
    "learning_records",
    "class_points",
    "score_distribution",
    "class_form",
    "notes",
    "cloud_notebooks",
    "cloud_notes",
    "offline_files",
    "bookshelf",
    "places",
    "inbox",
];
pub(crate) const WRITES: &[&str] = &[
    "prepare_checkin",
    "prepare_poll",
    "prepare_class_quiz",
    "prepare_class_form",
    "prepare_rating",
    "prepare_buzz",
    "prepare_discussion",
    "prepare_homework",
    "prepare_quiz",
    "prepare_group_submit",
];

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Item {
    /// 从 accounts 取得的本机账号编号，必填。不能代入当前账号或通配符。
    #[schemars(length(min = 1, max = 26))]
    account_id: String,
    /// 单项工具名，使用原名，不加 ax_ 前缀。
    tool: String,
    /// 该工具的原始参数对象，不能再指定 account_id。
    args: Map<String, Value>,
}

impl Item {
    fn decode(&self, write: bool) -> Result<Command> {
        if !crate::valid_account_id(&self.account_id) || self.args.contains_key("account_id") {
            return Err(bad());
        }
        let (allow, access) = if write {
            (WRITES, Access::Preview)
        } else {
            (READS, Access::Read)
        };
        require(
            allow.contains(&self.tool.as_str()) && crate::account_scoped(&self.tool),
            "BATCH_TOOL",
            "该工具不在本次批量操作允许的范围内。",
        )?;
        let (spec, cmd) = catalog::decode(&self.tool, Value::Object(self.args.clone()))?;
        require(
            spec.access == access,
            "BATCH_TOOL",
            "不支持该工具的访问类型。",
        )?;
        Ok(cmd)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum State {
    Pending,
    Running,
    Completed,
    Partial,
    Failed,
    Uncertain,
    Cancelled,
    Expired,
    Verified,
    Recorded,
    Accepted,
    Rejected,
    Stale,
    Skipped,
}
use State::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    account_id: String,
    tool: String,
    status: State,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    ticket: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    seal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    // Preview text, account names, detailed results and errors are response-only.
    #[serde(skip)]
    extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    batch_id: String,
    issued_at: i64,
    expires_at: i64,
    status: State,
    items: Vec<Entry>,
}

impl Entry {
    fn view(&self, index: usize) -> Value {
        let mut data = self.extra.clone();
        data.insert("index".into(), json!(index));
        data.insert("account_id".into(), json!(self.account_id));
        data.insert("tool".into(), json!(self.tool));
        data.insert("status".into(), json!(self.status));
        if let Some(code) = &self.code {
            data.entry("error").or_insert(json!({"code":code}));
        }
        Value::Object(data)
    }

    fn fail(&mut self, status: State, problem: Problem) {
        self.status = status;
        self.code = Some(problem.code.to_owned());
        self.extra.insert("error".into(), json!(problem));
    }

    fn client<'a>(
        &self,
        profile: &'a Core,
        id: &str,
        index: usize,
        online: bool,
    ) -> Result<Client<'a>> {
        let mut c = Client::connect(profile, online)?;
        // A normal confirm obtains only the original login scope and cannot
        // consume a batch child even if the ticket appears in local actions.
        let key = fingerprint(&(
            &c.scope,
            &self.account_id,
            profile.account_name(),
            &self.tool,
            index,
        ))?;
        c.action_scope = Some(format!("batch:{id}:{key}"));
        Ok(c)
    }

    fn prepare(
        &mut self,
        profile: &Core,
        id: &str,
        index: usize,
        cmd: Command,
        seen: &mut BTreeSet<String>,
    ) -> Result<i64> {
        let c = self.client(profile, id, index, true)?;
        let mut preview = c.execute(cmd)?;
        c.verify_generation()?;
        require(
            preview["state"] == "preview" && preview["preview"].is_object(),
            "INVALID_PREVIEW",
            "没有可确认的完整预览。",
        )?;
        self.ticket = string(&preview["ticket"]);
        let binding = c.batch_binding(&self.ticket)?;
        require(
            preview["target"] == binding.label,
            "TARGET_CHANGED",
            "操作对象已变化。",
        )?;
        require(
            seen.insert(binding.dedup),
            "DUPLICATE",
            "同一次批量操作不能对同一账号或小组的同一目标重复提交。",
        )?;
        self.seal = binding.seal;
        preview.as_object_mut().ok_or_else(bad)?.remove("ticket");
        preview["instruction"] = json!("仅可随所在批次一次确认。");
        require(
            public(preview.clone()) == preview,
            "INVALID_PREVIEW",
            "无法完整显示预览。",
        )?;
        self.extra.insert("preview".into(), preview);
        Ok(binding.expires)
    }

    fn check(&self, c: &Client<'_>) -> Result<String> {
        let current = c.batch_binding(&self.ticket)?;
        require(
            current.seal == self.seal,
            "TARGET_CHANGED",
            "预览内容已变化。",
        )?;
        Ok(current.label)
    }

    fn execute(&mut self, profile: &Core, id: &str, index: usize, validity: std::ops::Range<i64>) {
        let mut attempted = false;
        let result = (|| {
            let mut c = self.client(profile, id, index, true)?;
            let label = self.check(&c)?;
            require(validity.contains(&now()), "EXPIRED", "批次已过期。")?;
            c.action_validity = Some(validity);
            let result = c.confirm(&self.ticket, &label);
            attempted = c.started.get();
            c.verify_generation()?;
            result
        })();
        match result {
            Ok(mut result) => {
                self.status = match result["state"].as_str() {
                    Some("verified") => Verified,
                    Some("recorded") => Recorded,
                    Some("accepted") => Accepted,
                    Some("rejected") => Rejected,
                    Some("stale") if result["code"] == "EXPIRED" => Expired,
                    Some("stale") => Stale,
                    _ => Uncertain,
                };
                if self.status == Uncertain {
                    self.code = match result["verification"].as_str() {
                        Some("mismatch") => Some("ANSWER_MISMATCH".into()),
                        Some("accepted") => Some("ACK_ONLY".into()),
                        _ => None,
                    };
                }
                if let Some(m) = result.as_object_mut() {
                    m.remove("ticket");
                }
                self.extra.insert("result".into(), result);
            }
            Err(_) if attempted => self.fail(
                Uncertain,
                err("UNCERTAIN", "请核对平台记录，不要重复操作。"),
            ),
            Err(e) => self.fail(if e.code == "EXPIRED" { Expired } else { Failed }, e),
        }
    }
}

// A concurrent process launch may briefly inherit a duplicate descriptor
// before exec. Release the lock explicitly when this operation finishes.
struct Guard(File);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

// Keep all participating accounts locked, in stable order, from preflight
// through the last receipt. Lock acquisition is nonblocking across processes.
struct Profiles(BTreeMap<String, Result<(Core, Guard)>>);
impl Profiles {
    fn new(root: &Core, batch: &Batch) -> Self {
        let ids = batch
            .items
            .iter()
            .map(|i| &i.account_id)
            .collect::<BTreeSet<_>>();
        Self(
            ids.into_iter()
                .map(|id| {
                    let profile = root.account_core(id).and_then(|c| {
                        let lock = c.lock_account()?;
                        Ok((c, Guard(lock)))
                    });
                    (id.clone(), profile)
                })
                .collect(),
        )
    }
    fn get(&self, entry: &Entry) -> Result<&Core> {
        self.0
            .get(&entry.account_id)
            .ok_or_else(bad)?
            .as_ref()
            .map(|v| &v.0)
            .map_err(Clone::clone)
    }
    fn discard(&self, batch: &Batch) {
        // Authorization is already gone even if a removed profile or I/O
        // failure prevents early cleanup. The journal also expires each body.
        for (profile, _) in self.0.values().flatten() {
            let _ = profile.discard_batch_children(&batch.batch_id);
        }
    }
}

impl Batch {
    fn view(&self) -> Value {
        let items = self
            .items
            .iter()
            .enumerate()
            .map(|(i, e)| e.view(i))
            .collect::<Vec<_>>();
        json!({"batch_id":self.batch_id, "issued_at":self.issued_at,
            "expires_at":self.expires_at, "status":self.status, "items":items})
    }

    fn target(&self) -> Result<String> {
        // Every owner/session, child body, label, time and position is sealed.
        Ok(format!(
            "确认 {} 项 · {}",
            self.items.len(),
            fingerprint(self)?
        ))
    }

    fn close(&mut self, status: State, remaining: State) {
        self.status = status;
        for item in &mut self.items {
            if item.status == Pending {
                item.status = remaining;
            } else if item.status == Running {
                item.status = Uncertain;
            }
            item.ticket.clear();
            item.seal.clear();
        }
    }

    fn summary(&self) -> State {
        if self.items.iter().any(|e| e.status == Uncertain) {
            return Uncertain;
        }
        match self
            .items
            .iter()
            .filter(|e| matches!(e.status, Verified | Recorded | Accepted))
            .count()
        {
            0 => Failed,
            n if n == self.items.len() => Completed,
            _ => Partial,
        }
    }
}

impl Core {
    pub(crate) fn batch_call(&self, name: &str, args: Value) -> Value {
        let data = match self.batch_run(name, args) {
            Ok(data) => data,
            Err(e) => return e.response(),
        };
        if matches!(name, "batch_prepare" | "batch_confirm" | "batch_read") {
            let e = match data["status"].as_str() {
                Some("failed") => Some(err("BATCH_FAILED", "批次未完成，请逐项核对回执。")),
                Some("partial") if name != "batch_read" => {
                    Some(err("BATCH_PARTIAL", "仅部分操作完成，请逐项核对回执。"))
                }
                Some("uncertain") => Some(err(
                    "BATCH_UNCERTAIN",
                    "有操作未能核实。请先检查平台记录，勿重复执行。",
                )),
                _ => None,
            };
            if let Some(problem) = e {
                return public(json!({"ok":false,"error":problem,"data":data}));
            }
        }
        public(json!({"ok":true,"data":data}))
    }

    fn batch_run(&self, name: &str, args: Value) -> Result {
        let (_, cmd) = catalog::decode(name, args)?;
        if let Command::BatchRead(q) = cmd {
            validate(&q.items, false)?;
            return self.batch_read(q.items);
        }
        let readonly = matches!(cmd, Command::BatchStatus(_));
        let guard = if readonly && !self.paths.root().join(LOCK).try_exists()? {
            None
        } else {
            match self.paths.lock(LOCK) {
                Ok(guard) => Some(Guard(guard)),
                Err(e) if e.code == "BUSY" && readonly => None,
                Err(e) => return Err(e),
            }
        };
        let mut log: Vec<Batch> = self.paths.get(LOG)?.unwrap_or_default();
        if log.iter().any(|b| {
            !(1..=MAX_ITEMS).contains(&b.items.len())
                || b.items.iter().any(|i| {
                    !crate::valid_account_id(&i.account_id) || !WRITES.contains(&i.tool.as_str())
                })
        }) {
            return Err(err("BAD_STATE", "本机批次记录格式无效。"));
        }
        if guard.is_some() {
            self.recover_batches(&mut log, readonly)?;
        }
        match cmd {
            Command::BatchPrepare(q) => self.batch_prepare(&mut log, q.items),
            Command::BatchConfirm(q) => self.batch_finish(&mut log, &q.batch_id, Some(&q.target)),
            Command::BatchCancel(q) => self.batch_finish(&mut log, &q.batch_id, None),
            Command::BatchStatus(q) if q.batch_id.is_empty() => {
                Ok(json!({"items":log.iter().map(Batch::view).collect::<Vec<_>>() }))
            }
            Command::BatchStatus(q) => Ok(log[find(&log, &q.batch_id)?].view()),
            _ => Err(bad()),
        }
    }

    fn recover_batches(&self, log: &mut Vec<Batch>, readonly: bool) -> Result<()> {
        let mut changed = false;
        let t = now();
        for batch in log.iter_mut() {
            match batch.status {
                // We own the global lock. Any remaining running state was
                // interrupted. No outstanding item may be resumed or retried.
                Running => batch.close(Uncertain, Skipped),
                Pending if !(batch.issued_at..batch.expires_at).contains(&t) => {
                    batch.close(Expired, Expired)
                }
                _ => continue,
            }
            if !readonly {
                Profiles::new(self, batch).discard(batch);
                changed = true;
            }
        }
        let mut closed = 0;
        log.retain(|batch| {
            if batch.status == Pending {
                return true;
            }
            closed += 1;
            let keep = closed <= MAX_HISTORY && t.saturating_sub(batch.issued_at) <= 604800;
            changed |= !keep;
            keep
        });
        if changed && !readonly {
            self.paths.put(LOG, log)?;
        }
        Ok(())
    }

    fn batch_read(&self, items: Vec<Item>) -> Result {
        let mut rows = Vec::with_capacity(items.len());
        let mut ok = 0;
        let mut any_partial = false;
        let mut left = MAX_OUTPUT;
        for (index, item) in items.into_iter().enumerate() {
            let result = match self.account_core(&item.account_id) {
                Ok(profile) => profile.call_scoped(&item.tool, Value::Object(item.args)),
                Err(e) => e.response(),
            };
            let mut row = json!({"index":index,"account_id":item.account_id,"tool":item.tool,"status":"failed"});
            let bytes = serde_json::to_vec(&result).map_err(|_| bad())?.len();
            if bytes > left {
                row["error"] = json!(err("OUTPUT_LIMIT", "结果过大，请拆分查询。"));
            } else if result["ok"] == true {
                ok += 1;
                let partial = incomplete_read(&item.tool, &result["data"]);
                any_partial |= partial;
                row["status"] = json!(if partial { "partial" } else { "ok" });
                row["result"] = result["data"].clone();
            } else {
                row["error"] = result["error"].clone();
            }
            left = left.saturating_sub(bytes);
            rows.push(row);
        }
        let status = if !any_partial && ok == rows.len() {
            Completed
        } else if ok == 0 {
            Failed
        } else {
            Partial
        };
        Ok(json!({"complete":status==Completed,"status":status,"items":rows}))
    }

    fn batch_prepare(&self, log: &mut Vec<Batch>, items: Vec<Item>) -> Result {
        let commands = validate(&items, true)?;
        require(
            log.iter().filter(|b| b.status == Pending).count() < MAX_PENDING,
            "BATCH_LIMIT",
            "待确认批次过多，请先处理或取消旧批次。",
        )?;
        let issued_at = now();
        let mut batch = Batch {
            batch_id: random_id()?,
            issued_at,
            expires_at: issued_at + 600,
            status: Pending,
            items: items
                .into_iter()
                .map(|item| Entry {
                    account_id: item.account_id,
                    tool: item.tool,
                    status: Pending,
                    ticket: String::new(),
                    seal: String::new(),
                    code: None,
                    extra: Map::new(),
                })
                .collect(),
        };
        let profiles = Profiles::new(self, &batch);
        let mut seen = BTreeSet::new();
        let mut left = MAX_OUTPUT;
        for (i, (entry, cmd)) in batch.items.iter_mut().zip(commands).enumerate() {
            let result = profiles
                .get(entry)
                .and_then(|p| entry.prepare(p, &batch.batch_id, i, cmd, &mut seen));
            match result {
                Ok(expires) => {
                    batch.expires_at = batch.expires_at.min(expires);
                    let bytes = entry.extra["preview"].to_string().len();
                    if bytes > left {
                        entry.extra.clear();
                        entry.fail(Failed, err("OUTPUT_LIMIT", "预览过大，请拆分批次。"));
                    }
                    left = left.saturating_sub(bytes);
                }
                Err(e) => entry.fail(Failed, e),
            }
        }
        if !(batch.issued_at..batch.expires_at).contains(&now()) {
            for entry in &mut batch.items {
                if entry.status == Pending {
                    entry.fail(Failed, err("EXPIRED", "生成批次期间预览已过期。"));
                }
            }
        }
        if batch.items.iter().any(|e| e.status != Pending) {
            batch.close(Failed, Cancelled);
            profiles.discard(&batch);
        }
        let mut data = batch.view();
        if batch.status == Pending {
            data["target"] = json!(batch.target()?);
            data["instruction"] =
                json!("逐项展示并核对账号、课程、操作及内容。经本人确认后，仅可执行该批次一次。");
        }
        log.insert(0, batch);
        if let Err(e) = self.paths.put(LOG, log) {
            profiles.discard(&log[0]);
            return Err(e);
        }
        Ok(data)
    }

    fn batch_finish(&self, log: &mut [Batch], batch_id: &str, target: Option<&str>) -> Result {
        let pos = find(log, batch_id)?;
        let batch = &mut log[pos];
        require(
            batch.status == Pending,
            "NOT_PENDING",
            "批次已过期、取消或使用。",
        )?;
        if let Some(target) = target {
            require(
                target == batch.target()?,
                "TARGET_CHANGED",
                "确认目标须与完整批量预览一致。",
            )?;
        }
        let profiles = Profiles::new(self, batch);
        if target.is_none() {
            batch.close(Cancelled, Cancelled);
        } else {
            // Detect every invalidated child before allowing the first send.
            for (i, entry) in batch.items.iter_mut().enumerate() {
                let check = profiles.get(entry).and_then(|p| {
                    let c = entry.client(p, batch_id, i, false)?;
                    entry.check(&c)
                });
                if let Err(e) = check {
                    entry.fail(Failed, e);
                }
            }
            if batch.items.iter().any(|e| e.status != Pending) {
                batch.close(Failed, Skipped);
            } else {
                self.batch_commit(log, pos, &profiles)?;
            }
        }
        let saved = self.paths.put(LOG, &log);
        profiles.discard(&log[pos]);
        let mut data = log[pos].view();
        if let Err(e) = saved {
            if target.is_none() {
                return Err(e);
            }
            // Never hide earlier receipts behind a bare I/O error. Even if
            // the final log write fails, the last durable claim forbids replay.
            data["status"] = json!(Uncertain);
            data["record_error"] = json!(e);
        }
        Ok(data)
    }

    fn batch_commit(&self, log: &mut [Batch], pos: usize, profiles: &Profiles) -> Result<()> {
        log[pos].status = Running;
        for i in 0..log[pos].items.len() {
            if !(log[pos].issued_at..log[pos].expires_at).contains(&now()) {
                for entry in &mut log[pos].items[i..] {
                    entry.fail(Expired, err("EXPIRED", "批次已过期，未执行本项。"));
                }
                break;
            }
            log[pos].items[i].status = Running;
            // Durable claim for this item; the previous result is saved with it.
            if let Err(e) = self.paths.put(LOG, &log) {
                log[pos].items[i].fail(Failed, e);
                break;
            }
            let batch = &mut log[pos];
            let entry = &mut batch.items[i];
            let profile = profiles.get(entry)?;
            entry.execute(
                profile,
                &batch.batch_id,
                i,
                batch.issued_at..batch.expires_at,
            );
            if entry.status == Uncertain {
                break;
            }
        }
        let batch = &mut log[pos];
        batch.close(batch.summary(), Skipped);
        Ok(())
    }
}

fn find(log: &[Batch], batch_id: &str) -> Result<usize> {
    log.iter()
        .position(|b| b.batch_id == batch_id)
        .ok_or_else(|| err("UNKNOWN_BATCH", "找不到该批次，请检查编号或本机记录。"))
}

fn validate(items: &[Item], write: bool) -> Result<Vec<Command>> {
    if !(1..=MAX_ITEMS).contains(&items.len()) {
        return Err(bad());
    }
    items
        .iter()
        .enumerate()
        .map(|(i, item)| item.decode(write).map_err(|e| e.with(json!({"index":i}))))
        .collect()
}

#[cfg(test)]
mod tests;
