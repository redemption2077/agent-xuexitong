//! Local QR classification never follows a supplied URL. Subsequent authenticated
//! lookups use the normal student course, activity and invitation readers.
mod capture;
#[cfg(test)]
mod tests;
use crate::{
    Core,
    auth::Client,
    catalog::{ActivityFilter, ScanMatches},
    common::*,
    enrollment::Change,
};
use serde_json::{Value, json};
use url::Url;

#[derive(Default)]
struct Scope {
    course: Option<String>,
    class: Option<String>,
    uid: Option<String>,
    cpi: Option<String>,
}
enum Route {
    Book(String),
    Invitation(String, bool),
    Checkin(String, Scope),
    Live(String),
    Course(&'static str, Scope),
    Drive,
    ProtectedInvitation,
    Pair,
    Login,
    Unknown,
}
impl Route {
    fn summary(&self) -> Value {
        let (kind, label, hint, next) = match self {
            Self::Book(_) => (
                "book",
                "公开图书",
                "可查看公开书目，不会开始阅读或加入书架。",
                "book_detail",
            ),
            Self::Invitation(_, true) => (
                "invitation",
                "班级邀请",
                "请在本人账号中核对课程和班级，不会直接加入。",
                "scan_invitation",
            ),
            Self::Invitation(_, false) => (
                "invitation_candidate",
                "可能是班级邀请码",
                "仅凭字符无法确认用途。请确认这是老师提供的班级邀请码，不要使用验证码。",
                "scan_invitation",
            ),
            Self::Checkin(_, _) => (
                "checkin",
                "现场签到或签退",
                "请先在本人课程中匹配活动。二维码可能会刷新。",
                "scan_matches",
            ),
            Self::Live(url) => (
                "live",
                match crate::liveclass::shared_url(url).map(|s| s.0) {
                    Some("sync") => "同步课堂",
                    Some("micro") => "速课分享",
                    _ => "课堂直播",
                },
                "可查找本人课程中的场次，或核对老师提供的分享入口，不会自动播放。",
                "scan_matches",
            ),
            Self::Course(page, _) => (
                "course",
                match *page {
                    "materials" => "课程资料",
                    "chapters" => "课程章节",
                    "homework" => "课程作业",
                    "announcements" => "课程公告",
                    "activities" => "课堂活动",
                    _ => "课程页面",
                },
                "请先核对本人课程和班级。",
                "scan_matches",
            ),
            Self::Drive => (
                "drive",
                "学习通云盘",
                "可进入本人云盘查看，不会访问原始链接或自动下载文件。",
                "drive",
            ),
            Self::Pair => (
                "pair",
                "设备配对码",
                "请在设备协作页面单独核对配对信息。此处不读取主机地址或使用密钥。",
                "devices",
            ),
            Self::Login => (
                "login",
                "登录或身份验证",
                "请在本人设备的登录入口核实，不要转发登录码。",
                "",
            ),
            Self::ProtectedInvitation => (
                "protected_invitation",
                "班级邀请需要核验",
                "此邀请包含额外的核验参数或非安全链接。请在官方客户端核对原码。",
                "",
            ),
            Self::Unknown => (
                "unknown",
                "暂时无法识别",
                "未访问二维码中的地址。请核对来源和适用的应用。",
                "",
            ),
        };
        let mut output = json!({"kind":kind,"label":label,"hint":hint,"next_tool":(!next.is_empty()).then_some(format!("ax_{next}")),
            "network_requested":false,"opened":false,"submitted":false});
        if let Self::Book(book) = self {
            output["book_id"] = json!(book);
        }
        if let Self::Invitation(code, false) = self
            && sync_code(code)
        {
            output["sync_candidate"] = json!(true);
        }
        output
    }
}

type Pairs = Vec<(String, String)>;
fn invalid() -> Problem {
    err("BAD_QR", "无法核对二维码参数，请使用完整、清晰的原码。")
}
fn one(values: &Pairs, aliases: &[&str]) -> Result<Option<String>> {
    let mut matches = values
        .iter()
        .filter(|(k, _)| aliases.iter().any(|a| a.eq_ignore_ascii_case(k)));
    let Some((_, v)) = matches.next() else {
        return Ok(None);
    };
    if matches.next().is_some() || v.is_empty() {
        return Err(invalid());
    }
    Ok(Some(v.clone()))
}
fn number(values: &Pairs, keys: &[&str]) -> Result<Option<String>> {
    let value = one(values, keys)?;
    if value
        .as_ref()
        .is_some_and(|v| !is_id(v) || v.starts_with('0'))
    {
        return Err(invalid());
    }
    Ok(value)
}
fn scope(values: &Pairs) -> Result<Scope> {
    Ok(Scope {
        course: number(values, &["courseid"])?,
        class: number(values, &["classid", "clazzid"])?,
        uid: number(values, &["uid", "puid", "userid"])?,
        cpi: number(values, &["cpi"])?,
    })
}
fn invite_code(value: &str) -> bool {
    (4..=24).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric())
}
fn sync_code(value: &str) -> bool {
    (4..=5).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
}
fn checkin(raw: &str, values: &Pairs) -> Result<Route> {
    let aid = number(values, &["activeid", "activeprimaryid", "aid", "id"])?.ok_or_else(invalid)?;
    one(values, &["enc"])?.ok_or_else(invalid)?;
    crate::attendance::qr_input(raw, &aid).map_err(|_| invalid())?;
    Ok(Route::Checkin(aid, scope(values)?))
}
fn parse(raw: &str) -> Result<Route> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 4096 || raw.contains('\\') || raw.chars().any(char::is_control)
    {
        return Err(invalid());
    }
    if let Some(rest) = raw.strip_prefix("SIGNIN:") {
        let pairs = url::form_urlencoded::parse(rest.trim_start_matches('?').as_bytes())
            .into_owned()
            .collect();
        return checkin(raw, &pairs);
    }
    if invite_code(raw) {
        return Ok(Route::Invitation(raw.into(), false));
    }
    if raw.chars().any(char::is_whitespace) {
        return Ok(Route::Unknown);
    }
    if let Some((_, entry)) = crate::liveclass::shared_url(raw) {
        return Ok(Route::Live(entry.to_string()));
    }
    let Ok(url) = Url::parse(raw) else {
        return Ok(Route::Unknown);
    };
    if url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Ok(Route::Unknown);
    }
    let Some(host) = url.host_str() else {
        return Ok(Route::Unknown);
    };
    let path = url.path();
    if url.scheme() == "axxt" && host == "pair" && path.is_empty() {
        return Ok(Route::Pair);
    }
    if url.scheme() == "http"
        && host == "mooc1.chaoxing.com"
        && path == "/addcourse/pcqrcodemiddleview"
    {
        return Ok(Route::ProtectedInvitation);
    }
    if url.scheme() != "https" || !raw.starts_with("https://") {
        return Ok(Route::Unknown);
    }
    if host == "book.chaoxing.com" && url.query().is_none() {
        let id = path
            .strip_prefix("/ebook/detail_")
            .or_else(|| path.strip_prefix("/ebook/read_"))
            .and_then(|s| s.strip_suffix(".html"));
        if let Some(value) = id.filter(|id| {
            id.len() == 41
                && id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        }) {
            return Ok(Route::Book(value.into()));
        }
    }
    let values = url.query_pairs().into_owned().collect::<Pairs>();
    if host == "mobilelearn.chaoxing.com"
        && (path.starts_with("/widget/sign/")
            || path.starts_with("/newsign/")
            || path.starts_with("/pptSign/"))
        && values.iter().any(|(k, _)| k.eq_ignore_ascii_case("enc"))
    {
        return checkin(raw, &values);
    }
    if matches!(
        host,
        "passport2.chaoxing.com" | "passport.chaoxing.com" | "passport2-app.chaoxing.com"
    ) {
        return Ok(Route::Login);
    }
    if host == "mooc1.chaoxing.com" && path == "/addcourse/pcqrcodemiddleview" {
        let code = one(&values, &["inviteCode"])?
            .filter(|s| invite_code(s))
            .ok_or_else(invalid)?;
        if values.len() != 1 {
            if values
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("enc") || k.eq_ignore_ascii_case("checkEnc"))
            {
                return Ok(Route::ProtectedInvitation);
            }
            return Err(invalid());
        }
        return Ok(Route::Invitation(code, true));
    }
    if matches!(host, "pan-yz.cldisk.com" | "pan-yz.chaoxing.com")
        && matches!(
            path,
            "/pcuserpan/index" | "/download/downloadFileV2" | "/download/downloadFile"
        )
    {
        return Ok(Route::Drive);
    }
    let page = match (host, path) {
        (
            "mooc1.chaoxing.com" | "mooc2-ans.chaoxing.com",
            "/visit/stucoursemiddle" | "/mooc2-ans/mycourse/studentcourse",
        ) => "course",
        ("mooc1.chaoxing.com", "/mooc2/work/list") => "homework",
        ("mooc2-ans.chaoxing.com", "/mooc2-ans/mycourse/coursenotices") => "announcements",
        ("mooc2-ans.chaoxing.com", "/mooc2-ans/coursedata/stu-datalist")
        | ("mooc1.chaoxing.com", "/coursedata/downloadData") => "materials",
        ("mooc1.chaoxing.com", "/knowledge/cards") => "chapters",
        ("mobilelearn.chaoxing.com", "/page/active/stuActiveList") => "activities",
        _ => return Ok(Route::Unknown),
    };
    let spec = scope(&values)?;
    if spec.course.is_none() {
        return Err(invalid());
    }
    Ok(Route::Course(page, spec))
}

impl Core {
    fn scan_source(&self, text: &str, file: &str, handle: &str) -> Result<String> {
        require(
            [text, file, handle]
                .into_iter()
                .filter(|s| !s.is_empty())
                .count()
                == 1,
            "INPUT_REQUIRED",
            "请只提供一段扫码内容或一张待交图片。",
        )?;
        if !file.is_empty() {
            crate::attendance::scan_staged(self, file)
        } else if !handle.is_empty() {
            capture::resolve(self, handle)
        } else {
            Ok(text.to_owned())
        }
    }
    pub(crate) fn scan(&self, text: &str, file: &str) -> Result {
        Ok(parse(&self.scan_source(text, file, "")?)?.summary())
    }
}

impl Client<'_> {
    pub(crate) fn scan_invitation(
        &self,
        text: &str,
        file: &str,
        handle: &str,
        revision: Option<&str>,
    ) -> Result {
        let Route::Invitation(code, _) = parse(&self.app.scan_source(text, file, handle)?)? else {
            return Err(invalid());
        };
        if let Some(revision) = revision {
            require(revision.len() == 64, "STALE", "请先核对该班级邀请。")?;
            self.prepare_enrollment(Change::Join { code }, revision)
        } else {
            self.course_invitation(&code)
        }
    }

    pub(crate) fn prepare_scan_lesson(&self, text: &str, file: &str, handle: &str) -> Result {
        let raw = self.app.scan_source(text, file, handle)?;
        let entry = match parse(&raw)? {
            Route::Live(entry) => entry,
            Route::Invitation(code, false) if sync_code(&code) => code,
            _ => return Err(invalid()),
        };
        self.prepare_shared_lesson(crate::catalog::PrepareSharedLesson {
            entry,
            chat_id: String::new(),
            message_id: String::new(),
            before: 0,
            r#ref: String::new(),
        })
    }
    pub(crate) fn scan_matches(&self, q: ScanMatches) -> Result {
        let raw = self.app.scan_source(&q.text, &q.qr_file, &q.scan_ref)?;
        let route = parse(&raw)?;
        let any = Scope::default();
        let (scope, view) = match &route {
            Route::Checkin(_, s) => (s, "checkin"),
            Route::Live(_) => (&any, "live"),
            Route::Course(page, s) => (s, *page),
            _ => return Err(invalid()),
        };
        require(
            scope.uid.as_ref().is_none_or(|v| v == &self.who.uid),
            "ACCOUNT_CHANGED",
            "二维码中的账号与当前账号不符。",
        )?;
        let courses = if q.course.is_empty() {
            self.courses()?
        } else {
            vec![self.course(&q.course)?]
        };
        let courses = courses
            .iter()
            .filter(|c| {
                scope.course.as_ref().is_none_or(|id| id == &c.id)
                    && scope.class.as_ref().is_none_or(|id| id == &c.class)
                    && scope.cpi.as_ref().is_none_or(|v| v == &c.cpi)
            })
            .collect::<Vec<_>>();
        let mut matches = vec![];
        let mut errors = vec![];
        for (i, c) in courses.iter().skip(q.offset).take(q.limit).enumerate() {
            if matches!(route, Route::Course(..)) {
                matches.push(json!({"course":c}));
                continue;
            }
            if i > 0 {
                self.pause(180);
            }
            match self.list_for(c, false, ActivityFilter::All) {
                Ok(rows) => {
                    for mut row in rows {
                        let hit = match &route {
                            Route::Checkin(aid, _) => {
                                row["id"] == *aid
                                    && matches!(int(&row["type_id"]), Some(2 | 54 | 74))
                                    && match row["subtype"].as_str() {
                                        Some("2") => true,
                                        Some("") => match self.checkin(c, aid) {
                                            Ok(info) => info["mode"] == "qr",
                                            Err(e) if e.fatal() => return Err(e),
                                            Err(e) => {
                                                errors
                                                    .push(json!({"course":c.key,"reason":e.code}));
                                                false
                                            }
                                        },
                                        _ => false,
                                    }
                            }
                            Route::Live(url) => {
                                matches!(int(&row["type_id"]), Some(17 | 40 | 51))
                                    && row["_lesson_entry"] == *url
                            }
                            _ => false,
                        };
                        if hit {
                            row["course"] = json!(c);
                            matches.push(public(row));
                        }
                    }
                }
                Err(e) if e.fatal() => return Err(e),
                Err(e) => errors.push(json!({"course":c.key,"reason":e.code})),
            }
        }
        let next = q.offset.saturating_add(q.limit);
        Ok(
            json!({"view":view,"items":matches,"next_offset":(next<courses.len()).then_some(next),
            "total_courses":courses.len(),"complete":q.offset==0 && errors.is_empty() && next>=courses.len(),
            "errors":errors,"submitted":false}),
        )
    }
}
