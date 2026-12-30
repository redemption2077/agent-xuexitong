//! Student live classes. Resolve each target again against the current account.
//! Viewing is always through the official page. No media URL, stream or attendance write.
use crate::{
    auth::Client,
    catalog::{LiveClass, LiveClasses, PrepareLiveClass},
    chapters::cards_page,
    common::*,
    courses::Course,
    dom,
    journal::Preview,
    net::{MOBILE, invalid_url},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) mod desktop;
mod info;
mod share;
pub(crate) use share::{lesson_kind, shared_url};
#[cfg(test)]
mod tests;

const ROOM: &str = "https://zhibo.chaoxing.com/";
const TTL: i64 = 120;

// Accept only the exact public room shape present on a student activity.
// Do not follow deep links or reconstruct course-specific player query strings.
pub(crate) fn room_number(raw: &str) -> Option<&str> {
    raw.strip_prefix(ROOM)
        .filter(|s| is_id(s) && !s.starts_with('0'))
}

fn activity_page(c: &Course) -> Result<Url> {
    Url::parse_with_params(
        &format!("{MOBILE}/page/active/stuActiveList"),
        [
            ("courseid", id(&c.id)?),
            ("clazzid", id(&c.class)?),
            ("cpi", id(&c.cpi)?),
            ("ut", "s"),
        ],
    )
    .map_err(|_| invalid_url())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
enum Locator {
    Activity {
        activity_id: String,
    },
    Chapter {
        chapter_id: String,
        page: usize,
        card_index: usize,
    },
}

impl Locator {
    fn parse(
        activity_id: String,
        chapter_id: String,
        page: Option<usize>,
        card_index: Option<usize>,
    ) -> Result<Self> {
        match (
            activity_id.is_empty(),
            chapter_id.is_empty(),
            page,
            card_index,
        ) {
            (false, true, None, None) => {
                id(&activity_id)?;
                Ok(Self::Activity { activity_id })
            }
            (true, false, Some(page), Some(card_index)) if page < 32 && card_index < 512 => {
                id(&chapter_id)?;
                Ok(Self::Chapter {
                    chapter_id,
                    page,
                    card_index,
                })
            }
            _ => Err(err(
                "INVALID_INPUT",
                "请提供活动编号，或使用列表中的章节编号、页码和卡片下标。",
            )),
        }
    }
    fn card(chapter_id: &str, row: &Value) -> Result<Self> {
        let n = |v: &Value| v.as_u64().and_then(|v| usize::try_from(v).ok());
        Self::parse(
            String::new(),
            chapter_id.to_owned(),
            n(&row["page"]),
            n(&row["card_index"]),
        )
    }
}

struct Target {
    view: Value,
    entry: Url,
    // Passed only to the in-process page observer to locate the matching visible card.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    focus: Value,
}

impl Target {
    fn new(
        client: &Client<'_>,
        c: &Course,
        location: &Locator,
        mut view: Value,
        entry: Url,
        focus: Value,
    ) -> Result<Self> {
        view["course"] = json!(c.key);
        view["course_name"] = json!(c.name);
        view["locator"] = json!(location);
        // Watch figures and a teacher's unrelated uploads can change during a preview.
        // Bind the class, page, underlying card, room, admission state and current login.
        view["revision"] = json!(fingerprint(&json!([
            client.scope,
            c.key,
            c.name,
            location,
            entry.as_str(),
            focus,
            view["title"],
            view["type"],
            view["phase"],
            view["starts_at"],
            view["ends_at"],
            view["requires_person"],
            view["can_open"]
        ]))?);
        Ok(Self {
            view,
            entry,
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            focus,
        })
    }

    fn check(&self, revision: &str) -> Result<()> {
        crate::classroom::match_revision(&self.view, revision)?;
        require(
            self.view["can_open"] == true,
            "NOT_AVAILABLE",
            "直播尚未开始，或平台未开放回看。",
        )
    }
}

fn activity_entry(client: &Client<'_>, c: &Course, row: &Value) -> Result<Target> {
    let kind = int(&row["type_id"]).ok_or_else(unknown)?;
    require(
        matches!(kind, 17 | 40 | 51 | 56 | 64),
        "WRONG_ACTIVITY",
        "请选择直播、PPT 课堂、同步课堂、超星课堂或腾讯会议。",
    )?;
    let activity_id = string(&row["id"]);
    id(&activity_id)?;
    let location = Locator::Activity {
        activity_id: activity_id.clone(),
    };
    let (phase, status) = match int(&row["status_code"]) {
        Some(0) => ("upcoming", "未开始"),
        Some(1) => ("live", "进行中"),
        Some(2) => ("ended", "已结束"),
        _ => ("unknown", "状态待核实"),
    };
    let supplied = row["_lesson_entry"].as_str().and_then(shared_url);
    let (entry, route, guide) = match (kind, supplied) {
        (17, Some(("room", url))) => (
            url,
            "room",
            "在官方直播间观看。已结束的直播能否回看，以发布人设置为准。",
        ),
        (40 | 51, Some(("sync", url))) if phase == "live" => {
            (url, "sync", "在同步课堂听讲，课件和授课声音由教师控制。")
        }
        (40 | 51, Some(("micro", url))) => {
            (url, "micro", "在教师提供的官方速课页面播放语音与图文。")
        }
        _ => (
            activity_page(c)?,
            "activity_list",
            match kind {
                40 => "从本课活动列表选择对应的 PPT 课堂。课件是否开放给学生以平台页面为准。",
                51 => "从本课活动列表查看同步课堂。若教师单独提供了邀请码，请从分享入口输入。",
                56 => {
                    "在本课活动列表中选择这场超星课堂，再由本人加入。平台可能要求使用超星课堂客户端。"
                }
                64 => "在本课活动列表中选择这场会议。启动腾讯会议、加入和设备授权均需本人操作。",
                _ => "在本课活动列表中选择这场活动。回看和课堂互动以平台提供的入口为准。",
            },
        ),
    };
    let view = json!({"source":"activity","type":row["type_name"],"type_id":kind,
        "title":row["title"],"starts_at":row["starts_at"],"ends_at":row["ends_at"],
        "start_time":row["start_time"],"end_time":row["end_time"],
        "status":status,"phase":phase,"replay_allowed":null,"route":route,
        "guide":guide,"can_open":phase!="upcoming"});
    Target::new(
        client,
        c,
        &location,
        view,
        entry,
        json!({"activity":activity_id,"kind":kind}),
    )
}

fn live_card(row: &Value) -> bool {
    matches!(row["kind"].as_str(), Some("live" | "microCourse"))
        || matches!(row["_module"].as_str(), Some("insertlive" | "insertppt"))
}
fn same_page_materials(rows: &[Value], card: &Value) -> Vec<Value> {
    rows.iter()
        .filter(|r| {
            r["page"] == card["page"]
                && r["card_index"] != card["card_index"]
                && matches!(r["kind"].as_str(),Some("document"|"book"|"ppt"|"pdf"))
        })
        .map(|r|json!({"title":r["name"],"kind":r["kind"],"page":r["page"],"card_index":r["card_index"]}))
        .collect()
}

impl Client<'_> {
    fn chapter_live(
        &self,
        c: &Course,
        ch: &str,
        rows: &[Value],
        card: &Value,
        details: bool,
    ) -> Result<Target> {
        require(
            live_card(card),
            "WRONG_ACTIVITY",
            "请选择课程中的直播、回放、速课或 PPT 课件。",
        )?;
        let location = Locator::card(ch, card)?;
        let Locator::Chapter { page, .. } = location else {
            return Err(bad());
        };
        let entry = cards_page(c, ch, page)?;
        let mut view = json!({"source":"chapter","title":card["name"],"type":"章节直播",
            "phase":"unknown","status":"状态待核实","task_state":card["state"],
            "replay_allowed":null,"can_open":true,"route":"chapter",
            "guide":"在章节原页点击相应直播卡片，播放和验证由官方页面处理。",
            "requires_person":card["requires_person"]});
        let mut focus = json!({
            "live":card["_live_id"], "job":card["job_id"], "asset":card["_resource"],
            "kind":card["kind"], "module":card["_module"], "title":card["name"]
        });
        if card["kind"] == "microCourse" || card["_module"] == "insertppt" {
            let micro = card["kind"] == "microCourse";
            view["type"] = json!(if micro { "速课" } else { "PPT 课件" });
            view["phase"] = json!(if micro { "micro" } else { "slides" });
            view["status"] = json!(if micro { "速课" } else { "课件" });
            view["duration_seconds"] = card["duration"].clone();
            view["guide"] = json!(if micro {
                "在原章节的速课卡片中查看图文并播放授课语音。请按平台提示操作。"
            } else {
                "请在对应章节页查看课件，教师的阅读限制仍然适用。"
            });
            if details {
                view["same_page_materials"] = json!(same_page_materials(rows, card));
            }
        } else if details {
            match self.live_metadata(c, ch, card) {
                Ok((summary, resolved)) => {
                    focus["resolved"] = json!(resolved);
                    view.as_object_mut().ok_or_else(unknown)?.extend(summary);
                }
                Err(e) if e.fatal() || matches!(e.code, "ACTIVITY_CHANGED" | "CHAPTER_CHANGED") => {
                    return Err(e);
                }
                Err(e) => {
                    view["metadata_error"] = json!(e.code);
                    view["guide"] =
                        json!("暂未取得直播状态。可打开原章节，按页面提示查看本人权限。");
                }
            }
            view["same_page_materials"] = json!(same_page_materials(rows, card));
        } else {
            view["metadata_deferred"] = json!(true);
        }
        Target::new(self, c, &location, view, entry, focus)
    }

    fn live_target(&self, c: &Course, location: &Locator) -> Result<Target> {
        match location {
            Locator::Activity { activity_id } => {
                activity_entry(self, c, &self.activity(c, activity_id, false)?)
            }
            Locator::Chapter { chapter_id, .. } => {
                let rows = self.jobs(c, chapter_id, true)?;
                let mut hits = rows.iter().filter(|r| {
                    Locator::card(chapter_id, r)
                        .as_ref()
                        .is_ok_and(|v| v == location)
                });
                let card = hits
                    .next()
                    .ok_or_else(|| err("NO_CARD", "已找不到这张直播卡片，请刷新列表。"))?;
                require(
                    hits.next().is_none(),
                    "AMBIGUOUS",
                    "同页存在重复的卡片编号。",
                )?;
                self.chapter_live(c, chapter_id, &rows, card, true)
            }
        }
    }

    pub(crate) fn live_classes(&self, q: LiveClasses) -> Result {
        let c = self.course(&q.course)?;
        let mut items = Vec::new();
        let mut errors = Vec::new();
        let mut locked = 0;
        let mut checked = 0;
        let mut details = 0;
        let mut deferred = 0;
        let mut total = None;
        let mut next = None;
        let mut activities_read = false;
        let chapter_only = !q.chapter_id.is_empty();
        if chapter_only {
            id(&q.chapter_id)?;
            require(
                q.offset == 0,
                "INVALID_INPUT",
                "查指定章节时请省略 offset。",
            )?;
        } else if q.offset == 0 {
            match self.activities(&c.key, false) {
                Ok(rows) => {
                    for row in rows.as_array().ok_or_else(unknown)? {
                        if matches!(int(&row["type_id"]), Some(17 | 40 | 51 | 56 | 64)) {
                            items.push(activity_entry(self, &c, row)?.view);
                        }
                    }
                    activities_read = true;
                }
                Err(e) if e.fatal() => return Err(e),
                Err(e) => errors.push(json!({"source":"activities","reason":e.code})),
            }
        }
        match self.tree_for(&c) {
            Ok(tree) => {
                let chapters: Vec<_> = tree["items"]
                    .as_array()
                    .ok_or_else(unknown)?
                    .iter()
                    .filter(|row| !chapter_only || row["chapter_id"] == q.chapter_id)
                    .collect();
                if chapter_only {
                    require(
                        chapters.len() == 1 && chapters[0]["locked"] == false,
                        "CHAPTER_UNAVAILABLE",
                        "章节未开放或不在指定课程。",
                    )?;
                }
                total = Some(chapters.len());
                let end = q.offset.saturating_add(q.limit);
                next = (end < chapters.len()).then_some(end);
                for chapter in chapters.into_iter().skip(q.offset).take(q.limit) {
                    if chapter["locked"] == true {
                        locked += 1;
                        continue;
                    }
                    let ch = string(&chapter["chapter_id"]);
                    if checked > 0 {
                        self.pause(150);
                    }
                    let rows = match self.jobs(&c, &ch, false) {
                        Ok(rows) => rows,
                        Err(e) if e.fatal() => return Err(e),
                        Err(e) => {
                            errors
                                .push(json!({"source":"chapter","chapter_id":ch,"reason":e.code}));
                            continue;
                        }
                    };
                    checked += 1;
                    for card in rows.iter().filter(|row| live_card(row)) {
                        // Cap extra metadata requests without hiding any discovered card.
                        let needs_info = card["kind"] == "live" || card["_module"] == "insertlive";
                        let enrich = !needs_info || details < 10;
                        if needs_info && enrich {
                            details += 1;
                        } else if !enrich {
                            deferred += 1;
                        }
                        match self.chapter_live(&c, &ch, &rows, card, enrich) {
                            Ok(mut target) => {
                                target.view["chapter_title"] = chapter["title"].clone();
                                target
                                    .view
                                    .as_object_mut()
                                    .ok_or_else(unknown)?
                                    .remove("same_page_materials");
                                if !target.view["metadata_error"].is_null() {
                                    errors.push(json!({"source":"liveinfo","locator":target.view["locator"],"reason":target.view["metadata_error"]}));
                                }
                                items.push(target.view)
                            }
                            Err(e) if e.fatal() => return Err(e),
                            Err(e) => errors
                                .push(json!({"source":"card","chapter_id":ch,"reason":e.code})),
                        }
                    }
                }
            }
            Err(e) if e.fatal() || chapter_only => return Err(e),
            Err(e) => errors.push(json!({"source":"chapters","reason":e.code})),
        }
        items.sort_by_key(|row| match row["phase"].as_str() {
            Some("live") => 0,
            Some("replay") => 1,
            Some("micro" | "slides") => 2,
            Some("upcoming") => 3,
            Some("ended") => 4,
            _ => 5,
        });
        Ok(
            json!({"course":c,"items":items,"activities_read":activities_read,"chapter_only":chapter_only,
            "checked_chapters":checked,"locked_chapters":locked,"total_chapters":total,
            "offset":q.offset,"next_offset":next,"metadata_deferred":deferred,
            "complete":q.offset==0&&next.is_none()&&errors.is_empty()&&locked==0&&deferred==0,
            "errors":errors}),
        )
    }
    pub(crate) fn live_class(&self, q: LiveClass) -> Result {
        let location = Locator::parse(q.activity_id, q.chapter_id, q.page, q.card_index)?;
        let c = self.course(&q.course)?;
        let target = self.live_target(&c, &location)?;
        let mut view = target.view;
        // Desktop windows can outlive an individual view or CLI process. A different
        // session, course, or item at the same card index must never reuse the window.
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            view["active_window_id"] = json!(desktop::active_window(self, &view)?);
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            view["active_window_id"] = Value::Null;
        }
        Ok(view)
    }
    fn live_preflight(&self) -> Result<()> {
        if !self.app.is_demo() {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            {
                crate::browser::chromium()?;
                self.app.check_windows(false)?;
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            crate::native::preflight()?;
        }
        Ok(())
    }
    pub(crate) fn prepare_live_class(&self, q: PrepareLiveClass) -> Result {
        let location = Locator::parse(q.activity_id, q.chapter_id, q.page, q.card_index)?;
        let c = self.course(&q.course)?;
        let target = self.live_target(&c, &location)?;
        target.check(&q.revision)?;
        self.live_preflight()?;
        let view = target.view;
        let effect = if self.app.is_demo() {
            "离线演示仅核对入口，不打开平台，不记录观看。"
        } else {
            "将打开官方页面，平台可能记录访问与观看时长。需本人选择加入、播放或完成验证。"
        };
        let destination = match view["route"].as_str() {
            Some("chapter") if view["phase"] == "micro" => "速课章节",
            Some("chapter") if view["phase"] == "slides" => "课件章节",
            Some("chapter") => "直播章节",
            Some("room") => "直播间",
            Some("sync") => "同步课堂",
            Some("micro") => "速课",
            _ => "课堂活动列表",
        };
        Preview {
            client: self,
            kind: "liveclass",
            ttl: TTL,
            target: json!(["liveclass", c.key, location]),
            label: format!(
                "打开{destination} · {} [{}] · {}",
                clean(&c.name, 100),
                c.key,
                clean(&string(&view["title"]), 160)
            ),
            payload: json!({
                "course": c.key, "locator": location, "revision": q.revision,
                "deadline":now()+TTL
            }),
            display: json!({"session": view, "effect": effect}),
        }
        .save()
    }
    fn confirmed_live(&self, b: &Value) -> Result<Target> {
        if !b["shared"].is_null() {
            return self.confirmed_share(b);
        }
        let location: Locator = serde_json::from_value(b["locator"].clone()).map_err(|_| bad())?;
        let c = self.course(&string(&b["course"]))?;
        let target = self.live_target(&c, &location)?;
        target.check(&string(&b["revision"]))?;
        require(
            int(&b["deadline"]).is_some_and(|end| end > now()),
            "STALE",
            "直播预览已经过期。",
        )?;
        Ok(target)
    }
    pub(crate) fn commit_live_class(&self, b: &Value) -> Result {
        let target = self.confirmed_live(b)?;
        if self.app.is_demo() {
            return Ok(
                json!({"state":"accepted","simulation":true,"verified":false,
                "route":target.view["route"],"message":"演示已核对入口，没有打开真实课堂或产生观看记录。"}),
            );
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let mut outcome = self.open_window("liveclass", b)?;
            outcome["verified"] = json!(false);
            outcome["can_query_window"] = json!(outcome["window_id"].is_string());
            outcome["message"] = json!(match outcome["state"].as_str() {
                Some("opened") => "已打开官方页面，请在窗口内操作。观看和学习记录以平台为准。",
                Some("accepted") => "官方窗口正在启动，请查询窗口状态，勿重复打开。",
                _ => "未能核实官方窗口是否打开，请检查窗口与活动状态。",
            });
            Ok(outcome)
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            crate::native::preflight()?;
            let pane = crate::native::Window::new()?;
            let reply =
                pane.launch_live(self, &target.entry, int(&b["deadline"]).ok_or_else(bad)?)?;
            Ok(if reply["opened"] == true {
                json!({"state":"opened","verified":false,"window_id":pane.id,"can_query_window":false,
                    "message":"已打开官方页面，请本人继续操作。观看和学习记录以平台为准。"})
            } else if reply["failed_before_open"] == true {
                json!({"state":"rejected","verified":false,"message":"官方窗口或账号核对失败，未能打开。"})
            } else {
                json!({"state":"uncertain","verified":false,"message":"请核对手机上的官方窗口，勿重复打开。"})
            })
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        )))]
        Err(err("UNSUPPORTED", "当前设备不支持官方直播窗口。"))
    }
}
