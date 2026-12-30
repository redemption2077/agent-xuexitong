//! Personal drive. Only the authenticated owner tree is eligible for changes.
//! Transport references and the distinction between observed and inferred fields are in docs/CLOUD.md.
mod mutation;
pub(crate) use mutation::Change;
#[cfg(test)]
mod tests;

use crate::{
    auth::Client,
    common::*,
    dom, files,
    net::{Http, Plan},
    storage::{self, MAX_UPLOAD},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{HashSet, VecDeque},
    path::Path,
};

const HOST: &str = "https://pan-yz.chaoxing.com";
const PAN: &str = "https://pan-yz.chaoxing.com/pcuserpan/index";
const TRASH: &str = "https://pan-yz.chaoxing.com/pcuserpan/recycle";
const MAX_DEPTH: usize = 12;
const MAX_WALK: usize = 32;
const PAGE_SIZE: usize = 100;
const MAX_PAGES: usize = 10;
const MAX_MATCHES: usize = 200;

fn changed() -> Problem {
    err("DRIVE_CHANGED", "云盘对象或目录已变化，请刷新并重新核对。")
}
fn wrong_owner() -> Problem {
    err("ACCOUNT_CHANGED", "云盘身份或文件归属与当前账号不一致。")
}
fn index_error() -> Problem {
    err(
        "CLOUD_INDEX",
        "云盘首页没有可核实的账号或目录信息，请在官方端核对云盘登录状态。",
    )
}
fn visit_prefix(page: &str) -> Result<String> {
    static PREFIX: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\bvisitPrefix\s*=\s*['"]([^'"]*)['"]"#).unwrap()
    });
    let mut found = None;
    for cap in PREFIX.captures_iter(page) {
        let raw = cap.get(1).ok_or_else(index_error)?.as_str();
        let prefix = raw.trim_matches('/');
        if raw.len() > 128
            || raw.contains("//")
            || (!prefix.is_empty()
                && prefix.split('/').any(|s| {
                    s.is_empty()
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                }))
            || found.is_some_and(|old| old != prefix)
        {
            return Err(index_error());
        }
        found = Some(prefix);
    }
    Ok(match found {
        None | Some("") => String::new(),
        Some(s) => format!("{s}/"),
    })
}
fn invalid_listing() -> Problem {
    err(
        "INCOMPLETE_LIST",
        "云盘分页或文件信息不完整，无法核对目录。",
    )
}
fn flag(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "1" | "true" | "True" => Some(true),
        "0" | "false" | "False" => Some(false),
        _ => None,
    }
}
fn rejected(data: &Value) -> bool {
    ["success", "result", "status"]
        .iter()
        .any(|k| flag(&data[*k]) == Some(false))
}
fn check_id(s: &str) -> Result<&str> {
    require(
        !s.starts_with('0') || s == "0",
        "INVALID_ID",
        "请使用目录中的文件编号。",
    )?;
    id(s)
}
fn same_owner(v: &Value, uid: &str) -> Result<()> {
    for k in ["puid", "ownerPuid", "ownerpuid"] {
        if !v[k].is_null() && v[k] != "" && string(&v[k]) != uid {
            return Err(wrong_owner());
        }
    }
    Ok(())
}
fn positive(v: &Value) -> Result<Option<u64>> {
    if v.is_null() || v == "" {
        return Ok(None);
    }
    let n = int(v)
        .and_then(|n| u64::try_from(n).ok())
        .ok_or_else(invalid_listing)?;
    Ok(Some(n))
}
fn readable_size(n: u64) -> String {
    match n {
        ..1024 => format!("{n} B"),
        1024..1048576 => format!("{:.1} KiB", n as f64 / 1024.),
        1048576..1073741824 => format!("{:.1} MiB", n as f64 / 1048576.),
        _ => format!("{:.1} GiB", n as f64 / 1073741824.),
    }
}

// Preserve identifiers as decimal strings. They often exceed the safe JS integer range.
#[derive(Clone)]
struct Entry {
    id: String,
    name: String,
    file: bool,
    size: Option<u64>,
    parent: String,
    encrypted: String,
    object: String,
    pinned: Option<bool>,
    shared: Option<bool>,
    locked: bool,
    modified: String,
    removed: String,
}
impl Entry {
    fn parse(row: &Value, uid: &str, parent: Option<&str>) -> Result<Self> {
        same_owner(row, uid)?;
        let id = string(&row["id"]);
        check_id(&id)?;
        let name = row["name"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 1024)
            .ok_or_else(invalid_listing)?
            .to_owned();
        let file = flag(&row["isfile"]).ok_or_else(invalid_listing)?;
        let actual = first(
            row,
            &["parentId", "parentid", "parentFolderId", "parent_id"],
        );
        if !actual.is_empty() {
            check_id(&actual)?;
            if parent.is_some_and(|x| actual != x) {
                return Err(invalid_listing());
            }
        }
        if id == "0" || parent == Some(&id) {
            return Err(invalid_listing());
        }
        let pinned = flag(&row["topsort"]).or_else(|| int(&row["topsort"]).map(|n| n > 0));
        Ok(Self {
            id,
            name,
            file,
            size: if file {
                positive(&row["filesize"])?
            } else {
                None
            },
            parent: parent.map(str::to_owned).unwrap_or(actual),
            encrypted: first(row, &["encryptedId", "encryptedid"]),
            object: first(row, &["objectId", "objectid"]),
            pinned,
            shared: flag(&row["isshare"]),
            locked: ["disableOpt", "istome"]
                .iter()
                .any(|k| !row[*k].is_null() && flag(&row[*k]) != Some(false))
                || (!file
                    && (truth(&row["isshare"]) || int(&row["shareid"]).is_some_and(|n| n > 0))),
            modified: first(row, &["modifyDate", "updateTime", "uploadDate"]),
            removed: first(row, &["deleteDate", "deleteTime", "delTime"]),
        })
    }
    fn version(&self, space: &Space<'_>, trash: bool) -> Result<String> {
        fingerprint(&(
            space.scope,
            &space.root,
            trash,
            &self.parent,
            &self.id,
            &self.name,
            self.file,
            self.size,
            &self.object,
            self.pinned,
            self.shared,
            self.locked,
            &self.modified,
            &self.removed,
        ))
    }
    fn view(&self, space: &Space<'_>, folder: Option<&Location>) -> Result {
        let mut row = json!({
            "id":self.id,"name":self.name,"kind":if self.file{"file"}else{"folder"},
            "filesize":self.size,"size":self.size.map(readable_size),
            "pinned":self.pinned,"shared":self.shared,"restricted":self.locked || folder.is_some_and(|f|f.locked),"revision":self.version(space,folder.is_none())?,
            "parent":self.parent,
            "can_stage":!self.locked && self.file && self.size.is_some_and(|n|(1..=MAX_UPLOAD).contains(&n)) && storage::allowed_attachment(&self.name),
            // Internal only. common::public strips these for CLI, UI and MCP.
            "puid":space.uid, "encrypted_id":self.encrypted, "object_id":self.object,
        });
        for (name, stamp) in [("modified", &self.modified), ("deleted", &self.removed)] {
            if is_id(stamp) {
                row[name] = json!(stamp);
            }
        }
        if let Some(loc) = folder {
            row["folder"] = json!(loc.address());
            row["directory"] = json!(loc.label());
            if !self.file && loc.ids.len() <= MAX_DEPTH {
                row["open_folder"] = json!(loc.child(self)?.address());
            }
        }
        Ok(row)
    }
}

#[derive(Clone, Serialize)]
struct Location {
    ids: Vec<String>,
    names: Vec<String>,
    locked: bool,
}
impl Location {
    fn root(id: &str) -> Self {
        Self {
            ids: vec![id.to_owned()],
            names: vec!["个人云盘".into()],
            locked: false,
        }
    }
    fn id(&self) -> &str {
        self.ids.last().expect("a location includes the root")
    }
    fn address(&self) -> String {
        self.ids.join("/")
    }
    fn label(&self) -> String {
        self.names.join(" / ")
    }
    fn child(&self, item: &Entry) -> Result<Self> {
        require(
            !item.file && !self.ids.contains(&item.id) && self.ids.len() <= MAX_DEPTH,
            "INVALID_FOLDER",
            "云盘目录循环、层级过深或不是文件夹。",
        )?;
        let mut loc = self.clone();
        loc.locked |= item.locked;
        loc.ids.push(item.id.clone());
        loc.names.push(item.name.clone());
        Ok(loc)
    }
    fn crumbs(&self) -> Vec<Value> {
        self.names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                json!({
                    "name":name,"folder":self.ids[..=i].join("/")
                })
            })
            .collect()
    }
}

struct Listing {
    rows: Vec<Entry>,
    total: Option<u64>,
    complete: bool,
}
impl Listing {
    fn full(&self) -> Result<()> {
        require(
            self.complete,
            "INCOMPLETE_LIST",
            "目录未读完，无法确认操作范围。请缩小目录后重试。",
        )
    }
    fn item(&self, id: &str) -> Result<&Entry> {
        self.rows
            .iter()
            .find(|r| r.id == id)
            .ok_or_else(|| err("FILE_MISSING", "在指定云盘目录中没有找到该项目。"))
    }
    fn vacant(&self, name: &str) -> Result<()> {
        self.full()?;
        let folded = name.to_lowercase();
        require(
            !self.rows.iter().any(|r| r.name.to_lowercase() == folded),
            "NAME_CONFLICT",
            "目标目录已有同名项目，未覆盖。请另选名称或目录。",
        )
    }
    fn view(&self, space: &Space<'_>, loc: Option<&Location>) -> Result {
        let rows = self
            .rows
            .iter()
            .map(|e| e.view(space, loc))
            .collect::<Result<Vec<_>>>()?;
        let mut data = json!({"items":rows, "total":self.total, "complete":self.complete,
            "truncated":!self.complete});
        if let Some(folder) = loc {
            data["folder"] = json!(folder.id());
            data["path"] = json!(folder.address());
            data["restricted"] = json!(folder.locked);
            data["directory"] = json!(folder.label());
            data["breadcrumbs"] = json!(folder.crumbs());
        }
        Ok(data)
    }
}

struct Space<'a> {
    http: &'a Http,
    uid: &'a str,
    fid: &'a str,
    scope: &'a str,
    root: String,
    enc: String,
    upload_token: String,
    prefix: String,
}
impl<'a> Space<'a> {
    fn open(c: &'a Client<'_>) -> Result<Self> {
        // The personal portal sends users to the same-site PC endpoint. Do not replay
        // /pan/getToken redirects or copy credentials across cldisk and chaoxing domains.
        let response = c
            .http
            .get(PAN)
            .header("Referer", "https://i.chaoxing.com/")
            .single()
            .send()?;
        require(
            response.status == 200,
            "CLOUD_REDIRECT",
            "云盘入口要求额外跳转，请先在官方端核对云盘状态。",
        )?;
        let html = response.text().map_err(|_| index_error())?;
        let vars = dom::js_vars(html);
        if dom::field(&vars, "currentPuid").map_err(|_| index_error())? != c.who.uid {
            return Err(wrong_owner());
        }
        let root = check_id(dom::field(&vars, "rootdir").map_err(|_| index_error())?)?.to_owned();
        Ok(Self {
            http: &c.http,
            uid: &c.who.uid,
            fid: &c.who.fid,
            scope: &c.scope,
            root,
            enc: dom::field(&vars, "encstr")
                .map_err(|_| index_error())?
                .to_owned(),
            upload_token: vars.get("_token").cloned().unwrap_or_default(),
            prefix: visit_prefix(html)?,
        })
    }
    fn request(&self, plan: Plan<'a>, referer: &str) -> Plan<'a> {
        plan.single()
            .header("Referer", referer)
            .header("X-Requested-With", "XMLHttpRequest")
    }
    fn post(&self, path: &str) -> Plan<'a> {
        self.request(
            self.http
                .post(format!("{HOST}{path}"))
                .header("Origin", HOST),
            if path.starts_with("/recycle") {
                TRASH
            } else {
                PAN
            },
        )
    }
    fn list(&self, parent: Option<&str>) -> Result<Listing> {
        let mut seen = HashSet::new();
        let mut rows = vec![];
        let mut total = None;
        let mut complete = false;
        for i in 1..=MAX_PAGES {
            let page = i.to_string();
            let size = PAGE_SIZE.to_string();
            let response = if let Some(folder) = parent {
                self.request(
                    self.http.get(format!("{HOST}/{}opt/listres", self.prefix)),
                    PAN,
                )
                .query(&[
                    ("puid", self.uid),
                    ("shareid", "0"),
                    ("parentId", folder),
                    ("page", &page),
                    ("size", &size),
                    ("enc", &self.enc),
                    ("filterType", ""),
                    ("orderField", ""),
                    ("orderType", ""),
                ])
            } else {
                self.post("/recycle")
                    .form(&[("page", &page), ("size", &size)])
            }
            .header("Cache-Control", "no-cache")
            .send()?;
            require(
                response.status == 200,
                "CLOUD_LIST",
                "未取得完整的云盘目录响应。",
            )?;
            let data = response.json().map_err(|_| invalid_listing())?;
            require(!rejected(&data), "CLOUD_LIST", "平台拒绝读取此目录。")?;
            same_owner(&data, self.uid)?;
            let body = if data["data"].is_object() && data["list"].is_null() {
                &data["data"]
            } else {
                &data
            };
            same_owner(body, self.uid)?;
            let part = body["list"]
                .as_array()
                .or_else(|| body["data"].as_array())
                .ok_or_else(invalid_listing)?;
            if let Some(count) = positive(&body["totalCount"])?.or(positive(&body["total"])?) {
                if total.is_some_and(|v| v != count) {
                    return Err(invalid_listing());
                }
                total = Some(count);
            }
            if part.len() > PAGE_SIZE {
                return Err(invalid_listing());
            }
            for raw in part {
                let item = Entry::parse(raw, self.uid, parent)?;
                if !seen.insert(item.id.clone()) || item.id == self.root {
                    return Err(invalid_listing());
                }
                rows.push(item);
            }
            if total.is_some_and(|n| (rows.len() as u64) > n) {
                return Err(invalid_listing());
            }
            if total == Some(rows.len() as u64) || part.is_empty() {
                complete = total.is_none_or(|n| n == rows.len() as u64);
                break;
            }
        }
        Ok(Listing {
            rows,
            complete,
            total,
        })
    }
    // Bare folder IDs remain compatible. Prefer root-based breadcrumbs when available.
    fn locate(&self, folder: &str) -> Result<Location> {
        let root = Location::root(&self.root);
        if folder.is_empty() || folder == self.root {
            return Ok(root);
        }
        let mut parts = folder.split('/').collect::<Vec<_>>();
        require(
            parts.len() <= MAX_DEPTH + 1,
            "DEPTH",
            "云盘路径最多十二层。",
        )?;
        for part in &parts {
            check_id(part)?;
        }
        if parts.len() == 1 {
            let mut todo = VecDeque::from([root]);
            let mut seen = HashSet::new();
            while let Some(loc) = todo.pop_front() {
                if !seen.insert(loc.id().to_owned()) || seen.len() > MAX_WALK {
                    break;
                }
                let listing = self.list(Some(loc.id()))?;
                for child in listing.rows.iter().filter(|row| !row.file) {
                    if child.id == folder {
                        return loc.child(child);
                    }
                    if todo.len() < MAX_WALK && loc.ids.len() < MAX_DEPTH {
                        todo.push_back(loc.child(child)?);
                    }
                }
            }
            return Err(err(
                "FOLDER_MISSING",
                "无法从个人云盘根目录定位该文件夹，请使用上级返回的 open_folder 路径。",
            ));
        }
        require(
            parts.remove(0) == self.root,
            "FOLDER_MISSING",
            "目录路径必须从本人云盘根目录开始。",
        )?;
        let mut current = root;
        for next in parts {
            let listing = self.list(Some(current.id()))?;
            current = current.child(listing.item(next)?)?;
        }
        Ok(current)
    }
}

impl Client<'_> {
    pub(crate) fn pan(&self, folder: &str) -> Result {
        let space = Space::open(self)?;
        let location = space.locate(folder)?;
        space
            .list(Some(location.id()))?
            .view(&space, Some(&location))
    }
    pub(crate) fn drive_trash(&self) -> Result {
        let space = Space::open(self)?;
        space.list(None)?.view(&space, None)
    }
    pub(crate) fn drive_quota(&self) -> Result {
        // Preserve the service's units. Rounded labels do not imply an exact byte count.
        static LABEL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)^(?:0|[0-9]{1,20}(?:\.[0-9]{1,8})?\s*(?:B|[KMGTPE]I?B?|字节))$")
                .unwrap()
        });
        let space = Space::open(self)?;
        let reply = space
            .request(
                self.http.get(format!("{HOST}/pcuserpan/getCapacityInfo")),
                PAN,
            )
            .send()?;
        let bad_quota = || err("QUOTA_UNKNOWN", "平台未返回可核对的云盘容量。");
        if reply.status != 200 {
            return Err(bad_quota());
        }
        let result = reply.json().map_err(|_| bad_quota())?;
        let data = result
            .get("data")
            .filter(|v| v.is_object())
            .unwrap_or(&result);
        same_owner(&result, space.uid)?;
        same_owner(data, space.uid)?;
        if rejected(&result) || rejected(data) {
            return Err(bad_quota());
        }
        let label = |name: &str| {
            data[name]
                .as_str()
                .map(str::trim)
                .filter(|v| v.len() <= 48 && !v.chars().any(char::is_control) && LABEL.is_match(v))
                .ok_or_else(bad_quota)
        };
        Ok(
            json!({"used":label("usedTotalFileSizeFormatStr")?, "total":label("maxCapacityFormatStr")?}),
        )
    }
    pub(crate) fn drive_search(&self, folder: &str, query: &str) -> Result {
        let text = query.trim().to_lowercase();
        require(
            !text.is_empty() && text.chars().count() <= 120,
            "INVALID_INPUT",
            "搜索词应为 1 至 120 个字符。",
        )?;
        let space = Space::open(self)?;
        let root = space.locate(folder)?;
        let mut todo = VecDeque::from([root.clone()]);
        let mut seen = HashSet::new();
        let mut found = vec![];
        let mut truncated = false;
        let mut incomplete = 0;
        while let Some(loc) = todo.pop_front() {
            if seen.len() >= MAX_WALK || !seen.insert(loc.id().to_owned()) {
                truncated = true;
                break;
            }
            let list = match space.list(Some(loc.id())) {
                Ok(v) => v,
                Err(e) if e.fatal() || loc.id() == root.id() => return Err(e),
                Err(_) => {
                    incomplete += 1;
                    truncated = true;
                    continue;
                }
            };
            truncated |= !list.complete;
            for item in list.rows {
                if item.name.to_lowercase().contains(&text) {
                    if found.len() == MAX_MATCHES {
                        truncated = true;
                        break;
                    }
                    found.push(item.view(&space, Some(&loc))?);
                }
                if !item.file {
                    if loc.ids.len() <= MAX_DEPTH && todo.len() + seen.len() < MAX_WALK {
                        todo.push_back(loc.child(&item)?);
                    } else {
                        truncated = true;
                    }
                }
            }
            if found.len() == MAX_MATCHES && truncated {
                break;
            }
        }
        Ok(
            json!({"query":query,"items":found,"path":root.address(),"directory":root.label(),
            "breadcrumbs":root.crumbs(),"visited":seen.len(),"failed_folders":incomplete,
            "complete":!truncated,"truncated":truncated}),
        )
    }
    pub(crate) fn drive_stage(&self, folder: &str, file_id: &str, revision: &str) -> Result {
        check_id(file_id)?;
        let space = Space::open(self)?;
        let loc = space.locate(folder)?;
        let list = space.list(Some(loc.id()))?;
        let item = list.item(file_id)?;
        require(
            !item.locked,
            "CLOUD_RESTRICTED",
            "此项目受限，未存为待交副本。",
        )?;
        if !revision.is_empty() && item.version(&space, false)? != revision {
            return Err(changed());
        }
        require(
            item.file && storage::allowed_attachment(&item.name),
            "BAD_FILE",
            "请选择支持的待交文件类型。",
        )?;
        let bytes = item
            .size
            .filter(|n| (1..=MAX_UPLOAD).contains(n))
            .ok_or_else(|| err("FILE_TOO_LARGE", "待交文件须为 1 字节至 50 MiB。"))?;
        let req = self
            .http
            .get(format!("{HOST}/download/downloadFileV2"))
            .header("Referer", PAN)
            .query(&[
                ("fleid", file_id),
                ("puid", space.uid),
                ("currentFolderId", loc.id()),
                ("p_auth_token", ""),
                ("encryptedId", &item.encrypted),
                ("auditRecordIdEnc", ""),
            ]);
        self.verify_generation()?;
        let mut outcome = files::download(req, &self.app.paths.inbox()?, &item.name, Some(bytes))?;
        let name = Path::new(outcome["path"].as_str().ok_or_else(unknown)?)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(unknown)?
            .to_owned();
        outcome.as_object_mut().ok_or_else(unknown)?.remove("path");
        outcome["name"] = json!(name);
        outcome["uploaded"] = json!(false);
        Ok(outcome)
    }
}
