//! Student group tasks have separate personal and team receipts.
use super::*;
use crate::journal::Preview;
use url::Url;

mod attachment;
mod controller;
mod draft;
#[cfg(test)]
mod extended;
mod team;

pub(crate) enum Action<'a> {
    Open,
    Fill(&'a str, &'a str),
    Draft(&'a str),
    Submit(&'a str, &'a str),
    Join(&'a str),
    Create(&'a str),
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod desktop;
#[cfg(any(target_os = "ios", target_os = "android", test))]
pub(crate) mod native;
#[cfg(test)]
mod tests;

fn flag(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}
fn submitted(record: &Value, keys: &[&str], time: &str) -> Option<bool> {
    if !record.is_object() || truth(&record["isdelete"]) {
        return None;
    }
    let timestamp = string(&record[time]);
    if !matches!(timestamp.trim(), "" | "0" | "-1" | "null" | "--") {
        return Some(true);
    }
    let signals = keys
        .iter()
        .filter_map(|s| int(&record[*s]))
        .filter(|v| *v >= 0)
        .collect::<Vec<_>>();
    (!signals.is_empty()).then(|| signals.iter().any(|v| *v > 0))
}
pub(crate) fn task_page(data: &Value, c: &Course, aid: &str, fid: &str) -> Result<Url> {
    task_url(data, &c.id, &c.class, aid, fid)
}
pub(crate) fn task_url(
    data: &Value,
    course_id: &str,
    class_id: &str,
    aid: &str,
    fid: &str,
) -> Result<Url> {
    let grouped = data["grouped"].as_bool().ok_or_else(unknown)?;
    let modern = data["new_editor"].as_bool().ok_or_else(unknown)?;
    let answer = data["answer_page"].as_bool().ok_or_else(unknown)?;
    id(aid)?;
    id(course_id)?;
    id(class_id)?;
    id(fid)?;
    let layout = if modern { "renwuNew" } else { "renwu" };
    let mode = if grouped { "stu" } else { "notGroup" };
    let action = if answer { "ForAnswer" } else { "AndAnsDetail" };
    let suffix = if grouped { "" } else { "NotGroup" };
    let version = if modern { "_new" } else { "" };
    let path = format!("{MOBILE}/page/{layout}/{mode}/taskDetailStu{action}{suffix}{version}");
    Url::parse_with_params(
        &path,
        [
            ("activeId", aid),
            ("courseId", course_id),
            ("classId", class_id),
            ("fid", fid),
            ("returnType", "3"),
        ],
    )
    .map_err(|_| bad())
}

fn same_id(record: &Value, keys: &[&str]) -> Option<String> {
    let value = first(record, keys);
    (is_id(&value)
        && !value.bytes().all(|c| c == b'0')
        && keys
            .iter()
            .all(|k| record[*k].is_null() || string(&record[*k]) == value))
    .then_some(value)
}

fn leader_only(records: &[&Value]) -> Option<bool> {
    let mut result = None;
    for v in records
        .iter()
        .map(|v| &v["onlyLeaderSubmit"])
        .filter(|v| !v.is_null())
    {
        let current = flag(v)?;
        if result.is_some_and(|previous| previous != current) {
            return None;
        }
        result = Some(current);
    }
    result
}
fn marked(fields: &[&Value]) -> Option<bool> {
    if fields
        .iter()
        .any(|v| truth(v) || int(v).is_some_and(|i| i > 0))
    {
        return Some(true);
    }
    (fields.iter().any(|v| !v.is_null())
        && fields.iter().all(|v| v.is_null() || flag(v) == Some(false)))
    .then_some(false)
}

fn populated(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
        Value::String(s) => !matches!(s.trim(), "" | "[]" | "{}" | "null"),
        _ => true,
    }
}
fn has_answer(record: &Value) -> bool {
    [
        "answer",
        "content",
        "answerContent",
        "attachments",
        "attachment",
        "files",
        "draft",
        "draftContent",
        "note",
    ]
    .iter()
    .any(|k| populated(&record[*k]))
}

struct Snapshot {
    data: Value,
    group_id: String,
    blocked: Option<Problem>,
    // Never expose another student's work, identifiers or teacher feedback.
    personal: Value,
    team: Value,
}
impl Snapshot {
    fn check(&self, revision: &str, op: &str, text: &str) -> Result<()> {
        match_revision(&self.data, revision)?;
        require(
            self.data["can_open"] == true,
            "OFFICIAL_REQUIRED",
            "未识别当前任务的官方页面，请从学习通进入。",
        )?;
        if op == "open" {
            return require(text.is_empty(), "INVALID_INPUT", "仅打开时不能传入作答。");
        }
        if matches!(op, "join" | "create") {
            return require(
                text.is_empty() && self.data["unassigned"] == true,
                "GROUP_PERMISSION",
                "该任务已有分组或尚未核实组队状态。",
            );
        }
        require(
            matches!(op, "fill" | "submit" | "draft"),
            "INVALID_INPUT",
            "未知的任务操作。",
        )?;
        if let Some(reason) = &self.blocked {
            return Err(reason.clone());
        }
        require(
            op != "draft" || self.data["my_draft"] != text,
            "UNCHANGED",
            "草稿内容未改变。",
        )?;
        plain_input(text, 3000)
    }
    fn matches_receipt(&self, c: &Client<'_>, b: &Value) -> bool {
        let data = &self.data;
        let my = &self.personal;
        let group = &self.team;
        let text = string(&b["text"]);
        if data["course"] != b["course"]
            || data["activity"] != b["activity"]
            || data["grouped"] != b["grouped"]
            || data["title"] != b["title"]
            || data["group_name"] != b["group_name"]
            || self.group_id != b["group_id"]
            || data["is_leader"] != b["is_leader"]
            || data["my_submission"] != true
            || int(&my["status"]) != Some(3)
            || data["participated"] != true
            || same_id(my, &["uid", "puid", "userId"]).as_deref() != Some(&c.who.uid)
            || text.is_empty()
        {
            return false;
        }
        // A changed team status alone may be the result of another member's click.
        // A text receipt must be an exact match. Opaque or conflicting answers need review.
        let mut own_text = false;
        for (record, personal) in [(my, true), (group, false)] {
            for k in ["answer", "answerContent", "content"] {
                if populated(&record[k]) {
                    if record[k].as_str() != Some(text.as_str()) {
                        return false;
                    }
                    own_text |= personal;
                }
            }
        }
        own_text && attachment::receipt(my, &b["file"])
    }
}

fn editable(row: &Value, data: &Value, group_id: &str, input: [&Value; 2]) -> Result<()> {
    let [a, d] = input;
    check_open(row)?;
    require(
        data["can_open"] == true && data["answer_page"] == true,
        "OFFICIAL_REQUIRED",
        "当前任务未提供可识别的作答入口，请在官方页面查看。",
    )?;
    require(
        data["graded"] == false,
        "GROUP_MARKED",
        "任务已批阅或无法确认批阅状态，请查看官方记录。",
    )?;
    if data["grouped"] == true {
        require(
            !group_id.is_empty()
                && !string(&data["group_name"]).trim().is_empty()
                && data["is_leader"].is_boolean()
                && data["leader_only"].is_boolean(),
            "GROUP_PERMISSION",
            "无法核实小组、组长或提交权限，请在官方页面核对。",
        )?;
        require(
            data["leader_only"] == false || data["is_leader"] == true,
            "LEADER_ONLY",
            "老师仅允许组长提交，请与组长确认。",
        )?;
    } else {
        require(
            !populated(&d["taskGroupInfo"]),
            "GROUP_PERMISSION",
            "个人任务与分组记录不一致，请在官方页面核对。",
        )?;
    }
    ensure_new(data)?;
    for source in [a, d] {
        let own = &source["pptUserAttend"];
        let shared = &source["taskGroupInfo"];
        let personal_clear = !populated(own)
            || (submitted(own, &["status"], "submittime") == Some(false) && !has_answer(own));
        let group_clear = !populated(shared)
            || (same_id(shared, &["id", "groupId"]).as_deref() == Some(group_id)
                && submitted(shared, &["submitStatus", "stusubnum"], "submitTime") == Some(false)
                && !has_answer(shared));
        let no_history =
            source["commitLogCount"].is_null() || int(&source["commitLogCount"]) == Some(0);
        let no_draft = !["answer", "answerContent", "draft"]
            .iter()
            .any(|k| populated(&source[*k]));
        require(
            personal_clear && group_clear && no_history && no_draft,
            "GROUP_OCCUPIED",
            "小组记录不一致或已有作答、附件或编辑记录，请先在官方页面核对。",
        )?;
    }
    Ok(())
}

impl Client<'_> {
    pub(crate) fn group_task(&self, c: &Course, aid: &str) -> Result {
        Ok(self.group_snapshot(c, aid)?.data)
    }
    fn check_group_owner(&self, c: &Course, aid: &str, v: &Value) -> Result<()> {
        for detail in [v, &v["pptUserAttend"], &v["taskGroupInfo"], &v["pptActive"]] {
            if detail.is_object() {
                check_detail(c, aid, detail)?;
                require(
                    detail["classid"].is_null() || string(&detail["classid"]) == c.class,
                    "ACTIVITY_CHANGED",
                    "分组任务与班级信息不符。",
                )?;
            }
        }
        require(
            v["notInClass"].is_null() || flag(&v["notInClass"]) == Some(false),
            "WRONG_ACTIVITY",
            "本人不属于该任务所在班级，或无法核实班级。",
        )?;
        self.own_attend(c, aid, v)?;
        for key in ["puid", "uid", "userId"] {
            for record in [v, &v["pptUserAttend"]] {
                require(
                    record[key].is_null() || string(&record[key]) == self.who.uid,
                    "ACCOUNT_CHANGED",
                    "该任务返回的账号与本人不符。",
                )?;
            }
        }
        Ok(())
    }
    fn group_snapshot(&self, c: &Course, aid: &str) -> Result<Snapshot> {
        let row = self.typed_activity(c, aid, 35, false)?;
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/taskStu/getActiveInfoForMe"))
            .query(&[
                ("courseId", c.id.as_str()),
                ("fid", &self.who.fid),
                ("activeId", aid),
            ])
            .single()
            .json()?;
        let a = response(&raw)?;
        self.check_group_owner(c, aid, a)?;
        let grouped = flag(&a["isNorm"]);
        let details = if grouped == Some(true) {
            Some(
                self.http
                    .get(format!("{MOBILE}/v2/apis/taskStu/getMyGroupInfo"))
                    .query(&[
                        ("activeId", aid),
                        ("puid", &self.who.uid),
                        ("fromDetail", "1"),
                    ])
                    .single()
                    .json()?,
            )
        } else {
            None
        };
        let d = if let Some(v) = &details {
            let detail = response(v)?;
            self.check_group_owner(c, aid, detail)?;
            detail
        } else {
            a
        };
        let group = &d["taskGroupInfo"];
        let my = &d["pptUserAttend"];
        let mut status = Ok(());
        for v in [a, d] {
            let active = &v["pptActive"];
            if active.is_object() {
                check_active(c, &row, active, false)?;
                status = status.and_then(|_| check_active(c, &row, active, true));
            }
        }
        let mut data = context(c, &row);
        data["grouped"] = json!(grouped);
        data["new_editor"] = json!(flag(&a["useNoteEditor"]));
        data["answer_page"] = json!(flag(&a["toAnswerPage"]));
        let prompt = first(a, &["content", "description", "taskContent"]);
        data["description"] = json!(clean(
            &dom::plain(&if prompt.is_empty() {
                first(&a["pptActive"], &["content", "description", "taskContent"])
            } else {
                prompt
            }),
            6000
        ));
        let team = submitted(group, &["submitStatus", "stusubnum"], "submitTime");
        let personal = submitted(my, &["status"], "submittime");
        data["my_submission"] = json!(personal);
        data["team_submission"] = json!(team);
        data["participated"] = json!(match grouped {
            Some(true) => team,
            Some(false) => personal,
            None => None,
        });
        let group_id = same_id(group, &["id", "groupId"]).unwrap_or_default();
        data["group_name"] = json!(clean(
            &dom::plain(&first(group, &["groupName", "name", "title"])),
            140
        ));
        data["graded"] = json!(marked(&[
            &group["ifMark"],
            &group["ifMarkGroup"],
            &my["ismark"]
        ]));
        data["is_leader"] = json!(
            same_id(group, &["leaderPuid", "leaderUid", "leaderId"]).map(|uid| uid == self.who.uid)
        );
        data["leader_only"] = json!(leader_only(&[
            a,
            d,
            group,
            &a["pptActive"],
            &d["pptActive"]
        ]));
        data["can_open"] = json!(task_page(&data, c, aid, &self.who.fid).is_ok());
        team::inspect(&mut data, &row, a, d, status.is_ok());
        let mine = draft::own(&self.who.uid, a, d);
        let blocked = status
            .and_then(|_| {
                if mine.is_some() {
                    editable(
                        &row,
                        &data,
                        &group_id,
                        [&draft::without(a), &draft::without(d)],
                    )
                } else {
                    editable(&row, &data, &group_id, [a, d])
                }
            })
            .err();
        if blocked.is_none()
            && let Some(text) = mine
        {
            data["my_draft"] = json!(text);
        }
        data["can_edit"] = json!(blocked.is_none());
        data["edit_reason"] = json!(blocked.as_ref().map(|e| e.message));
        // Bind to the login, class, membership, permissions, exact prompt and both records.
        // This includes fields the UI deliberately does not display (drafts and attachments).
        data["revision"] = json!(fingerprint(&(&self.scope, c, &c.cpi, &data, a, d))?);
        Ok(Snapshot {
            data,
            group_id,
            blocked,
            personal: my.clone(),
            team: group.clone(),
        })
    }

    fn group_host(&self) -> Result<()> {
        if self.app.is_demo() {
            return Ok(());
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            crate::browser::chromium()?;
            self.app.check_windows(false)?;
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        native::preflight()?;
        Ok(())
    }

    pub(crate) fn prepare_group(
        &self,
        course: &str,
        aid: &str,
        revision: &str,
        action: Action<'_>,
    ) -> Result {
        let (op, text, file_name, team_name, verb, notice) = match action {
            Action::Open => (
                "open",
                "",
                "",
                "",
                "打开分组任务",
                "仅打开官方任务页。当前输入不会带入，请在刷新前保留需要的正文。",
            ),
            Action::Fill(text, file) => (
                "fill",
                text,
                file,
                "",
                "填入任务正文",
                "仅填入作答，不点击提交。官方页面可能自动暂存。",
            ),
            Action::Draft(text) => (
                "draft",
                text,
                "",
                "",
                "保存本人草稿",
                "尝试保存本人的纯文本草稿，不点击正式提交。",
            ),
            Action::Submit(text, file) => (
                "submit",
                text,
                file,
                "",
                "提交任务",
                "将填写作答并点击一次正式提交。提交后可能无法修改。",
            ),
            Action::Join(name) => (
                "join",
                "",
                "",
                name,
                "加入小组",
                "只申请本人加入指定小组，不提交作答。加入后可能无法退出。",
            ),
            Action::Create(name) => (
                "create",
                "",
                "",
                name,
                "新建分组",
                "在教师允许时以本人身份建立小组，不添加其他学生，不提交作答。",
            ),
        };
        let c = self.course(course)?;
        let snapshot = self.group_snapshot(&c, aid)?;
        snapshot.check(revision, op, text)?;
        let data = &snapshot.data;
        let group_action = matches!(op, "join" | "create");
        let team = if group_action {
            team::target(data, op, team_name)?
        } else {
            Value::Null
        };
        let file = attachment::describe(self, file_name)?;
        self.group_host()?;
        let grouped = data["grouped"] == true;
        let name = string(&data["group_name"]);
        let audience = if group_action {
            format!("目标小组「{team_name}」。")
        } else if grouped {
            format!("小组「{name}」的共同作答。正式提交会影响全组。")
        } else {
            "本任务按个人作答。".to_owned()
        };
        let kind = match op {
            "open" => "group_open",
            "fill" => "group_fill",
            "submit" => "group_submit",
            "draft" => "group_draft",
            "join" => "group_join",
            "create" => "group_create",
            _ => return Err(bad()),
        };
        let ttl = 90;
        let mut effect = if op == "open" {
            notice.to_owned()
        } else {
            format!("{audience}\n{notice}")
        };
        if !text.is_empty() {
            if let Some(prior) = data["my_draft"].as_str() {
                if prior != text {
                    effect.push_str(&format!("\n\n本人原草稿\n{prior}\n\n本次正文"));
                } else {
                    effect.push_str("\n\n本次沿用本人草稿");
                }
            }
            effect.push_str(&format!("\n\n{text}"));
        }
        if !file.is_null() {
            effect.push_str(&format!(
                "\n\n附件 · {file_name}（{} 字节）",
                int(&file["bytes"]).ok_or_else(bad)?
            ));
            if !self.app.is_demo() {
                effect.push_str("\n选择附件可能立即上传到平台，请核对附件内容。");
            }
        }
        if self.app.is_demo() {
            effect = format!("离线演示，仅更新模拟记录。\n{effect}");
        }
        // Reviewing a previous uncertain result must remain possible.
        let target = if op == "open" { "group_open" } else { "group" };
        Preview {
            client: self,kind,ttl,
            target: json!([target,c.key,aid]),
            label: label(verb,&c,data),
            display:json!({"course":c.key,"activity":aid,"grouped":grouped,"group_name":name,
                "is_leader":data["is_leader"],"leader_only":data["leader_only"],"text":text,
                "file":file,"target_group":team_name,"effect":effect}),
            payload:json!({"course":c.key,"activity":aid,"revision":revision,"title":data["title"],
                "grouped":grouped,"group_name":name,"group_id":snapshot.group_id,"op":op,"text":text,
                "is_leader":data["is_leader"],"previous":data["my_draft"],"file":file,"team":team,
                "answer_page":data["answer_page"],"new_editor":data["new_editor"],"deadline":now()+ttl})
        }.save()
    }

    pub(crate) fn group_url(&self, b: &Value) -> Result<Url> {
        self.verify_generation()?;
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["activity"]);
        let snapshot = self.group_snapshot(&c, &aid)?;
        snapshot.check(
            &string(&b["revision"]),
            &string(&b["op"]),
            &string(&b["text"]),
        )?;
        if matches!(b["op"].as_str(), Some("join" | "create")) {
            let team = team::target(
                &snapshot.data,
                &string(&b["op"]),
                &string(&b["team"]["name"]),
            )?;
            require(team == b["team"], "STALE", "组队目标已改变。")?;
        }
        require(
            snapshot.group_id == b["group_id"]
                && snapshot.data["my_draft"] == b["previous"]
                && snapshot.data["title"] == b["title"]
                && snapshot.data["grouped"] == b["grouped"]
                && snapshot.data["group_name"] == b["group_name"]
                && snapshot.data["is_leader"] == b["is_leader"]
                && snapshot.data["new_editor"] == b["new_editor"]
                && snapshot.data["answer_page"] == b["answer_page"]
                && int(&b["deadline"]).is_some_and(|t| t > now()),
            "STALE",
            "任务、提交权限或预览时限已变化，请刷新后重新核对。",
        )?;
        task_page(&snapshot.data, &c, &aid, &self.who.fid)
    }

    pub(crate) fn commit_group(&self, kind: &str, b: &Value) -> Result {
        require(
            kind == format!("group_{}", string(&b["op"])),
            "TARGET_CHANGED",
            "任务操作与预览不符。",
        )?;
        self.group_host()?;
        let page = self.group_url(b)?;
        if self.app.is_demo() {
            let ready = attachment::materialize(self, b)?;
            let wire = self.app.wire()?.ok_or_else(bad)?;
            self.begin_write()?;
            let mut result =
                controller::run(self, &ready, &page, |input| wire.demo_group_button(&input))?;
            result["demo"] = json!(true);
            return Ok(result);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            // The independent worker reads the same staged file again. Never
            // pass the file itself through the command line or status journal.
            if !b["file"].is_null() {
                require(
                    attachment::describe(self, &string(&b["file"]["name"]))? == b["file"],
                    "FILE_CHANGED",
                    "附件已变化，请重新预览。",
                )?;
            }
            self.open_window("group", b)
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        return native::open(self, &attachment::materialize(self, b)?, &page);
        #[cfg(not(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        )))]
        Err(err("OFFICIAL_REQUIRED", "本机不支持打开官方任务页面。"))
    }
}
