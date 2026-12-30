//! Synthetic, per-account notebook service. No shared state with the local note library.
use super::{Campus, Request, Stream, stream};
use crate::common::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Mutex, atomic::Ordering::SeqCst},
};

#[derive(Default)]
pub(super) struct Lab(Mutex<Option<Records>>);
#[derive(Default)]
struct Records {
    folders: Vec<Value>,
    entries: Vec<Value>,
}
impl Lab {
    pub(super) fn exchange(&self, user: &Campus, req: &Request) -> Result<Stream> {
        let mut state = self.0.lock().map_err(|_| bad())?;
        let root = format!("demo-book-{}", user.uid);
        let child = format!("demo-class-{}", user.uid);
        let saved = format!("demo-saved-{}", user.uid);
        let data=state.get_or_insert_with(||Records{
            folders:vec![json!({"cid":root,"name":"课程笔记","notebookPCid":"root","puid":user.uid}),
                json!({"cid":saved,"name":"资料收藏","category":5,"notebookPCid":"root","puid":user.uid}),
                json!({"cid":child,"name":"课堂摘录","notebookPCid":root,"puid":user.uid})],
            entries:vec![
                json!({"cid":format!("demo-saved-entry-{}",user.uid),"title":"画册摘录","content":"临摹时观察明暗关系。","notebookCid":saved,"puid":user.uid,"updateTime":now()*1000}),
                json!({"cid":format!("demo-note-{}",user.uid),"title":"配色观察","content":"暖色更容易吸引注意。\n试着用蓝灰色衬托橙色。","notebookCid":root,"puid":user.uid,"updateTime":now()*1000}),
                json!({"cid":format!("demo-excerpt-{}",user.uid),"title":"留白与节奏","content":"给标题和图像留出空间。","notebookCid":child,"puid":user.uid,"updateTime":now()*1000})],
        });
        let url = req.url();
        let mut params: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        if let Some(body) = req.body().and_then(|b| b.as_bytes()) {
            params.extend(url::form_urlencoded::parse(body).into_owned());
        }
        let arg = |key: &str| params.get(key).map_or("", String::as_str);
        let id = arg("cid");
        let parent = arg("notebookCid");
        if req
            .headers()
            .get("X-Requested-With")
            .and_then(|v| v.to_str().ok())
            != Some("XMLHttpRequest")
        {
            return Err(unknown());
        }
        let list = |items: Vec<&Value>| json!({"list":items,"total":items.len(),"puid":user.uid});
        let msg = match (req.method().as_str(), url.path()) {
            ("GET", "/pc/note_notebook/getNotebooksLatest") => {
                let key = if arg("querySubFolder") == "0" {
                    "root"
                } else {
                    parent
                };
                let mut v = list(
                    data.folders
                        .iter()
                        .filter(|f| {
                            f["notebookPCid"] == key
                                && (f["category"] != 5 || arg("showCollection") == "1")
                        })
                        .collect(),
                );
                if user.change.load(SeqCst) && key == "root" {
                    v["list"][0]["name"] = json!("调整后的名称");
                }
                if user.bad_feed.load(SeqCst) {
                    v["list"] = Value::Null;
                }
                v
            }
            ("GET", "/pc/note_note/myNotesLatest") => list(
                data.entries
                    .iter()
                    .filter(|n| n["notebookCid"] == parent)
                    .collect(),
            ),
            ("GET", "/pc/note_note/getNoteDetail") => {
                let mut v = data
                    .entries
                    .iter()
                    .find(|n| n["cid"] == id)
                    .ok_or_else(unknown)?
                    .clone();
                if user.change.load(SeqCst) {
                    v["content"] = json!("已修改的内容");
                }
                json!({"note":v})
            }
            ("POST", "/pc/note_notebook/createNotebookLatest" | "/pc/note_note/createNote") => {
                let is_folder = url.path().ends_with("createNotebookLatest");
                let key = if is_folder {
                    arg("notebookPCid")
                } else {
                    parent
                };
                require(
                    data.folders.iter().any(|b| b["cid"] == key) && id.len() == 36,
                    "BAD_FOLDER",
                    "模拟笔记本不匹配。",
                )?;
                let record = if is_folder {
                    let name = percent_encoding::percent_decode_str(arg("name"))
                        .decode_utf8()
                        .map_err(|_| bad())?;
                    json!({"cid":id,"name":name,"notebookPCid":key,"puid":user.uid})
                } else {
                    require(
                        arg("isCooperate") == "1"
                            && arg("isRichText") == "1"
                            && arg("openInviteSign") == "0",
                        "BAD_DOCUMENT",
                        "模拟笔记字段不齐。",
                    )?;
                    let (title, body) = crate::notes::demo_document(arg("coopResource"))?;
                    json!({"cid":id,"title":title,"content":body,"notebookCid":key,"puid":user.uid,"updateTime":now()*1000})
                };
                user.writes.fetch_add(1, SeqCst);
                if !user.unconfirmed.load(SeqCst) {
                    if is_folder {
                        data.folders.push(record)
                    } else {
                        data.entries.push(record)
                    }
                }
                if user.timeout.load(SeqCst) {
                    return Err(err("NETWORK", "模拟回执丢失。"));
                }
                json!({})
            }
            _ => return Err(unknown()),
        };
        Ok(stream(json!({"result":1,"msg":msg}).to_string()))
    }
}
