use super::{NoteFormat, heading, validate_text};
use crate::{
    Client, catalog,
    common::*,
    storage::{self, MIB},
};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    time::Duration,
};

const DB: &str = "rust-notes.sqlite3";
const DEFAULT: &str = "unfiled";
const MAX_ITEMS: usize = 10_000;
const MAX_BYTES: u64 = 32 * MIB;
const SCHEMA: &str = "
CREATE TABLE owner(profile TEXT NOT NULL, identity TEXT NOT NULL);
CREATE TABLE books(id TEXT PRIMARY KEY NOT NULL,name TEXT NOT NULL UNIQUE,revision TEXT NOT NULL);
CREATE TABLE notes(id TEXT PRIMARY KEY NOT NULL,book TEXT NOT NULL REFERENCES books(id),
    record TEXT NOT NULL,origin TEXT UNIQUE);
CREATE INDEX by_book ON notes(book);
INSERT INTO books VALUES('unfiled','未分类','');
PRAGMA user_version=1;";

fn library_error() -> Problem {
    err(
        "NOTE_LIBRARY",
        "暂时无法读写本机笔记库，请检查数据文件和权限。",
    )
}
fn missing() -> Problem {
    err("NOTE_MISSING", "本账号中没有指定笔记，请刷新列表。")
}
fn stale() -> Problem {
    err("STALE", "内容已变化，请先核对最新版本。")
}
fn require_revision(actual: &str, expected: &str) -> Result<()> {
    if actual.is_empty() || actual != expected {
        Err(stale())
    } else {
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Origin {
    pub folder_path: String,
    pub note_id: String,
    pub revision: String,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Record {
    id: String,
    revision: String,
    title: String,
    body: String,
    reference: String,
    tags: Vec<String>,
    notebook_id: String,
    course: String,
    course_name: String,
    favorite: bool,
    pinned: bool,
    created_at: i64,
    updated_at: i64,
    deleted_at: Option<i64>,
    origin: Option<Origin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip_id: Option<String>,
}
fn check_course(course: &str) -> Result<()> {
    require(
        course.is_empty()
            || course
                .split_once(':')
                .is_some_and(|(c, k)| is_id(c) && is_id(k)),
        "BAD_COURSE",
        "课程关联请使用课程列表中的课程号和班号。",
    )
}
impl Record {
    fn validate(&self) -> Result<()> {
        heading(&self.title, 160)?;
        validate_text(&self.body, 50_000, true)?;
        validate_text(&self.course_name, 160, false)?;
        check_course(&self.course)?;
        require(
            !self.course.is_empty() || self.course_name.is_empty(),
            "BAD_COURSE",
            "课程名称需要对应的课程编号。",
        )?;
        require(
            !self.body.trim().is_empty() || !self.reference.is_empty() || !self.course.is_empty(),
            "EMPTY_NOTE",
            "请填写正文、收藏链接或关联课程。",
        )?;
        require(self.tags.len() <= 20, "BAD_TAG", "每条笔记最多 20 个标签。")?;
        let mut seen = BTreeSet::new();
        for tag in &self.tags {
            heading(tag, 32)?;
            require(
                !tag.contains([',', '，', '\n']) && seen.insert(tag.to_lowercase()),
                "BAD_TAG",
                "标签不能重复或包含逗号。",
            )?;
        }
        if !self.reference.is_empty() {
            let s = &self.reference;
            validate_text(s, 2048, false)?;
            require(
                s.starts_with("https://")
                    && !s.contains(['\\', '<', '>', '"', '\'', '?', '#'])
                    && !s.chars().any(char::is_whitespace)
                    && url::Url::parse(s).is_ok_and(|u| {
                        u.has_host()
                            && u.username().is_empty()
                            && u.password().is_none()
                            && u.query().is_none()
                            && u.fragment().is_none()
                    }),
                "BAD_REFERENCE",
                "仅保存无登录信息、查询参数或片段的 HTTPS 链接。",
            )?;
        }
        Ok(())
    }
    fn view(&self, books: &BTreeMap<String, Book>, full: bool) -> Result {
        let book = books.get(&self.notebook_id).ok_or_else(library_error)?;
        let mut out = json!({"id":self.id,"title":self.title,"revision":self.revision,"reference":self.reference,
            "tags":self.tags,"notebook_id":self.notebook_id,"notebook_name":book.name,
            "course":self.course,"course_name":self.course_name,"favorite":self.favorite,
            "pinned":self.pinned,"created_at":self.created_at,"updated_at":self.updated_at,
            "deleted_at":self.deleted_at,"origin":self.origin,"scope":"local"});
        if full {
            out["body"] = json!(self.body);
        } else {
            out["excerpt"] = json!(self.body.chars().take(150).collect::<String>());
        }
        Ok(out)
    }
}
#[derive(Serialize)]
struct Book {
    id: String,
    name: String,
    revision: String,
    count: usize,
    trash: usize,
}

fn books(db: &Connection) -> Result<BTreeMap<String, Book>> {
    let mut result = BTreeMap::new();
    let mut q = db.prepare("SELECT id,name,revision FROM books")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let id: String = r.get(0)?;
        result.insert(
            id.clone(),
            Book {
                id,
                name: r.get(1)?,
                revision: r.get(2)?,
                count: 0,
                trash: 0,
            },
        );
    }
    Ok(result)
}
fn validate_book(db: &Connection, id: &str) -> Result<()> {
    require(
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM books WHERE id=?1)",
            [id],
            |r| r.get(0),
        )?,
        "BOOK_MISSING",
        "本账号中没有此笔记本，请重新选择。",
    )
}
fn load(db: &Connection, id: &str) -> Result<Record> {
    let mut q = db.prepare("SELECT book,record FROM notes WHERE id=?1")?;
    let mut rows = q.query([id])?;
    let row = rows.next()?.ok_or_else(missing)?;
    let rec = decode(&row.get::<_, String>(1)?)?;
    require(
        rec.id == id && rec.notebook_id == row.get::<_, String>(0)?,
        "NOTE_LIBRARY",
        "笔记索引与内容不一致。",
    )?;
    Ok(rec)
}
fn decode(raw: &str) -> Result<Record> {
    serde_json::from_str(raw).map_err(|_| library_error())
}
fn millis() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}
fn save(db: &Connection, rec: &mut Record, insert: bool) -> Result {
    rec.validate()?;
    validate_book(db, &rec.notebook_id)?;
    rec.revision = random_id()?;
    rec.updated_at = millis().max(rec.updated_at.saturating_add(1));
    if insert {
        rec.id = random_id()?;
        rec.created_at = rec.updated_at;
    }
    let raw = serde_json::to_string(rec).map_err(|_| library_error())?;
    let (count, size): (i64, i64) = db.query_row(
        "SELECT count(*),coalesce(sum(length(cast(record AS BLOB))),0) FROM notes WHERE id<>?1",
        [&rec.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    require(
        count < MAX_ITEMS as i64 && size + raw.len() as i64 <= MAX_BYTES as i64,
        "LIBRARY_FULL",
        "本机笔记库已满。请导出备份并清理不再使用的条目。",
    )?;
    if insert {
        let source = rec
            .origin
            .as_ref()
            .map(|o| o.note_id.as_str())
            .or(rec.clip_id.as_deref());
        if let Some(cid) = source {
            require(
                !db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM notes WHERE origin=?1)",
                    [cid],
                    |r| r.get::<_, bool>(0),
                )?,
                "ALREADY_SAVED",
                "已有此内容的本机副本，请检查本机笔记与回收站。",
            )?;
        }
        db.execute(
            "INSERT INTO notes(id,book,record,origin) VALUES(?1,?2,?3,?4)",
            params![rec.id, rec.notebook_id, raw, source],
        )?;
    } else {
        require(
            db.execute(
                "UPDATE notes SET book=?2,record=?3 WHERE id=?1",
                params![rec.id, rec.notebook_id, raw],
            )? == 1,
            "NOTE_MISSING",
            "未更新指定笔记。",
        )?;
    }
    let saved = load(db, &rec.id)?;
    require_revision(&saved.revision, &rec.revision)?;
    saved.view(&books(db)?, true)
}

struct Filter {
    query: String,
    notebook_id: String,
    course: String,
    tag: String,
    favorites: bool,
    trash: bool,
}
impl Filter {
    fn check(&mut self, books: &BTreeMap<String, Book>) -> Result<()> {
        validate_text(&self.query, 200, false)?;
        validate_text(&self.tag, 32, false)?;
        check_course(&self.course)?;
        self.query = self.query.trim().to_lowercase();
        self.tag = self.tag.trim().to_lowercase();
        require(
            self.notebook_id.is_empty() || books.contains_key(&self.notebook_id),
            "BOOK_MISSING",
            "笔记本已移除，请刷新列表。",
        )
    }
    fn matches(&self, r: &Record, name: &str) -> bool {
        r.deleted_at.is_some() == self.trash
            && (!self.favorites || r.favorite)
            && (self.notebook_id.is_empty() || self.notebook_id == r.notebook_id)
            && (self.course.is_empty() || self.course == r.course)
            && (self.tag.is_empty() || r.tags.iter().any(|s| s.to_lowercase() == self.tag))
            && (self.query.is_empty()
                || [&r.title, &r.course_name, &r.reference, &r.course, &r.body]
                    .into_iter()
                    .map(String::as_str)
                    .chain(std::iter::once(name))
                    .chain(r.tags.iter().map(String::as_str))
                    .any(|v| v.to_lowercase().contains(&self.query)))
    }
}

// Account locks serialize writers, exports, and deletion of the last empty database.
// A read on a new account uses memory only. Never create a persistent empty library.
impl Client<'_> {
    fn with_notes<T>(&self, write: bool, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let _reader_lock = if write {
            None
        } else {
            Some(self.app.lock_account()?)
        };
        // macOS resolves /var through /private. Resolve the private directory
        // alone so SQLite can still reject a symlink at the final component.
        storage::private_dir(self.app.paths.root())?;
        let p = self.app.paths.root().canonicalize()?.join(DB);
        let exists = p.try_exists()?;
        require(!p.is_symlink(), "UNSAFE_FILE", "笔记库不能为链接。")?;
        let use_disk = write || exists;
        let handle = if write && !exists {
            Some(
                tempfile::NamedTempFile::new_in(self.app.paths.root())?
                    .persist_noclobber(&p)
                    .map_err(|e| e.error)?,
            )
        } else if use_disk {
            Some(storage::private_rw(&p)?)
        } else {
            None
        };
        let result = (|| {
            let mut db = if use_disk {
                let flags = if write {
                    OpenFlags::SQLITE_OPEN_READ_WRITE
                } else {
                    OpenFlags::SQLITE_OPEN_READ_ONLY
                };
                Connection::open_with_flags(&p, flags | OpenFlags::SQLITE_OPEN_NOFOLLOW)?
            } else {
                Connection::open_in_memory()?
            };
            db.busy_timeout(Duration::from_secs(2))?;
            db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON; PRAGMA temp_store=MEMORY;")?;
            let tx = db.transaction_with_behavior(if write {
                TransactionBehavior::Immediate
            } else {
                TransactionBehavior::Deferred
            })?;
            if !exists {
                tx.execute_batch(SCHEMA)?;
                tx.execute(
                    "INSERT INTO owner VALUES(?1,?2)",
                    params![self.app.account_id(), self.owner],
                )?;
            }
            let ver: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            require(
                ver == 1,
                "NOTE_VERSION",
                "无法识别本机笔记库版本，请保留原文件。",
            )?;
            let (profile, owner): (String, String) =
                tx.query_row("SELECT profile,identity FROM owner", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
            require(
                profile == self.app.account_id() && owner == self.owner,
                "ACCOUNT_CHANGED",
                "笔记库所属身份与当前登录不符。",
            )?;
            let data = f(&tx)?;
            self.verify_generation()?;
            let empty=write && tx.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM notes) AND NOT EXISTS(SELECT 1 FROM books WHERE id<>'unfiled')",
                [],|r|r.get::<_,bool>(0))?;
            tx.commit()?;
            Ok((data, empty))
        })();
        drop(handle);
        if write && (result.as_ref().is_ok_and(|(_, empty)| *empty) || (!exists && result.is_err()))
        {
            self.app.paths.remove(DB)?;
        }
        result.map(|(data, _)| data).map_err(|e: Problem| {
            if e.code == "JOURNAL" {
                library_error()
            } else {
                e
            }
        })
    }

    pub(crate) fn notes(&self, q: catalog::Notes) -> Result {
        self.with_notes(false, |db| {
            let mut books = books(db)?;
            let mut filter = Filter {
                query: q.query,
                notebook_id: q.notebook_id,
                course: q.course,
                tag: q.tag,
                favorites: q.favorites,
                trash: q.trash,
            };
            filter.check(&books)?;
            let mut counts = [0usize; 3];
            let mut tags = BTreeSet::new();
            let mut courses = BTreeMap::new();
            let mut hits = vec![];
            let mut stmt = db.prepare("SELECT id,book,record FROM notes")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let record = decode(&row.get::<_, String>(2)?)?;
                let book = books
                    .get_mut(&record.notebook_id)
                    .ok_or_else(library_error)?;
                if record.id != row.get::<_, String>(0)?
                    || record.notebook_id != row.get::<_, String>(1)?
                {
                    return Err(library_error());
                }
                if record.deleted_at.is_some() {
                    counts[2] += 1;
                    book.trash += 1
                } else {
                    counts[0] += 1;
                    counts[1] += usize::from(record.favorite);
                    book.count += 1
                }
                for tag in &record.tags {
                    tags.insert(tag.clone());
                }
                if !record.course.is_empty() {
                    courses.insert(record.course.clone(), record.course_name.clone());
                }
                if filter.matches(&record, &book.name) {
                    hits.push((record.pinned, record.updated_at, record.id))
                }
            }
            hits.sort_unstable_by(|a, b| b.cmp(a));
            let items = hits
                .iter()
                .skip(q.offset)
                .take(q.limit)
                .map(|(_, _, id)| load(db, id)?.view(&books, false))
                .collect::<Result<Vec<_>>>()?;
            let next = q.offset.saturating_add(items.len());
            let mut sorted = books.into_values().collect::<Vec<_>>();
            sorted.sort_by_key(|r| (r.id != DEFAULT, r.name.to_lowercase()));
            let courses = courses
                .into_iter()
                .map(|(key, name)| json!({"key":key,"name":name}))
                .collect::<Vec<_>>();
            Ok(
                json!({"scope":"local","items":items,"total":hits.len(),"offset":q.offset,
                "next_offset":(next<hits.len()).then_some(next),
                "counts":{"all":counts[0],"favorites":counts[1],"trash":counts[2]},
                "notebooks":sorted,"courses":courses,"tags":tags}),
            )
        })
    }

    pub(crate) fn note(&self, id: &str) -> Result {
        self.with_notes(false, |db| load(db, id)?.view(&books(db)?, true))
    }

    pub(crate) fn save_note(&self, q: catalog::SaveNote) -> Result {
        self.with_notes(true, |db| {
            let new = q.note_id.is_empty();
            let mut rec = if new {
                require(
                    q.revision.is_empty(),
                    "INVALID_INPUT",
                    "新建笔记不能指定旧版本。",
                )?;
                Record {
                    notebook_id: DEFAULT.into(),
                    ..Default::default()
                }
            } else {
                let rec = load(db, &q.note_id)?;
                require_revision(&rec.revision, &q.revision)?;
                require(rec.deleted_at.is_none(), "IN_TRASH", "请先从回收站恢复。")?;
                rec
            };
            if let Some(v) = q.title {
                rec.title = v;
            }
            if let Some(v) = q.body {
                rec.body = v.replace("\r\n", "\n");
            }
            if let Some(v) = q.reference {
                rec.reference = v;
            }
            if let Some(v) = q.tags {
                rec.tags = v;
            }
            if let Some(v) = q.notebook_id {
                rec.notebook_id = v;
            }
            if let Some(v) = q.course {
                if v != rec.course {
                    rec.course_name.clear()
                }
                rec.course = v;
            }
            if let Some(v) = q.course_name {
                rec.course_name = v;
            }
            if let Some(v) = q.favorite {
                rec.favorite = v;
            }
            if let Some(v) = q.pinned {
                rec.pinned = v;
            }
            save(db, &mut rec, new)
        })
    }
    pub(super) fn keep_cloud_note(
        &self,
        origin: Origin,
        title: String,
        body: String,
        q: catalog::ImportCloudNote,
    ) -> Result {
        self.with_notes(true, |db| {
            let mut rec = Record {
                origin: Some(origin),
                title,
                body,
                notebook_id: if q.notebook_id.is_empty() {
                    DEFAULT.into()
                } else {
                    q.notebook_id
                },
                tags: q.tags,
                course: q.course,
                course_name: q.course_name,
                favorite: q.favorite,
                ..Default::default()
            };
            save(db, &mut rec, true)
        })
    }
    pub(crate) fn trash_note(&self, id: &str, revision: &str, trash: bool) -> Result {
        self.with_notes(true, |db| {
            let mut rec = load(db, id)?;
            require_revision(&rec.revision, revision)?;
            require(
                rec.deleted_at.is_none() == trash,
                "STALE",
                "笔记状态已经改变。",
            )?;
            rec.deleted_at = trash.then(millis);
            save(db, &mut rec, false)
        })
    }
    pub(crate) fn purge_note(&self, q: catalog::PurgeNote) -> Result {
        self.with_notes(true, |db| {
            let rec = load(db, &q.note_id)?;
            require_revision(&rec.revision, &q.revision)?;
            require(
                rec.deleted_at.is_some() && q.title == rec.title && q.permanent,
                "CONFIRM_REQUIRED",
                "仅能永久删除回收站中本人确认过完整标题的本机条目。",
            )?;
            require(
                db.execute("DELETE FROM notes WHERE id=?1", [&rec.id])? == 1,
                "STALE",
                "未找到待删除条目。",
            )?;
            Ok(json!({"scope":"local","id":rec.id,"removed":true}))
        })
    }
    pub(crate) fn save_notebook(&self, q: catalog::SaveNotebook) -> Result {
        heading(&q.name, 80)?;
        self.with_notes(true,|db|{
            let other=books(db)?;
            require(!other.values().any(|b|b.id!=q.notebook_id && b.name.to_lowercase()==q.name.to_lowercase()),
                "DUPLICATE","本机已有同名笔记本。")?;
            let id=if q.notebook_id.is_empty(){
                require(q.revision.is_empty() && other.len()<=256,"BOOK_LIMIT","请勿指定旧版本，最多创建 256 个笔记本。")?;
                random_id()?
            }else{
                let b=other.get(&q.notebook_id).ok_or_else(missing)?;
                require_revision(&b.revision,&q.revision)?;
                q.notebook_id
            };
            let revision=random_id()?;
            db.execute("INSERT INTO books(id,name,revision) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET name=excluded.name,revision=excluded.revision",params![id,q.name,revision])?;
            Ok(json!({"scope":"local","id":id,"name":q.name,"revision":revision}))
        })
    }
    pub(crate) fn remove_notebook(&self, q: catalog::RemoveNotebook) -> Result {
        self.with_notes(true, |db| {
            let mut all = books(db)?;
            let b = all.remove(&q.notebook_id).ok_or_else(missing)?;
            require_revision(&b.revision, &q.revision)?;
            require(
                b.name == q.name && b.id != DEFAULT,
                "CONFIRM_REQUIRED",
                "请核对笔记本名称。",
            )?;
            require(
                !db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM notes WHERE book=?1)",
                    [&b.id],
                    |r| r.get::<_, bool>(0),
                )?,
                "BOOK_NOT_EMPTY",
                "请先移走笔记与回收站中的条目。",
            )?;
            db.execute("DELETE FROM books WHERE id=?1", [&b.id])?;
            Ok(json!({"scope":"local","id":b.id,"removed":true}))
        })
    }

    pub(crate) fn export_notes(&self, q: catalog::ExportNotes) -> Result {
        self.with_notes(true, |db| {
            let books = books(db)?;
            let mut filter = Filter {
                query: q.query,
                notebook_id: q.notebook_id,
                course: q.course,
                tag: q.tag,
                favorites: q.favorites,
                trash: q.trash,
            };
            filter.check(&books)?;
            let mut matches = Vec::new();
            let mut stmt = db.prepare("SELECT record FROM notes")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let rec = decode(&row.get::<_, String>(0)?)?;
                let book = books.get(&rec.notebook_id).ok_or_else(library_error)?;
                if (q.note_id.is_empty() || q.note_id == rec.id) && filter.matches(&rec, &book.name)
                {
                    rec.validate()?;
                    matches.push(rec);
                }
            }
            require(
                !matches.is_empty(),
                "EMPTY_EXPORT",
                "没有符合条件的本机笔记。",
            )?;
            matches.sort_by(|a, b| {
                (b.pinned, b.updated_at, &b.id).cmp(&(a.pinned, a.updated_at, &a.id))
            });
            let (ext, bytes) = match q.format {
                NoteFormat::Markdown => {
                    let mut text = String::from("# 本机笔记与收藏\n\n");
                    for rec in &matches {
                        let book = &books.get(&rec.notebook_id).ok_or_else(library_error)?.name;
                        let _ = writeln!(text, "## {}\n", escape(&rec.title));
                        let labels = [
                            Some(book.as_str()),
                            (!rec.course.is_empty()).then_some(rec.course.as_str()),
                            (!rec.course_name.is_empty()).then_some(rec.course_name.as_str()),
                            rec.favorite.then_some("收藏"),
                            rec.pinned.then_some("置顶"),
                            rec.deleted_at.is_some().then_some("回收站"),
                        ];
                        let meta = labels
                            .into_iter()
                            .flatten()
                            .chain(rec.tags.iter().map(String::as_str))
                            .map(escape)
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let _ = writeln!(text, "{meta}\n");
                        if !rec.reference.is_empty() {
                            let _ = writeln!(text, "    {}\n", rec.reference);
                        }
                        // Render input verbatim as Markdown code, never as embedded HTML, images or links.
                        code_block(&mut text, &rec.body);
                    }
                    ("md", text.into_bytes())
                }
                NoteFormat::Json => {
                    let records = matches
                        .iter()
                        .map(|r| r.view(&books, true))
                        .collect::<Result<Vec<_>>>()?;
                    (
                        "json",
                        serde_json::to_vec_pretty(
                            &json!({"format":"axxt-notes-v1","items":records}),
                        )
                        .map_err(|_| library_error())?,
                    )
                }
            };
            let name = format!(
                "notes-{}-{}.{}",
                crate::schedule::beijing().date(),
                &random_id()?[..8],
                ext
            );
            require(
                bytes.len() <= MAX_BYTES as usize,
                "FILE_TOO_LARGE",
                "导出结果超过 32 MiB，请按课程、标签或笔记本分别导出。",
            )?;
            let mut out = self.store_registered(&name, &bytes)?;
            out["scope"] = json!("local");
            out["count"] = json!(matches.len());
            Ok(out)
        })
    }
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            _ => {
                if c.is_ascii_punctuation() {
                    out.push('\\');
                }
                out.push(c);
            }
        }
    }
    out
}

impl Client<'_> {
    pub(super) fn store_clip(
        &self,
        q: catalog::SaveShare,
        card: super::share::Clip,
        block: String,
    ) -> Result {
        self.with_notes(true, |db| {
            let new = q.append_to.is_empty();
            let mut note = if new {
                require(
                    q.append_revision.is_empty(),
                    "INVALID_INPUT",
                    "新建摘录不接受追加版本。",
                )?;
                let clip_id = format!(
                    "clip:{}",
                    fingerprint(&(&self.owner, &q.source, &block, &q.title, &q.notebook_id))?
                );
                Record {
                    title: if q.title.is_empty() {
                        card.title
                    } else {
                        q.title
                    },
                    course: card.course,
                    course_name: card.course_name,
                    notebook_id: if q.notebook_id.is_empty() {
                        DEFAULT.into()
                    } else {
                        q.notebook_id
                    },
                    clip_id: Some(clip_id),
                    ..Default::default()
                }
            } else {
                require(
                    q.title.is_empty() && q.notebook_id.is_empty(),
                    "INVALID_INPUT",
                    "追加摘录不更改目标笔记的标题和笔记本。",
                )?;
                let current = load(db, &q.append_to)?;
                require_revision(&current.revision, &q.append_revision)?;
                require(
                    current.deleted_at.is_none(),
                    "IN_TRASH",
                    "请先恢复目标笔记。",
                )?;
                require(
                    !current.body.contains(&block),
                    "ALREADY_SAVED",
                    "此笔记中已包含同一段引用。",
                )?;
                current
            };
            for tag in std::iter::once(card.label.to_owned()).chain(q.tags) {
                if !note.tags.iter().any(|t| t.eq_ignore_ascii_case(&tag)) {
                    note.tags.push(tag);
                }
            }
            if !note.body.is_empty() {
                note.body.push_str("\n\n");
            }
            note.body.push_str(&block);
            note.favorite |= q.favorite;
            let mut result = save(db, &mut note, new)?;
            result["appended"] = json!(!new);
            result["source_label"] = json!(card.label);
            result["uploaded"] = json!(false);
            Ok(result)
        })
    }
    pub(crate) fn stage_notes(&self, q: catalog::StageNotes) -> Result {
        require(
            !q.items.is_empty()
                && q.items.len() <= 20
                && q.name.ends_with(".md")
                && q.name.len() <= 190
                && storage::filename(&q.name)? == q.name
                && super::share::neutralize(&q.name) == q.name,
            "INVALID_INPUT",
            "请选择 1 至 20 条笔记，填写不含路径的 .md 文件名。",
        )?;
        self.with_notes(true,|db|{
            let mut seen=BTreeSet::new();
            let mut md=String::new();
            let mut filtered=false;
            for item in &q.items {
                require(seen.insert(&item.note_id),"DUPLICATE","请勿重复选择同一条笔记。")?;
                let record=load(db,&item.note_id)?;
                require_revision(&record.revision,&item.revision)?;
                require(record.deleted_at.is_none(),"IN_TRASH","回收站中的笔记不能直接生成待交文件。")?;
                let title=super::share::neutralize(&record.title);
                let text=super::share::neutralize(&record.body);
                filtered|=title!=record.title||text!=record.body||!record.reference.is_empty();
                let _=writeln!(md,"## {}\n",escape(&title));
                if text.trim().is_empty() {
                    let _=writeln!(md,"原笔记未填写正文。\n");
                }else{
                    staged_markdown(&mut md,&text);
                }
                require(md.chars().count()<=58_000,"FILE_TOO_LARGE","待交预览过长，请分批选择笔记。")?;
            }
            require(clean(&md,60_000)==md,"INVALID_PREVIEW","未能完整呈现待交内容。")?;
            let confirmation=fingerprint(&("stage-notes-v1",&self.scope,self.app.account_id(),&q.name,&q.items,&md))?;
            if q.confirmation.is_empty() {
                return Ok(json!({"scope":"local","state":"awaiting_confirmation","name":q.name,"count":q.items.len(),
                    "markdown":md,"bytes":md.len(),"filtered":filtered,"confirmation":confirmation,"uploaded":false,
                    "instruction":"按显示顺序核对文件名和全部正文。仅创建本机待交文件，不提交作业或发送消息。"}))
            }
            require_revision(&confirmation,&q.confirmation)?;
            self.verify_generation()?;
            let mut result=self.app.inbox_create_text(&q.name,&md)?;
            result["count"]=json!(q.items.len());
            result["scope"]=json!("local");
            result["filtered"]=json!(filtered);
            Ok(result)
        })
    }
}

fn code_block(out: &mut String, body: &str) {
    let run = body
        .split(|c| c != '\u{60}')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let fence = "\u{60}".repeat(run.max(2) + 1);
    let _ = writeln!(out, "{fence}\n{body}\n{fence}\n");
}

// Keep quotation blocks and comments legible while ensuring user-supplied
// Markdown, HTML and remote images remain inert as data.
fn staged_markdown(out: &mut String, body: &str) {
    for line in body.lines() {
        if let Some(source) = line.strip_prefix("来源 · ") {
            let _ = writeln!(out, "**来源** · {}", escape(source));
        } else if let Some(quote) = line.strip_prefix("> ") {
            let _ = writeln!(out, "> {}  ", escape(quote));
        } else if line == "我的批注" {
            let _ = writeln!(out, "**我的批注**  ");
        } else if line.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "{}  ", escape(line));
        }
    }
    out.push('\n');
}
