use super::*;
use crate::{catalog::NoticeInbox, schedule};
use std::collections::BTreeSet;

const MAX_PAGES: usize = 50;
const PAGE_BUDGET: usize = 5;
const LIST: &str = "https://notice.chaoxing.com/pc/notice/getNoticeList";

#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    #[default]
    All,
    Unread,
    Read,
    Unknown,
    Starred,
    LocalRead,
    LocalUnread,
    Reminders,
    Due,
    AwaitingReceipt,
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    All,
    Any,
    File,
    Work,
    Exam,
    Image,
    Task,
    Web,
    Other,
}

struct Source<'a> {
    c: &'a Client<'a>,
    seen_keys: BTreeSet<String>,
    markers: BTreeSet<String>,
    marker: String,
    count: usize,
    ended: bool,
}
impl<'a> Source<'a> {
    fn new(c: &'a Client<'a>) -> Self {
        Self {
            c,
            seen_keys: BTreeSet::new(),
            markers: BTreeSet::new(),
            marker: String::new(),
            count: 0,
            ended: false,
        }
    }
    fn page(&mut self) -> Result<Vec<Notice>> {
        require(
            !self.ended && self.count < MAX_PAGES,
            "INCOMPLETE_LIST",
            "通知检索已达本次翻页上限。",
        )?;
        if self.count > 0 {
            self.c.pause(180);
        }
        let raw = self
            .c
            .http
            .post(LIST)
            .header("Referer", PAGE)
            .form(&[
                ("type", "0"),
                ("notice_type", "0"),
                ("lastValue", self.marker.as_str()),
                ("sort", "0"),
                ("folderUUID", ""),
                ("kw", ""),
                ("startTime", ""),
                ("endTime", ""),
                ("gKw", ""),
                ("gName", ""),
                ("year", ""),
                ("tag", ""),
                ("fidsCode", ""),
                ("filterSenderPuids", ""),
                ("filterTags", ""),
            ])
            .single()
            .send()?;
        require(
            raw.status == 200,
            "UNKNOWN_PAGE",
            "收件箱发生跳转，请核对登录。",
        )?;
        let raw = raw.json()?;
        if !truth(&raw["status"]) {
            return Err(unknown());
        }
        let data = &raw["notices"];
        let rows = data["list"].as_array().ok_or_else(unknown)?;
        require(
            rows.len() <= 500,
            "INCOMPLETE_LIST",
            "通知页面超出可识别大小。",
        )?;
        let marker = string(&data["lastGetId"]);
        let explicit_more = matches!(string(&data["lastPage"]).as_str(), "false" | "0" | "False");
        self.ended = truth(&data["lastPage"]) || (!explicit_more && marker.is_empty());
        if !self.ended {
            require(
                !rows.is_empty()
                    && !marker.is_empty()
                    && marker.len() <= 512
                    && !marker.chars().any(char::is_control)
                    && self.markers.insert(marker.clone()),
                "INCOMPLETE_LIST",
                "通知翻页标记缺失或重复，请重新读取。",
            )?;
        }
        self.marker = marker;
        self.count += 1;
        rows.iter()
            .map(|raw| {
                let n = Notice::from_row(&self.c.owner, &self.c.who.uid, raw)?;
                require(
                    self.seen_keys.insert(n.key.clone()),
                    "AMBIGUOUS",
                    "通知编号重复，无法唯一定位，请刷新。",
                )?;
                Ok(n)
            })
            .collect()
    }
}

fn day(value: &str) -> Result<()> {
    if value.is_empty() {
        return Ok(());
    }
    require(
        value.len() == 10
            && schedule::parse_time(&format!("{value} 00:00"))
                .is_some_and(|t| t.date().to_string() == value),
        "BAD_DATE",
        "请使用有效的 YYYY-MM-DD 日期。",
    )
}
fn matches(q: &NoticeInbox, n: &Notice, meta: &Value) -> bool {
    let v = &n.view;
    let state = match q.status {
        Status::All => true,
        Status::Unread => v["unread"] == true,
        Status::Read => v["unread"] == false,
        Status::Unknown => v["unread"].is_null(),
        Status::Starred => meta["starred"] == true,
        Status::LocalRead => meta["read"] == true,
        Status::LocalUnread => meta["read"] == false,
        Status::Reminders => meta["remind_at"].is_number(),
        Status::Due => meta["due"] == true,
        Status::AwaitingReceipt => v["receipt_required"] == true && v["receipt_confirmed"] != true,
    };
    if !state
        || (!q.sender.trim().is_empty()
            && !string(&v["sender"])
                .to_lowercase()
                .contains(&q.sender.trim().to_lowercase()))
    {
        return false;
    }
    if !q.from_day.is_empty() || !q.through_day.is_empty() {
        let Some(d) = v["time"].as_str().and_then(|s| s.get(..10)) else {
            return false;
        };
        if day(d).is_err()
            || (!q.from_day.is_empty() && d < q.from_day.as_str())
            || (!q.through_day.is_empty() && d > q.through_day.as_str())
        {
            return false;
        }
    }
    if q.attachment != Kind::All
        && !n
            .files
            .iter()
            .any(|f| q.attachment == Kind::Any || f.item["kind"] == json!(q.attachment))
    {
        return false;
    }
    let needle = q.keyword.trim().to_lowercase();
    needle.is_empty()
        || [&v["title"], &v["body"], &v["sender"]]
            .into_iter()
            .chain(n.files.iter().map(|a| &a.item["title"]))
            .any(|value| string(value).to_lowercase().contains(&needle))
}

impl Client<'_> {
    pub(super) fn locate_notice(&self, key: &str) -> Result<Notice> {
        valid_key(key)?;
        let mut source = Source::new(self);
        while !source.ended {
            if let Some(item) = source.page()?.into_iter().find(|n| n.key == key) {
                return Ok(item);
            }
        }
        Err(err(
            "NOTICE_MISSING",
            "当前账号的收件箱未找到该通知，请刷新。",
        ))
    }
    pub(super) fn recent_notices(&self, count: usize) -> Result<(Vec<Notice>, bool)> {
        let mut source = Source::new(self);
        let mut rows = vec![];
        while !source.ended && source.count < PAGE_BUDGET && rows.len() < count {
            rows.extend(source.page()?);
        }
        let complete = source.ended && rows.len() <= count;
        rows.truncate(count);
        Ok((rows, complete))
    }
    pub(crate) fn notices(&self, keyword: &str, unread: bool, limit: usize) -> Result {
        let result = self.notice_inbox(NoticeInbox {
            keyword: keyword.into(),
            status: if unread { Status::Unread } else { Status::All },
            limit,
            attachment: Kind::All,
            sender: String::new(),
            from_day: String::new(),
            through_day: String::new(),
            cursor: String::new(),
        })?;
        Ok(result["items"].clone())
    }
    pub(crate) fn notice_inbox(&self, q: NoticeInbox) -> Result {
        day(&q.from_day)?;
        day(&q.through_day)?;
        require(
            q.keyword.chars().count() <= 160
                && q.sender.chars().count() <= 120
                && (q.from_day.is_empty()
                    || q.through_day.is_empty()
                    || q.from_day <= q.through_day)
                && (1..=100).contains(&q.limit),
            "INVALID_INPUT",
            "请核对筛选条件和起止日期。",
        )?;
        let local = self.notice_state()?;
        // Resume by replaying the official read-only list. The caller never controls
        // lastValue. Bind the complete preceding ID sequence, account, and filters.
        let mut chain = fingerprint(&(
            &self.scope,
            &q.keyword,
            &q.sender,
            &q.from_day,
            &q.through_day,
            q.status,
            q.attachment,
        ))?;
        let cursor_error = || {
            err(
                "NOTICE_CHANGED",
                "收件箱或筛选条件已变化，请从第一页重新查找。",
            )
        };
        let (skip, anchor) = if q.cursor.is_empty() {
            (0, chain.clone())
        } else {
            let (pos, seal) = q.cursor.rsplit_once('.').ok_or_else(bad)?;
            valid_key(seal)?;
            if seal != fingerprint(&(&self.scope, pos))? {
                return Err(cursor_error());
            }
            let (n, hash) = pos.split_once('.').ok_or_else(bad)?;
            valid_key(hash)?;
            let skip = n.parse::<usize>().map_err(|_| bad())?;
            require(
                skip > 0 && skip <= MAX_PAGES * 500,
                "INVALID_INPUT",
                "无效的通知分页位置。",
            )?;
            (skip, hash.to_owned())
        };
        let mut source = Source::new(self);
        let mut items = Vec::new();
        let (mut count, mut pages) = (0usize, 0usize);
        let mut cursor = Value::Null;
        let mut complete = false;
        let mut unread = 0;
        let mut unknown_state = 0;
        'pages: while !source.ended && source.count < MAX_PAGES {
            let rows = source.page()?;
            if count + rows.len() > skip {
                pages += 1;
            }
            let len = rows.len();
            for (i, n) in rows.into_iter().enumerate() {
                let meta = local.meta(&n.key);
                let included = matches(&q, &n, &meta);
                chain = fingerprint(&(&chain, &n.key, included))?;
                count += 1;
                if count == skip && chain != anchor {
                    return Err(cursor_error());
                }
                if count <= skip {
                    continue;
                }
                if included {
                    let mut row = n.summary(3000);
                    row["local"] = meta;
                    unread += usize::from(row["unread"] == true);
                    unknown_state += usize::from(row["unread"].is_null());
                    items.push(row);
                }
                let page_end = i + 1 == len;
                if items.len() == q.limit || (page_end && pages >= PAGE_BUDGET) {
                    complete = page_end && source.ended;
                    if !(complete || page_end && source.count == MAX_PAGES) {
                        let pos = format!("{count}.{chain}");
                        let seal = fingerprint(&(&self.scope, &pos))?;
                        cursor = json!(format!("{pos}.{seal}"));
                    }
                    break 'pages;
                }
            }
            if source.ended {
                complete = true;
            }
        }
        if skip > 0 && count <= skip {
            return Err(cursor_error());
        }
        Ok(
            json!({"items":items,"next_cursor":cursor,"complete":complete,"scanned":count-skip,
            "unread_on_page":unread,"unknown_on_page":unknown_state,"limit_reached":!complete && cursor.is_null(),
            "checked_at":now(),"local_summary":local.summary()}),
        )
    }
}
