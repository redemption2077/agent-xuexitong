//! Project one explicitly selected, verified source into local plain text.
//! The destination is always a local note or the current account's staging
//! directory. No share URLs, chat metadata, protocol IDs or stored credentials.
use super::{heading, validate_text};
use crate::{Client, catalog, common::*, library::LectureChannel};
use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

/// A locator, never user-provided content or a destination URL.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ShareSource {
    Course {
        course: String,
    },
    Material {
        course: String,
        file_id: String,
        #[serde(default)]
        folder: String,
    },
    Homework {
        course: String,
        work_id: String,
    },
    GroupTopic {
        group_id: String,
        topic_id: String,
        #[serde(default)]
        query: String,
        #[serde(default = "crate::community::first_page")]
        page: usize,
    },
    CloudNote {
        folder_path: String,
        note_id: String,
    },
    Offline {
        offline_id: String,
        page: usize,
    },
    Book {
        book_id: String,
    },
    Lecture {
        channel: LectureChannel,
        id: String,
    },
    Message {
        chat_id: String,
        message_id: String,
        #[serde(default)]
        before: u64,
    },
}
impl ShareSource {
    pub(crate) fn verify_online(&self) -> bool {
        // Book and lecture calls use the core's anonymous public transport.
        !matches!(
            self,
            Self::Offline { .. } | Self::Book { .. } | Self::Lecture { .. }
        )
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NoteSelection {
    pub note_id: String,
    pub revision: String,
}
pub(super) fn neutralize(raw: &str) -> String {
    static LINKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?i)(?:(?:[a-z][a-z0-9+.-]{1,18}:)?//|www\.|(?:data|javascript|mailto|tel):|(?:[a-z0-9-]+\.)+[a-z]{2,32}/)[^\s<>"']+|\b(?:urltoken|_uid|puid|uid|cpi|enc|token|ticket|access_token|authkey|authorization|password|cookie|objectid|bbsid|shareurl|qr_link|knowledgeenc|stuenc)\s*[:=]\s*\S+"#
    ).expect("literal link filter")
    });
    let text = clean(&raw.replace("\r\n", "\n").replace('\r', "\n"), 60_000);
    LINKS.replace_all(&text, "[链接或凭据已省略]").into_owned()
}
fn single(rows: &Value, field: &str, id: &str) -> Result {
    let mut hits = rows["items"]
        .as_array()
        .ok_or_else(unknown)?
        .iter()
        .filter(|r| r[field] == id);
    let row = hits.next().ok_or_else(stale)?;
    if hits.next().is_some() {
        return Err(stale());
    }
    Ok(row.clone())
}
fn stale() -> Problem {
    err("STALE", "来源内容或账号已变化，请重新打开原条目并核对。")
}
fn joined(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}
fn safe_label(s: &str) -> String {
    neutralize(s)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(160)
        .collect::<String>()
        .trim()
        .into()
}

#[derive(Serialize)]
pub(super) struct Clip {
    pub label: &'static str,
    pub title: String,
    pub source_line: String,
    pub text: String,
    pub course: String,
    pub course_name: String,
    pub filtered: bool,
    pub revision: String,
}
impl Clip {
    fn new(label: &'static str, title: &str, metadata: &str, text: &str) -> Self {
        let clean = neutralize(text);
        let checked = safe_label(title);
        let title = if checked.is_empty() {
            label.into()
        } else {
            checked
        };
        let info = safe_label(metadata);
        let source_line = joined(&[label, &title, &info]);
        let text = clean.trim().to_owned();
        let filtered = text.contains("[链接或凭据已省略]")
            || text.contains("[敏感内容已省略]")
            || source_line.contains("[链接或凭据已省略]")
            || source_line.contains("[敏感内容已省略]");
        Self {
            label,
            title,
            source_line,
            text,
            course: String::new(),
            course_name: String::new(),
            filtered,
            revision: String::new(),
        }
    }
    fn attach(mut self, course: &crate::courses::Course) -> Self {
        self.course = course.key.clone();
        self.course_name = safe_label(&course.name);
        self
    }
}
impl Client<'_> {
    fn make_clip(&self, s: &ShareSource) -> Result<Clip> {
        use ShareSource::*;
        let mut evidence = Value::Null;
        let mut clip = match s {
            Course { course } | Material { course, .. } | Homework { course, .. } => {
                let c = self.course(course)?;
                if c.key != *course {
                    return Err(stale());
                }
                let row = match s {
                    Material {
                        file_id, folder, ..
                    } => {
                        let list = self.materials(course, folder, "")?;
                        let file = single(&list, "id", file_id)?;
                        if !file["open_folder"].is_null() || file["folder"] != *folder {
                            return Err(stale());
                        }
                        let name = string(&file["name"]);
                        Clip::new(
                            "课程资料",
                            &name,
                            &c.name,
                            &format!("《{}》课程资料\n文件名：{name}", c.name),
                        )
                    }
                    Homework { work_id, .. } => {
                        let task = self.work(&c, work_id)?;
                        Clip::new(
                            "作业信息",
                            &task.title,
                            &c.name,
                            &format!("《{}》\n{}\n状态：{}", c.name, task.title, task.status),
                        )
                    }
                    _ => Clip::new("课程", &c.name, "", &joined(&[&c.name, &c.teacher])),
                };
                row.attach(&c)
            }
            GroupTopic {
                group_id,
                topic_id,
                query,
                page,
            } => {
                let r = self.group_topic(catalog::GroupTopic {
                    group_id: group_id.clone(),
                    topic_id: topic_id.clone(),
                    query: query.clone(),
                    page: *page,
                    reply_page: 1,
                })?;
                evidence = r["revision"].clone();
                Clip::new(
                    "小组话题",
                    &string(&r["title"]),
                    &string(&r["name"]),
                    &string(&r["content"]),
                )
            }
            CloudNote {
                folder_path,
                note_id,
            } => {
                let r = self.cloud_note(folder_path, note_id)?;
                evidence = r["revision"].clone();
                let mut data = Clip::new(
                    "学习通笔记",
                    &string(&r["title"]),
                    "文字副本",
                    &string(&r["body"]),
                );
                data.filtered |= r["filtered"] == true;
                data
            }
            Offline { offline_id, page } => {
                let r = self.offline_read(offline_id, Some(*page))?;
                require(
                    r["verified"] == true
                        && r["state"] == "ready"
                        && r["page"] == *page
                        && r["text"].is_string(),
                    "NO_TEXT",
                    "仅支持已核对的离线文字页，图片、PDF 或未完成下载的资料不可摘录。",
                )?;
                evidence = r["sha256"].clone();
                Clip::new(
                    "离线摘录",
                    &string(&r["name"]),
                    &format!("第 {} 页", page.saturating_add(1)),
                    &string(&r["text"]),
                )
            }
            Book { book_id } => {
                let r = self.app.book_detail(book_id)?;
                if r["book_id"] != *book_id {
                    return Err(stale());
                }
                evidence = r["revision"].clone();
                let (title, author, publisher, year) = (
                    string(&r["title"]),
                    string(&r["author"]),
                    string(&r["publisher"]),
                    string(&r["published"]),
                );
                let entry = joined(&[&author, &publisher, &year]);
                Clip::new(
                    "图书书目",
                    &title,
                    &entry,
                    &format!("《{title}》\n{entry}\n{}", string(&r["summary"])),
                )
            }
            Lecture { channel, id } => {
                let data = self.app.library_lectures(*channel, "")?;
                let row = single(&data, "id", id)?;
                let names = row["teachers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|r| string(&r["name"]))
                    .collect::<Vec<_>>()
                    .join("、");
                let title = string(&row["title"]);
                let meta = joined(&[&names, &string(&row["published"])]);
                Clip::new(
                    "讲座简介",
                    &title,
                    &meta,
                    &format!("{title}\n{meta}\n{}", string(&row["intro"])),
                )
            }
            Message {
                chat_id,
                message_id,
                before,
            } => {
                require(
                    !chat_id.is_empty() && !message_id.is_empty(),
                    "INVALID_INPUT",
                    "请指定一条可见文本消息。",
                )?;
                let d = self.messages(catalog::Messages {
                    chat_id: chat_id.clone(),
                    query: String::new(),
                    limit: 50,
                    anchor: message_id.clone(),
                    radius: 1,
                    before: *before,
                    filter: "text".into(),
                })?;
                let row = single(&d, "id", message_id)?;
                require(
                    row["kind"] == "text",
                    "NO_TEXT",
                    "仅能引用单条可见的文字消息。",
                )?;
                Clip::new("消息摘录", "文字消息", "", &string(&row["text"]))
            }
        };
        require(!clip.text.is_empty(), "NO_TEXT", "此来源没有可引用的文字。")?;
        clip.revision = fingerprint(&(&self.scope, s, &clip, &evidence))?;
        Ok(clip)
    }
    pub(crate) fn share_preview(&self, s: &ShareSource) -> Result {
        let c = self.make_clip(s)?;
        let mut data = json!(c);
        data["scope"] = json!("local");
        data["account_id"] = json!(self.app.account_id());
        data["instruction"] = json!(
            "仅取本人选定的文字，不上传或发送。确认后用同一来源、版本和原文调用 save_share。"
        );
        Ok(data)
    }
    pub(crate) fn save_share(&self, q: catalog::SaveShare) -> Result {
        let card = self.make_clip(&q.source)?;
        if card.revision != q.revision {
            return Err(stale());
        }
        let fragment = q.excerpt.trim();
        require(
            !fragment.is_empty()
                && fragment.chars().count() <= 12_000
                && card.text.contains(fragment),
            "BAD_EXCERPT",
            "请从刚核对的文字中选取一段连续原文，最多 12000 字。",
        )?;
        validate_text(&q.comment, 3000, true)?;
        require(
            neutralize(&q.comment) == q.comment
                && neutralize(&q.title) == q.title
                && q.tags.iter().all(|v| neutralize(v) == *v),
            "BAD_REFERENCE",
            "标题、批注及标签不能含链接或凭据。",
        )?;
        if !q.title.is_empty() {
            heading(&q.title, 160)?;
        }
        let mut block = format!(
            "来源 · {}\n\n{}",
            card.source_line,
            fragment
                .lines()
                .map(|l| format!("> {l}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        if !q.comment.trim().is_empty() {
            block.push_str(&format!("\n\n我的批注\n{}", q.comment.trim()));
        }
        self.store_clip(q, card, block)
    }
}
