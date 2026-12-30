//! Read a deliberately narrow set of visible labels from the authenticated account page.
//! Do not flatten a whole row or form: adjacent nodes can contain IDs or contact details.
use super::*;
use crate::{
    dom::{attr, sel, text},
    net::AUTH,
};
use scraper::{ElementRef, Html};

struct Overview {
    name: String,
    units: Vec<Value>,
    organizations_visible: bool,
    current_school: String,
    gender: Option<String>,
    logins: Option<Vec<Value>>,
}

fn direct(node: ElementRef<'_>) -> String {
    node.children()
        .filter_map(|n| n.value().as_text())
        .map(|t| t.text.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn value(node: ElementRef<'_>) -> String {
    if let Some(v) = node.attr("value").filter(|v| !v.is_empty()) {
        v.trim().to_owned()
    } else {
        direct(node)
    }
}

fn device_kind(raw: &str) -> Option<&'static str> {
    let lower = raw.to_ascii_lowercase();
    [
        ("iphone", "iPhone"),
        ("ipad", "iPad"),
        ("android", "Android"),
        ("安卓", "Android"),
        ("windows", "Windows"),
        ("macos", "macOS"),
        ("linux", "Linux"),
        ("ios", "iOS"),
        ("网页", "网页端"),
        ("浏览器", "网页端"),
    ]
    .into_iter()
    .find_map(|(k, v)| lower.contains(k).then_some(v))
}

fn date(raw: &str) -> Option<String> {
    use time::{Date, Month};
    let mut parts = raw.split_whitespace().next()?.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = Month::try_from(parts.next()?.parse::<u8>().ok()?).ok()?;
    let day = parts.next()?.parse::<u8>().ok()?;
    if !(2000..=2199).contains(&year) || parts.next().is_some() {
        return None;
    }
    Some(Date::from_calendar_date(year, month, day).ok()?.to_string())
}

fn unique_column(header: &[String], labels: &[&str]) -> Option<usize> {
    let mut cols = header
        .iter()
        .enumerate()
        .filter(|(_, label)| labels.contains(&label.as_str()));
    let index = cols.next()?.0;
    cols.next().is_none().then_some(index)
}

fn devices(doc: &Html) -> Option<Vec<Value>> {
    // An optional visible table is not a claim that every school offers this feature.
    // No guessed API calls or fallback to this client's paired helpers.
    let tables = sel("table");
    let mut matches = doc.select(&tables).filter(|node| {
        let heading = node
            .select(&sel("caption"))
            .next()
            .map(text)
            .unwrap_or_else(|| attr(*node, "aria-label").to_owned());
        matches!(
            heading.as_str(),
            "登录记录" | "登录设备" | "最近登录记录" | "已登录设备"
        )
    });
    let table = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let columns = table.select(&sel("thead th")).map(text).collect::<Vec<_>>();
    let kind = unique_column(&columns, &["设备类型", "设备", "登录设备"])?;
    let day = unique_column(&columns, &["登录日期", "登录时间", "最近登录时间"])?;
    let mut rows = Vec::new();
    for tr in table.select(&sel("tbody tr")).take(20) {
        let cells = tr.select(&sel("td")).collect::<Vec<_>>();
        if cells.len() != columns.len() {
            return None;
        }
        let Some(device) = device_kind(&direct(cells[kind])) else {
            continue;
        };
        let Some(date) = date(&direct(cells[day])) else {
            continue;
        };
        rows.push(json!({"device":device,"date":date}));
    }
    (!rows.is_empty()).then_some(rows)
}

fn parse(raw: &str, who: &Identity) -> Result<Overview> {
    let doc = Html::parse_document(raw);
    let uid = sel("#uid");
    let mut users = doc.select(&uid);
    let associated = users.next().map(value).ok_or_else(unavailable)?;
    require(
        associated == who.uid && users.next().is_none(),
        "ACCOUNT_CHANGED",
        "账号管理页未能与当前本人身份唯一匹配。",
    )?;
    let names = sel("#messageName");
    let mut names = doc.select(&names);
    let name = names.next().map(value).unwrap_or_default();
    require(
        names.next().is_none(),
        "PROFILE_UNAVAILABLE",
        "姓名字段不唯一，未读取账号资料。",
    )?;
    let name = safe_text(&name, 60).unwrap_or_default();
    let mut units = Vec::new();
    let mut current_school = safe_text(&who.school, 100).unwrap_or_default();
    let items = doc.select(&sel("#messageFid li")).collect::<Vec<_>>();
    let mut complete = doc.select(&sel("#messageFid")).next().is_some() && items.len() <= 48;
    for item in items.iter().take(48) {
        let shown = item
            .select(&sel(
                ".unit-name,.unitName,.school-name,.schoolName,.fidName",
            ))
            .next()
            .map(direct)
            .unwrap_or_else(|| direct(*item));
        let Some(name) = safe_text(&shown, 100).filter(|n| {
            !n.is_empty() && !matches!(n.as_str(), "添加单位" | "绑定单位" | "未绑定" | "添加机构")
        }) else {
            complete = false;
            continue;
        };
        let org_id = item
            .attr("data-fid")
            .or_else(|| item.attr("fid"))
            .filter(|v| is_id(v));
        let current = org_id.map(|fid| fid == who.fid).or_else(|| {
            (!current_school.is_empty() && items.len() == 1 && name == current_school)
                .then_some(true)
        });
        if current == Some(true) {
            require(
                !units.iter().any(|v: &Value| v["current"] == true),
                "PROFILE_UNAVAILABLE",
                "当前单位不唯一，请在官方页面核对。",
            )?;
            current_school = name.clone();
        }
        let role = item
            .select(&sel(".role,.identity,.user-role"))
            .next()
            .map(direct)
            .filter(|s| {
                matches!(
                    s.as_str(),
                    "学生" | "学员" | "研究生" | "本科生" | "在校生" | "毕业生" | "校友"
                )
            });
        units.push(json!({"name":name,"current":current,"role":role}));
    }
    let gender = doc
        .select(&sel(".sex .check.checked"))
        .next()
        .map(|e| {
            let s = direct(e);
            if s.is_empty() {
                attr(e, "aria-label").to_owned()
            } else {
                s
            }
        })
        .filter(|s| matches!(s.as_str(), "男" | "女" | "保密" | "未设置"));
    Ok(Overview {
        name,
        units,
        organizations_visible: complete,
        current_school,
        gender,
        logins: devices(&doc),
    })
}

impl Client<'_> {
    fn visible_profile(&self) -> Result<Overview> {
        let r = self
            .http
            .get(format!("{AUTH}/mooc/accountManage"))
            .limit(2 * 1024 * 1024)
            .single()
            .send()?;
        require(
            r.status == 200,
            "PROFILE_UNAVAILABLE",
            "暂未取得本人账号管理页。",
        )?;
        self.guard_profile_owner()?;
        parse(r.text()?, &self.who)
    }

    pub(crate) fn profile_summary(&self, include_ids: bool) -> Result {
        let mut summary = identity(&self.who, include_ids);
        // Some deployments use an input's value instead of text for the display name.
        if self.who.name.is_empty() || self.who.school.is_empty() {
            match self.visible_profile() {
                Ok(visible) => {
                    summary["name"] = json!(visible.name);
                    summary["school"] = json!(visible.current_school);
                }
                Err(e) if e.fatal() => return Err(e),
                _ => {}
            }
        }
        Ok(summary)
    }
    pub(crate) fn profile_center(&self) -> Result {
        let mut platform = identity(&self.who, false);
        let mut accounts = Vec::new();
        let mut complete = false;
        let mut devices = None;
        let mut issues = Vec::new();
        match self.visible_profile() {
            Ok(view) => {
                if !view.name.is_empty() {
                    platform["name"] = json!(view.name);
                }
                platform["school"] = json!(view.current_school);
                platform["gender"] = json!(view.gender);
                accounts = view.units;
                complete = view.organizations_visible;
                devices = view.logins;
            }
            Err(e) if e.fatal() => return Err(e),
            Err(e) => issues.push(json!({"part":"institutions","code":e.code})),
        }
        let profile = match self.own_record() {
            Ok(value) => Some(value),
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                issues.push(json!({"part":"personal","code":e.code}));
                None
            }
        };
        let can_upload = profile.is_some();
        if let Some(record) = &profile {
            platform["nickname"] = json!(record.nick);
            platform["bio"] = json!(record.bio);
            platform["visibility"] = json!(record.visibility);
            if record.bio.is_some() {
                platform["bio_revision"] = json!(record.bio_revision(self)?);
            }
        }
        let active = self.active_profile_window()?;
        let alias = safe_text(self.app.account_name(), 40);
        Ok(json!({
            "account_id":self.app.account_id(),"local_alias":alias,"platform":platform,
            "institutions":accounts,"institutions_complete":complete,
            "platform_logins":devices,"login_history_scope":"visible_account_page_only",
            "local_session":{"protection":if self.app.paths.key_file.is_some(){"aes_256_gcm"}else{"private_file"}},
            "can_prepare_avatar":can_upload,"official_window":active,"issues":issues
        }))
    }
    #[cfg(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "ios",
        target_os = "android"
    ))]
    fn active_profile_window(&self) -> Result<Option<Value>> {
        for key in self.app.windows()? {
            if let Ok(row) = self.window(&key)
                && row["mode"] == "profile"
                && matches!(
                    row["status"].as_str(),
                    Some("waiting_user" | "starting" | "opening")
                )
            {
                return Ok(Some(json!({"window_id":key,"status":row["status"]})));
            }
        }
        Ok(None)
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "ios",
        target_os = "android"
    )))]
    fn active_profile_window(&self) -> Result<Option<Value>> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn person() -> Identity {
        Identity {
            uid: "101".into(),
            fid: "102".into(),
            ..Identity::default()
        }
    }
    #[test]
    fn only_whitelisted_visible_text_survives() {
        let input = r#"<input id="uid" value="101"><input id="messageName" value="林同学">
        <span id="messageMobile">PRIVATE_CONTACT</span>
        <ul id="messageFid"><li data-fid="102">第一学院<span class="xuehao">DO-NOT-REPORT</span><span class="role">本科生</span></li>
        <li data-fid="103"><b class="unitName">第二学院</b><input value="PRIVATE"></li>
        <li>不应显示 12345678</li></ul>
        <table aria-label="登录记录"><thead><tr><th>设备类型</th><th>IP</th><th>登录时间</th></tr></thead>
        <tbody><tr><td>iPhone mock-device</td><td>SECRET_ADDRESS</td><td>2026-03-02 10:00</td></tr></tbody></table>"#;
        let view = parse(input, &person()).unwrap();
        assert_eq!(view.name, "林同学");
        assert_eq!(view.current_school, "第一学院");
        assert_eq!(view.units.len(), 2);
        assert_eq!(view.units[0]["role"], "本科生");
        assert!(!view.organizations_visible);
        assert!(!view.units.iter().any(|v| v.to_string().contains("PRIVATE")));
        assert_eq!(
            view.logins.unwrap(),
            vec![json!({"device":"iPhone","date":"2026-03-02"})]
        );
        assert!(parse(&input.replace("101", "104"), &person()).is_err());
        assert!(parse(&format!("{input}<i id=uid>101</i>"), &person()).is_err());
    }
    #[test]
    fn a_missing_table_does_not_prove_no_logins() {
        let v = parse(
            "<b id=uid>101</b><b id=messageName>friend@example.invalid</b>",
            &person(),
        )
        .unwrap();
        assert!(v.name.is_empty() && v.logins.is_none() && !v.organizations_visible);
        assert!(date("2026-02-31").is_none());
    }
}
