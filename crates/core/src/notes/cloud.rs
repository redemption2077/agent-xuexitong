//! Personal notebooks on the PC service. Public protocol observations and
//! limits are documented in docs/NOTES.md. All IDs are resolved from the
//! signed-in account's root; callers cannot submit a URL or a bare foreign CID.
use super::{document, heading, library::Origin, validate_text};
use crate::{
    Client, catalog,
    common::*,
    dom,
    journal::{Preview, readback},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const BASE: &str = "https://noteyd.chaoxing.com/pc";
const PAGE: usize = 1000;
const DEPTH: usize = 8;
const HTTPC: &str = "XMLHttpRequest";
const BOOKS: &str = "/note_notebook/getNotebooksLatest";
const ENTRIES: &str = "/note_note/myNotesLatest";
const DETAIL: &str = "/note_note/getNoteDetail";
const ADD_BOOK: &str = "/note_notebook/createNotebookLatest";
const ADD_NOTE: &str = "/note_note/createNote";

fn invalid() -> Problem {
    err(
        "NOTE_RESPONSE",
        "无法核对平台笔记响应，请刷新或在官方客户端查看。",
    )
}
fn changed() -> Problem {
    err("STALE", "平台笔记、归属或笔记本已变化，请重新核对。")
}
fn cid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn parse_path(path: &str, root_ok: bool) -> Result<Vec<&str>> {
    if path.is_empty() && root_ok {
        return Ok(Vec::new());
    }
    require(
        path.len() <= (96 + 1) * DEPTH,
        "BAD_FOLDER",
        "请选择平台笔记本。",
    )?;
    let ids = path.split('/').collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    require(
        ids.len() <= DEPTH
            && ids
                .iter()
                .all(|id| cid(id) && *id != "root" && seen.insert(id)),
        "BAD_FOLDER",
        "请使用平台笔记本列表给出的路径，最多八层。",
    )?;
    Ok(ids)
}
fn new_cid() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| err("ENTROPY", "无法生成笔记编号。"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        u32::from_be_bytes(bytes[0..4].try_into().map_err(|_| bad())?),
        u16::from_be_bytes(bytes[4..6].try_into().map_err(|_| bad())?),
        u16::from_be_bytes(bytes[6..8].try_into().map_err(|_| bad())?),
        u16::from_be_bytes(bytes[8..10].try_into().map_err(|_| bad())?),
        u64::from_be_bytes(bytes[8..16].try_into().map_err(|_| bad())?) & 0xffff_ffff_ffff
    ))
}
fn path_for(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.into()
    } else {
        format!("{parent}/{key}")
    }
}
fn visible(s: &str, limit: usize) -> String {
    let text = dom::unescape(s).replace("\r\n", "\n");
    clean(&text, limit)
}
fn partial(msg: &Value, count: usize) -> bool {
    count >= PAGE
        || truth(&msg["hasMore"])
        || matches!(string(&msg["pos"]["lastPage"]).as_str(), "false" | "0")
        || ["total", "totalCount"]
            .into_iter()
            .any(|key| int(&msg[key]).is_some_and(|n| n > count as i64))
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
struct Folder {
    id: String,
    name: String,
    folder_path: String,
    collection: bool,
}
struct Listing {
    rows: Vec<Value>,
    partial: bool,
}

impl Client<'_> {
    fn check_note_owner(&self, raw: &Value) -> Result<()> {
        for key in ["puid", "ownerPuid"] {
            let id = string(&raw[key]);
            require(
                id.is_empty() || id == self.who.uid,
                "ACCOUNT_CHANGED",
                "平台返回的笔记归属与当前账号不同。",
            )?;
        }
        Ok(())
    }
    fn note_get(&self, path: &str, fields: &[(&str, &str)]) -> Result {
        let raw = self
            .http
            .get(format!("{BASE}{path}"))
            .query(&fields)
            .header("X-Requested-With", HTTPC)
            .single()
            .json()?;
        require(
            raw.get("result").is_none_or(truth) && raw["msg"].is_object(),
            "NOTE_RESPONSE",
            "平台未返回可识别的笔记数据，未将其当作空列表。",
        )?;
        self.check_note_owner(&raw["msg"])?;
        Ok(raw["msg"].clone())
    }
    fn notebook_page(&self, parent: &str, folders: bool) -> Result<Listing> {
        // Some deployments split pinned and unpinned rows. A server may also
        // ignore the top flag, so merge on stable IDs, not on display names.
        let mut pinned = self.note_slice(parent, folders, "1")?;
        let ordinary = self.note_slice(parent, folders, "0")?;
        let mut ids = std::collections::BTreeMap::new();
        for row in &pinned.rows {
            ids.insert(string(&row["id"]), row.clone());
        }
        pinned.partial |= ordinary.partial;
        for row in ordinary.rows {
            if let Some(first) = ids.get(&string(&row["id"])) {
                if *first != row {
                    return Err(changed());
                }
                continue;
            }
            if pinned.rows.len() >= PAGE {
                pinned.partial = true;
                break;
            }
            pinned.rows.push(row);
        }
        Ok(pinned)
    }
    fn note_slice(&self, parent: &str, folders: bool, top: &str) -> Result<Listing> {
        let msg = if folders {
            let mut fields = vec![
                ("pageSize", "1000"),
                ("showCollection", "1"),
                ("top", top),
                ("kw", ""),
                ("offsetValue", ""),
                ("querySubFolder", if parent.is_empty() { "0" } else { "1" }),
            ];
            if !parent.is_empty() {
                fields.push(("notebookCid", parent));
            }
            self.note_get(BOOKS, &fields)?
        } else {
            self.note_get(
                ENTRIES,
                &[
                    ("notebookCid", parent),
                    ("pageSize", "1000"),
                    ("kw", ""),
                    ("offsetValue", ""),
                    ("top", top),
                    ("maxW", "80"),
                    ("showCollection", "1"),
                    ("searchType", "0"),
                    ("_t", "1"),
                ],
            )?
        };
        let list = msg["list"].as_array().ok_or_else(invalid)?;
        if list.len() > PAGE {
            return Err(invalid());
        }
        let mut ids = BTreeSet::new();
        let mut rows = Vec::with_capacity(list.len());
        for v in list {
            self.check_note_owner(v)?;
            let id = string(&v["cid"]);
            let actual = string(
                &v[if folders {
                    "notebookPCid"
                } else {
                    "notebookCid"
                }],
            );
            if !cid(&id)
                || !ids.insert(id.clone())
                || (!actual.is_empty()
                    && actual != parent
                    && !(folders && parent.is_empty() && matches!(actual.as_str(), "root" | "0")))
            {
                return Err(invalid());
            }
            let mut result = json!({"id":id});
            if folders {
                let name = v["name"].as_str().ok_or_else(invalid)?;
                if name.trim().is_empty() {
                    return Err(invalid());
                }
                result["name"] = json!(visible(name, 160));
                result["collection"] = json!(int(&v["category"]) == Some(5));
                result["count"] = json!(int(&v["count"]));
            } else {
                result["title"] = json!(visible(&string(&v["title"]), 240));
                result["excerpt"] = json!(visible(&string(&v["content"]), 180));
                result["updated_at"] = json!(int(&v["updateTime"]));
            }
            rows.push(result);
        }
        Ok(Listing {
            partial: partial(&msg, rows.len()),
            rows,
        })
    }
    fn resolve_notebook(&self, path: &str, root_ok: bool) -> Result<Vec<Folder>> {
        let mut trail = vec![];
        let mut parent = "";
        let mut prefix = String::new();
        for id in parse_path(path, root_ok)? {
            let listing = self.notebook_page(parent, true)?;
            let folder = listing
                .rows
                .iter()
                .find(|v| v["id"] == id)
                .ok_or_else(changed)?;
            prefix = path_for(&prefix, id);
            trail.push(Folder {
                id: id.to_owned(),
                name: string(&folder["name"]),
                folder_path: prefix.clone(),
                collection: folder["collection"] == true,
            });
            parent = id;
        }
        Ok(trail)
    }
    pub(crate) fn cloud_notebooks(&self, path: &str) -> Result {
        let trail = self.resolve_notebook(path, true)?;
        let parent = trail.last().map_or("", |v| &v.id);
        let mut listing = self.notebook_page(parent, true)?;
        for row in &mut listing.rows {
            row["folder_path"] = json!(path_for(path, &string(&row["id"])));
        }
        Ok(
            json!({"scope":"platform","trail":trail,"folder_path":path,"items":listing.rows,
            "partial":listing.partial,"maximum_depth":DEPTH}),
        )
    }
    pub(crate) fn cloud_notes(&self, q: catalog::CloudNotes) -> Result {
        validate_text(&q.query, 200, false)?;
        let trail = self.resolve_notebook(&q.folder_path, false)?;
        let folder = trail.last().ok_or_else(changed)?;
        let mut listing = self.notebook_page(&folder.id, false)?;
        let kw = q.query.trim().to_lowercase();
        listing.rows.retain(|r| {
            kw.is_empty()
                || ["title", "excerpt"]
                    .iter()
                    .any(|k| string(&r[k]).to_lowercase().contains(&kw))
        });
        let total = listing.rows.len();
        let items = listing
            .rows
            .into_iter()
            .skip(q.offset)
            .take(q.limit)
            .collect::<Vec<_>>();
        let next = q.offset.saturating_add(items.len());
        Ok(
            json!({"scope":"platform","folder_path":q.folder_path,"trail":trail,"total":total,"items":items,
            "partial":listing.partial,"next_offset":(next<total).then_some(next)}),
        )
    }
    fn detail_in(&self, folder: &str, id: &str, summary: &Value) -> Result {
        let msg = self.note_get(DETAIL, &[("cid", id), ("needCoopResource", "0")])?;
        let note = &msg["note"];
        self.check_note_owner(note)?;
        let actual = string(&note["cid"]);
        if !note.is_object()
            || (!actual.is_empty() && actual != id)
            || note["notebookCid"] != folder
        {
            return Err(changed());
        }
        let title = visible(note["title"].as_str().unwrap_or_default(), 240);
        if !title.is_empty() && summary["title"] != title {
            return Err(changed());
        }
        let raw = note["content"].as_str().ok_or_else(invalid)?;
        let body = visible(raw, 50_000);
        let revision = fingerprint(&(
            &self.owner,
            folder,
            id,
            &summary["title"],
            raw,
            &note["updateTime"],
        ))?;
        let altered = dom::unescape(raw).replace("\r\n", "\n") != body;
        Ok(
            json!({"scope":"platform","id":id,"title":summary["title"],"body":body,
            "updated_at":summary["updated_at"],"revision":revision,"filtered":altered,
            "text_only":true}),
        )
    }
    pub(crate) fn cloud_note(&self, path: &str, id: &str) -> Result {
        if !cid(id) {
            return Err(bad());
        }
        let trail = self.resolve_notebook(path, false)?;
        let folder = trail.last().ok_or_else(changed)?;
        let list = self.notebook_page(&folder.id, false)?;
        let summary = list
            .rows
            .iter()
            .find(|v| v["id"] == id)
            .ok_or_else(changed)?;
        let mut detail = self.detail_in(&folder.id, id, summary)?;
        detail["folder_path"] = json!(path);
        detail["trail"] = json!(trail);
        Ok(detail)
    }
    pub(crate) fn import_cloud_note(&self, q: catalog::ImportCloudNote) -> Result {
        let detail = self.cloud_note(&q.folder_path, &q.note_id)?;
        if detail["revision"] != q.revision {
            return Err(changed());
        }
        require(
            detail["filtered"] == false,
            "NOTE_FILTERED",
            "平台正文含敏感字段或超出长度限制，未保存不完整的副本。",
        )?;
        let title = string(&detail["title"]);
        let body = string(&detail["body"]);
        require(
            !body.trim().is_empty(),
            "EMPTY_NOTE",
            "此笔记未返回可保存的文字内容。",
        )?;
        let origin = Origin {
            folder_path: q.folder_path.clone(),
            note_id: q.note_id.clone(),
            revision: q.revision.clone(),
        };
        self.keep_cloud_note(
            origin,
            if title.trim().is_empty() {
                "未命名平台笔记".into()
            } else {
                title
            },
            body,
            q,
        )
    }

    // A new note is always created in a checked, existing folder. There is no
    // arbitrary edit API and no way to overwrite an existing rich-text item.
    fn note_destination(&self, path: &str, title: &str, folder_only: bool) -> Result<Vec<Folder>> {
        let trail = self.resolve_notebook(path, false)?;
        require(
            !trail.iter().any(|v| v.collection),
            "COLLECTION_READ_ONLY",
            "平台收藏本仅可查看，请选择普通笔记本。",
        )?;
        require(
            !folder_only || trail.len() < DEPTH,
            "BAD_FOLDER",
            "最多访问八层平台笔记本。",
        )?;
        let parent = trail.last().ok_or_else(changed)?;
        let list = self.notebook_page(&parent.id, folder_only)?;
        require(
            !list.partial,
            "INCOMPLETE_LIST",
            "平台列表可能不完整，无法排除同名条目，已停止。",
        )?;
        let label = if folder_only { "name" } else { "title" };
        let normalized = title.to_lowercase();
        require(
            !list
                .rows
                .iter()
                .any(|r| string(&r[label]).trim().to_lowercase() == normalized),
            "DUPLICATE",
            "平台目标位置已存在同名条目，请先核对。",
        )?;
        Ok(trail)
    }
    pub(crate) fn prepare_cloud(&self, path: &str, title: &str, body: Option<&str>) -> Result {
        let folder_only = body.is_none();
        heading(title, if folder_only { 80 } else { 120 })?;
        let text = body.unwrap_or_default().replace("\r\n", "\n");
        validate_text(&text, 18_000, true)?;
        require(
            (folder_only || !text.trim().is_empty())
                && text.encode_utf16().count() <= 18_000
                && !title.contains(['<', '>'])
                && !text.contains(['<', '>']),
            "BAD_NOTE_TEXT",
            "只支持非空纯文本，正文最多 18000 个 UTF-16 单元，不写入标签。",
        )?;
        let trail = self.note_destination(path, title, folder_only)?;
        let book = trail.last().ok_or_else(changed)?;
        let (kind, action) = if folder_only {
            ("cloud_notebook", "新建平台子笔记本")
        } else {
            ("cloud_note", "新建平台笔记")
        };
        let label = format!("{action} · {} [{}] · {title}", book.name, book.id);
        let visible = json!({"notebooks":trail,"title":title,"body":text,"notice":"将在学习通平台新建。可见范围取决于平台设置，请核对共享范围。"});
        Preview{client:self,kind,target:json!([kind,path,title.to_lowercase()]),label,
            display:visible,payload:json!({"folder_path":path,"trail":trail,"title":title,"body":text,"cid":new_cid()?}),ttl:180}.save()
    }
    pub(crate) fn commit_cloud(&self, kind: &str, data: &Value) -> Result {
        let folder_only = kind == "cloud_notebook";
        let (path, title, body, key) = (
            string(&data["folder_path"]),
            string(&data["title"]),
            string(&data["body"]),
            string(&data["cid"]),
        );
        let trail = self.note_destination(&path, &title, folder_only)?;
        if json!(trail) != data["trail"] || !cid(&key) {
            return Err(changed());
        }
        let parent = &trail.last().ok_or_else(changed)?.id;
        let timestamp = time::OffsetDateTime::now_utc()
            .unix_timestamp_nanos()
            .div_euclid(1_000_000)
            .to_string();
        let plan = if folder_only {
            let name =
                percent_encoding::utf8_percent_encode(&title, percent_encoding::NON_ALPHANUMERIC)
                    .to_string();
            self.http.post(format!("{BASE}{ADD_BOOK}")).form(&[
                ("name", name.as_str()),
                ("notebookPCid", parent),
                ("cid", &key),
                ("sort", "1"),
                ("_t", &timestamp),
            ])
        } else {
            let snapshot = document::snapshot(&title, &body)?;
            self.http
                .post(format!("{BASE}{ADD_NOTE}"))
                .query(&[("cid", &key)])
                .form(&[
                    ("notebookCid", parent.as_str()),
                    ("coopResource", &snapshot),
                    ("isRichText", "1"),
                    ("isCooperate", "1"),
                    ("extension", r#"{"cooperateVersion":1}"#),
                    ("isNewNote", "1"),
                    ("openInviteSign", "0"),
                    ("_t", &timestamp),
                    ("title", ""),
                    ("content", ""),
                    ("attachment", ""),
                    ("sort", ""),
                    ("encode", "0"),
                    ("files_url", ""),
                    ("rtf_content", ""),
                    ("cooperatorPuids", ""),
                ])
        };
        self.begin_write()?;
        let r = plan.header("X-Requested-With", HTTPC).single().send()?;
        let response = r.json()?;
        if r.status != 200 {
            return Err(invalid());
        }
        if matches!(string(&response["result"]).as_str(), "0" | "false") {
            return Ok(readback("rejected", false));
        }
        if !truth(&response["result"]) {
            return Err(invalid());
        }
        self.pause(800);
        let list = self.notebook_page(parent, folder_only)?;
        let reported =
            string(&response["msg"][if folder_only { "notebook" } else { "note" }]["cid"]);
        let id = if reported.is_empty() { key } else { reported };
        let verified = if let Some(row) = list.rows.iter().find(|v| v["id"] == id) {
            if folder_only {
                row["name"] == title
            } else {
                let actual = self.detail_in(parent, &id, row)?;
                row["title"] == title && actual["body"] == body && actual["filtered"] == false
            }
        } else {
            false
        };
        let mut result = readback("accepted", verified);
        if verified {
            result["id"] = json!(id);
            result["folder_path"] = json!(if folder_only {
                path_for(&path, &id)
            } else {
                path
            });
        }
        Ok(result)
    }
}
