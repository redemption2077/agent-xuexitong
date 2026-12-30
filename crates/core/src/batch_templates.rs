//! A saved read plan is inert. Loading it never resolves an implicit account,
//! runs a tool, caches a response, or creates confirmation authority.
use crate::{
    Access, Core,
    batch::READS,
    catalog::{self, Command},
    common::*,
};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, sync::LazyLock};

const FILE: &str = "batch-templates.json";
const LOCK: &str = "batch-templates.lock";
const MAX_TEMPLATES: usize = 40;

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Step {
    /// 来自 accounts 的显式账号编号。
    account_id: String,
    /// batch_read 白名单内的只读工具名。
    tool: String,
    /// 只保存稳定的查询条件。不能保存游标、票据或精确位置请求。
    args: Map<String, Value>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Template {
    template_id: String,
    revision: String,
    name: String,
    updated_at: i64,
    items: Vec<Step>,
}

fn benign(s: &str, max: usize) -> bool {
    static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)https?://|bearer\s+\S+|\b(?:auth|authorization|token|ticket|session|cookie|secret|password|passcode)\s*[:=]|[a-z0-9_-]{32,}"
    ).unwrap()
    });
    s == clean(s, max) && !s.chars().any(char::is_control) && !PRIVATE.is_match(s)
}
fn scalar(v: &Value) -> bool {
    match v {
        Value::String(s) => benign(s, 160),
        Value::Null | Value::Bool(_) | Value::Number(_) => true,
        _ => false,
    }
}
fn name(raw: &str) -> Result<()> {
    require(
        !raw.is_empty() && raw.trim() == raw && benign(raw, 40),
        "BAD_NAME",
        "请输入 1–40 个字符的模板名称，不含链接、票据和敏感信息。",
    )
}
impl Step {
    fn validate(&self) -> Result<()> {
        require(
            crate::valid_account_id(&self.account_id) && !self.args.contains_key("account_id"),
            "INVALID_INPUT",
            "每项须单独指定本机账号编号。",
        )?;
        require(
            READS.contains(&self.tool.as_str()) && crate::account_scoped(&self.tool),
            "BATCH_TOOL",
            "只能保存允许批量查询的只读工具。",
        )?;
        let args = Value::Object(self.args.clone());
        let (spec, _) = catalog::decode(&self.tool, args.clone())?;
        require(
            spec.access == Access::Read,
            "BATCH_TOOL",
            "此工具不是只读查询。",
        )?;
        require(
            self.args.iter().all(|(key, value)| {
                if matches!(
                    key.as_str(),
                    "cursor"
                        | "exam_key"
                        | "revision"
                        | "ticket"
                        | "target"
                        | "anchor"
                        | "location_request"
                ) && !value.is_null()
                    && value != ""
                {
                    return false;
                }
                if key == "include_coordinates" && value == true {
                    return false;
                }
                match value {
                    Value::Array(a) => a.len() <= 30 && a.iter().all(scalar),
                    v => scalar(v),
                }
            }) && public(args.clone()) == args,
            "TEMPLATE_PRIVATE",
            "此项含临时编号、游标、链接、位置请求或不适合持久化的内容，请改为单次查询。",
        )
    }
}
impl Template {
    fn validate(&self) -> Result<()> {
        name(&self.name)?;
        require(
            (1..=20).contains(&self.items.len()),
            "INVALID_INPUT",
            "每份模板需要 1–20 条查询。",
        )?;
        for (index, item) in self.items.iter().enumerate() {
            item.validate()
                .map_err(|e| e.with(json!({"index":index})))?;
        }
        require(
            serde_json::to_vec(self).map_err(|_| bad())?.len() <= 32 * 1024,
            "INPUT_LIMIT",
            "单份模板超过 32 KiB。",
        )
    }
    fn summary(&self) -> Value {
        let accounts = self
            .items
            .iter()
            .map(|s| s.account_id.as_str())
            .collect::<BTreeSet<_>>();
        json!({"template_id":self.template_id,"name":self.name,"revision":self.revision,
            "updated_at":self.updated_at,"count":self.items.len(),"accounts":accounts.len()})
    }
}
fn position(rows: &[Template], id: &str) -> Result<usize> {
    rows.iter()
        .position(|t| t.template_id == id)
        .ok_or_else(|| err("UNKNOWN_TEMPLATE", "找不到这份常用查询。"))
}
fn update_index(rows: &[Template], id: &str, revision: &str) -> Result<usize> {
    let i = position(rows, id)?;
    require(
        !revision.is_empty() && rows[i].revision == revision,
        "STALE",
        "模板已变化，请重新读取后核对。",
    )?;
    Ok(i)
}

impl Core {
    pub(crate) fn template_call(&self, tool: &str, args: Value) -> Result {
        let (spec, cmd) = catalog::decode(tool, args)?;
        let _guard = if spec.access == Access::Read {
            None
        } else {
            Some(self.paths.lock(LOCK)?)
        };
        require(
            !self.paths.root().join(FILE).is_symlink(),
            "UNSAFE_FILE",
            "常用查询文件不能是符号链接。",
        )?;
        let mut rows: Vec<Template> = self.paths.get(FILE)?.unwrap_or_default();
        let mut ids = BTreeSet::new();
        require(
            rows.len() <= MAX_TEMPLATES
                && rows.iter().all(|t| {
                    t.template_id.len() == 32
                        && t.revision.len() == 32
                        && name(&t.name).is_ok()
                        && ids.insert(&t.template_id)
                }),
            "BAD_STATE",
            "常用查询记录异常，已停止。",
        )?;
        let result = match cmd {
            Command::BatchTemplates(q) if q.template_id.is_empty() => {
                return Ok(
                    json!({"local_only":true,"items":rows.iter().map(Template::summary).collect::<Vec<_>>()}),
                );
            }
            Command::BatchTemplates(q) => {
                let t = &rows[position(&rows, &q.template_id)?];
                // Revalidate at load time, including after tool/schema changes.
                t.validate()?;
                let mut view = t.summary();
                view["local_only"] = json!(true);
                view["items"] = json!(t.items);
                view["instruction"] = json!(
                    "逐项核对账号和查询条件后，按本人要求传给 batch_read。模板本身不会执行。"
                );
                return Ok(view);
            }
            Command::BatchTemplateSave(q) => {
                let id = if q.template_id.is_empty() {
                    require(
                        q.revision.is_empty(),
                        "INVALID_INPUT",
                        "创建时请留空模板编号与版本。",
                    )?;
                    require(
                        rows.len() < MAX_TEMPLATES,
                        "TEMPLATE_LIMIT",
                        "常用查询已达 40 份，请先移除不再使用的模板。",
                    )?;
                    random_id()?
                } else {
                    let i = update_index(&rows, &q.template_id, &q.revision)?;
                    rows.remove(i).template_id
                };
                let template = Template {
                    template_id: id,
                    revision: random_id()?,
                    name: q.name.trim().to_owned(),
                    updated_at: now(),
                    items: q.items,
                };
                template.validate()?;
                require(
                    !rows
                        .iter()
                        .any(|t| t.name.to_lowercase() == template.name.to_lowercase()),
                    "DUPLICATE_NAME",
                    "这份常用查询已存在，请更改名称。",
                )?;
                for (i, s) in template.items.iter().enumerate() {
                    self.account_core(&s.account_id)
                        .map_err(|e| e.with(json!({"index":i})))?;
                }
                let mut out = template.summary();
                out["state"] = json!("saved");
                out["local_only"] = json!(true);
                rows.insert(0, template);
                out
            }
            Command::BatchTemplateRemove(q) => {
                let i = update_index(&rows, &q.template_id, &q.revision)?;
                require(
                    q.name == rows[i].name,
                    "TARGET_CHANGED",
                    "请核对要移除的完整模板名称。",
                )?;
                rows.remove(i);
                json!({"state":"removed","template_id":q.template_id,"local_only":true})
            }
            _ => return Err(bad()),
        };
        if rows.is_empty() {
            self.paths.remove(FILE)?;
        } else {
            self.paths.put(FILE, &rows)?;
        }
        let observed: Vec<Template> = self.paths.get(FILE)?.unwrap_or_default();
        require(
            fingerprint(&observed)? == fingerprint(&rows)?,
            "UNCERTAIN",
            "未能核对保存结果，请重新查看常用查询。",
        )?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier, atomic::Ordering::SeqCst};

    fn read(id: &str, tool: &str, args: Value) -> Value {
        json!({"account_id":id,"tool":tool,"args":args})
    }
    fn request() -> Value {
        json!({"name":"周一查看","items":[read("primary","courses",json!({})),
            read("demo2","schedule",json!({"view":"today"})),read("primary","deadlines",json!({"course":"11:21"}))]})
    }
    fn ok(c: &Core, tool: &str, args: Value) -> Value {
        let r = c.call(tool, args);
        assert_eq!(r["ok"], true, "{r}");
        r["data"].clone()
    }
    #[test]
    fn save_load_and_remove_are_local_only_and_preserve_explicit_ownership() {
        let (c, w) = Core::simulated().unwrap();
        w.wrong_id.store(true, SeqCst);
        let saved = ok(&c, "batch_template_save", request());
        assert_eq!(saved["accounts"], 2);
        assert_eq!(saved["count"], 3);
        ok(&c, "account_switch", json!({"account_id":"demo2"}));
        let list = ok(&c, "batch_templates", json!({}));
        assert!(list["items"][0]["items"].is_null());
        let args = json!({"template_id":saved["template_id"]});
        let row = ok(&c, "batch_templates", args.clone());
        assert_eq!(row["items"], request()["items"]);
        let file = std::fs::read_to_string(c.paths.root().join(FILE)).unwrap();
        for value in [
            "林澈",
            "沈遥",
            "色彩与构成",
            "token",
            "ticket",
            "result",
            "cookies",
            "session",
        ] {
            assert!(!file.contains(value));
        }
        let mut update = request();
        update["name"] = json!("周二查看");
        update["revision"] = saved["revision"].clone();
        update["template_id"] = saved["template_id"].clone();
        let new = ok(&c, "batch_template_save", update.clone());
        assert_ne!(new["revision"], saved["revision"]);
        assert_eq!(
            c.call("batch_template_save", update)["error"]["code"],
            "STALE"
        );
        let mut remove =
            json!({"name":"其他模板","revision":new["revision"],"template_id":new["template_id"]});
        assert_eq!(
            c.call("batch_template_remove", remove.clone())["error"]["code"],
            "TARGET_CHANGED"
        );
        remove["name"] = new["name"].clone();
        ok(&c, "batch_template_remove", remove);
        assert_eq!(
            c.call("batch_templates", args)["error"]["code"],
            "UNKNOWN_TEMPLATE"
        );
        assert!(!c.paths.root().join(FILE).exists());
        assert_eq!(w.writes.load(SeqCst), 0);
    }
    #[test]
    fn reject_unknown_accounts_nested_calls_and_unsafe_template_fields() {
        let c = Core::demo().unwrap();
        for step in [
            read("", "status", json!({})),
            read("a_111111111111111111111111", "status", json!({})),
            read(
                "primary",
                "prepare_buzz",
                json!({"course":"11:21","activity_id":"65"}),
            ),
            read("primary", "batch_read", json!({})),
            read("primary", "batch_templates", json!({})),
            read(
                "primary",
                "confirm",
                json!({"ticket":"fake","target":"hidden"}),
            ),
            read("primary", "notices", json!({"keyword":"Bearer private"})),
            read(
                "primary",
                "courses",
                json!({"query":"https://example.invalid/?key=secret"}),
            ),
            read("primary", "notice_inbox", json!({"cursor":"test"})),
            read("primary", "places", json!({"include_coordinates":true})),
            read("primary", "status", json!({"account_id":"demo2"})),
            read("primary", "notices", json!({"limit":0})),
            json!({"account_id":"primary","tool":"courses","args":{},"result":[1]}),
        ] {
            let r = c.call(
                "batch_template_save",
                json!({"name":"不应保存","items":[step]}),
            );
            assert_eq!(r["ok"], false, "{step} {r}");
        }
        assert!(!c.paths.root().join(FILE).exists());
        let too_many = vec![read("primary", "status", json!({})); 21];
        assert_eq!(
            c.call(
                "batch_template_save",
                json!({"name":"超限","items":too_many})
            )["ok"],
            false
        );
    }
    #[test]
    fn removed_profile_never_falls_back_to_the_active_account() {
        let c = Core::demo().unwrap();
        let fresh = ok(&c, "account_create", json!({"name":"测试空账号"}));
        let id = fresh["id"].as_str().unwrap();
        let plan = ok(
            &c,
            "batch_template_save",
            json!({"name":"指定账号","items":[read(id,"status",json!({}))]}),
        );
        ok(
            &c,
            "account_remove",
            json!({"account_id":id,"name":"测试空账号"}),
        );
        let loaded = ok(
            &c,
            "batch_templates",
            json!({"template_id":plan["template_id"]}),
        );
        assert_eq!(loaded["items"][0]["account_id"], id);
        let outcome = c.call("batch_read", json!({"items":loaded["items"]}));
        assert_eq!(outcome["ok"], false);
        assert_eq!(
            outcome["data"]["items"][0]["error"]["code"],
            "ACCOUNT_NOT_FOUND"
        );
        assert_eq!(ok(&c, "accounts", json!({}))["active_id"], "primary");
    }

    #[test]
    fn only_one_editor_can_replace_a_template_revision() {
        let c = Core::demo().unwrap();
        let saved = ok(&c, "batch_template_save", request());
        let mut args = request();
        args["revision"] = saved["revision"].clone();
        args["template_id"] = saved["template_id"].clone();
        let barrier = Arc::new(Barrier::new(4));
        let mut jobs = vec![];
        for i in 0..4 {
            let c = c.clone();
            let guard = barrier.clone();
            let mut q = args.clone();
            q["name"] = json!(format!("修改{i}"));
            jobs.push(std::thread::spawn(move || {
                guard.wait();
                c.call("batch_template_save", q)
            }));
        }
        let results = jobs
            .into_iter()
            .map(|t| t.join().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(results.iter().filter(|r| r["ok"] == true).count(), 1);
        assert_eq!(
            ok(&c, "batch_templates", json!({}))["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}
