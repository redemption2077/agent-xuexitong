//! Folders are logical, never filenames. Bookmarks refer to immutable local file IDs.
use super::*;
use crate::catalog::{OfflineBookmark, OfflineFolder, OfflineUnbookmark};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bookmark {
    bookmark_id: String,
    page: usize,
    title: String,
    excerpt: String,
    saved: i64,
}
impl Bookmark {
    pub(super) fn matches(&self, query: &str) -> bool {
        self.title.to_lowercase().contains(query) || self.excerpt.to_lowercase().contains(query)
    }
}

fn check_name(name: &str, max: usize) -> Result<()> {
    require(
        !name.is_empty()
            && name.trim() == name
            && name == clean(name, max)
            && !name.chars().any(char::is_control)
            && !name.contains(['/', '\\'])
            && !matches!(name, "." | ".."),
        "BAD_NAME",
        "名称不能为空、过长或包含换行、路径和敏感信息。",
    )
}

impl Library {
    pub(super) fn folder_info(&self) -> Vec<Value> {
        self.folders
            .iter()
            .map(|name| {
                json!({"name":name,
            "count":self.items.iter().filter(|r|&r.folder==name).count()})
            })
            .collect()
    }
}

impl Client<'_> {
    pub(crate) fn offline_folder(&self, q: OfflineFolder) -> Result {
        let mut db = self.offline_index()?;
        let find = |name: &str| {
            db.folders
                .iter()
                .position(|n| n == name)
                .ok_or_else(|| err("NO_FOLDER", "找不到指定的离线分类。"))
        };
        if matches!(q.action.as_str(), "create" | "rename") {
            let name = if q.action == "create" {
                &q.name
            } else {
                &q.new_name
            };
            check_name(name, 40)?;
            require(
                !db.folders
                    .iter()
                    .any(|n| n.to_lowercase() == name.to_lowercase()),
                "DUPLICATE",
                "本机已有该分类，请换一个名称。",
            )?;
        }
        match q.action.as_str() {
            "create" if q.new_name.is_empty() => {
                require(db.folders.len() < 80, "LIMIT", "最多保存 80 个离线分类。")?;
                db.folders.push(q.name);
            }
            "rename" => {
                let i = find(&q.name)?;
                for r in db.items.iter_mut().filter(|r| r.folder == q.name) {
                    r.folder.clone_from(&q.new_name);
                    r.removal = None;
                }
                db.folders[i] = q.new_name;
            }
            "remove" if q.new_name.is_empty() => {
                let i = find(&q.name)?;
                require(
                    !db.items.iter().any(|r| r.folder == q.name),
                    "NOT_EMPTY",
                    "此分类仍有文件，请先移至其他分类。",
                )?;
                db.folders.remove(i);
            }
            _ => return Err(bad()),
        }
        db.save(self.app)?;
        Ok(json!({"folders":db.folder_info()}))
    }

    pub(crate) fn offline_bookmarks(&self, key: &str) -> Result {
        let db = self.offline_index()?;
        let r = db.get(key)?;
        Ok(json!({"offline_id":r.offline_id,"name":r.name,"items":r.bookmarks}))
    }

    pub(crate) fn offline_bookmark(&self, q: OfflineBookmark) -> Result {
        let mut db = self.offline_index()?;
        let i = db.index(&q.offline_id)?;
        let r = &mut db.items[i];
        require(
            !r.pending && r.bookmarks.len() < 40,
            "LIMIT",
            "请先完成下载，每份资料最多保存 40 个书签。",
        )?;
        check_name(&q.title, 80)?;
        require(
            q.excerpt == clean(&q.excerpt, 400),
            "INVALID_INPUT",
            "摘录最多 400 字，不能含敏感信息。",
        )?;
        match r.kind() {
            "document" | "text" => {
                let page = self.offline_read(&q.offline_id, Some(q.page))?;
                require(
                    page["state"] == "ready"
                        && page["text"]
                            .as_str()
                            .is_some_and(|s| s.contains(&q.excerpt)),
                    "OFFLINE_CHANGED",
                    "请从当前页面选取原文作为摘录。",
                )?;
            }
            "pdf" if q.page < 100_000 && q.excerpt.is_empty() => {
                r.checked(self.app)?;
            }
            _ => {
                return Err(err(
                    "BAD_PAGE",
                    "PDF 只保存页码和标题，其他文件需支持纯文本阅读。",
                ));
            }
        }
        require(
            !r.bookmarks
                .iter()
                .any(|b| b.page == q.page && b.excerpt == q.excerpt && b.title == q.title),
            "DUPLICATE",
            "这一页已有相同书签。",
        )?;
        let entry = Bookmark {
            bookmark_id: random_id()?,
            page: q.page,
            title: q.title,
            excerpt: q.excerpt,
            saved: now(),
        };
        let output = json!(&entry);
        r.bookmarks.push(entry);
        r.bookmarks.sort_by_key(|e| e.page);
        r.removal = None;
        db.save(self.app)?;
        Ok(output)
    }

    pub(crate) fn offline_unbookmark(&self, q: OfflineUnbookmark) -> Result {
        let mut db = self.offline_index()?;
        let i = db.index(&q.offline_id)?;
        let r = &mut db.items[i];
        let index = r
            .bookmarks
            .iter()
            .position(|b| b.bookmark_id == q.bookmark_id && b.title == q.title)
            .ok_or_else(|| err("NOT_FOUND", "书签编号或标题不匹配。"))?;
        r.bookmarks.remove(index);
        r.removal = None;
        db.save(self.app)?;
        Ok(json!({"removed":true,"bookmark_id":q.bookmark_id}))
    }
}
