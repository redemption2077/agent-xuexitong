use crate::{
    auth::Client,
    catalog::PrepareCheckin,
    common::*,
    courses::Course,
    journal::{Preview, readback, receipt},
    net::{MOBILE, safe},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn qr_input(link: &str, aid: &str) -> Result<String> {
    let u = safe(link, false)?;
    require(
        matches!(
            u.host_str(),
            Some("mobilelearn.chaoxing.com" | "passport2.chaoxing.com")
        ),
        "QR_MISMATCH",
        "不支持该二维码来源。",
    )?;
    let mut has_id = false;
    let mut values = vec![];
    for (key, value) in u.query_pairs() {
        match key.as_ref() {
            "activeId" | "activePrimaryId" | "id" | "aid" => {
                require(value == aid, "QR_MISMATCH", "现场二维码与活动不匹配。")?;
                has_id = true;
            }
            "enc" => values.push(value.into_owned()),
            _ => {}
        }
    }
    require(
        has_id
            && values.len() == 1
            && (6..=256).contains(&values[0].len())
            && values[0]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.=-".contains(&c)),
        "QR_MISMATCH",
        "请提供与本次活动一致的完整现场二维码链接。",
    )?;
    Ok(values.remove(0))
}

fn details(row: &Value, c: &Course, aid: &str, d: &Value) -> Result {
    require(
        row["type_id"] == 2 && d.as_object().is_some_and(|m| !m.is_empty()),
        "NOT_SIGN",
        "签到信息缺失。",
    )?;
    let subtype = string(&row["subtype"]);
    for (k, expected) in [
        ("activeId", aid),
        ("courseId", &c.id),
        ("classId", &c.class),
        ("otherId", &subtype),
    ] {
        require(
            d.get(k).is_none_or(|v| string(v) == expected),
            "ACTIVITY_CHANGED",
            "签到活动信息已变化。",
        )?;
    }
    let mode = match subtype.as_str() {
        "0" => match first(d, &["ifphoto", "ifPhoto"]).as_str() {
            "1" | "true" => "photo",
            "0" | "false" => "normal",
            _ => return Err(err("NO_DETAIL", "无法核实是否要求拍照。")),
        },
        "2" => "qr",
        "3" => "gesture",
        "4" => "location",
        "5" => "code",
        _ => return Err(err("OFFICIAL_REQUIRED", "请在官方客户端处理此类型签到。")),
    };
    let restricted = mode == "location"
        || [
            "ifFace",
            "ifface",
            "isFace",
            "ifLocation",
            "locationCheck",
            "isLocation",
            "needLocation",
            "needFace",
            "ifBluetooth",
            "needVerify",
            "ifSignLimit",
            "isScanSign",
        ]
        .iter()
        .any(|key| truth(&d[key]))
        || !matches!(string(&d["locationRange"]).as_str(), "" | "0" | "-1");
    Ok(
        json!({"course":c.key,"id":aid,"title":row["title"],"mode":mode,"starts":row["start_time"],"ends":row["end_time"],"requires_device":restricted}),
    )
}
impl Client<'_> {
    pub fn activity(&self, c: &Course, aid: &str, writing: bool) -> Result {
        id(aid)?;
        let mut rows = self
            .activity_list(c, false)?
            .into_iter()
            .filter(|r| r["id"] == aid);
        let missing = || err("ACTIVITY_MISSING", "未找到该课程的唯一活动。");
        let row = rows.next().ok_or_else(missing)?;
        if rows.next().is_some() {
            return Err(missing());
        }
        if writing {
            require(row["status_code"] == 1, "CLOSED", "活动不在进行中。")?;
            require(
                row["participated"] == false,
                "ALREADY_OR_UNKNOWN",
                "已经参与或无法确认参与状态。",
            )?;
        }
        Ok(row)
    }
    pub fn checkin(&self, c: &Course, aid: &str) -> Result {
        let r = self.activity(c, aid, true)?;
        let info = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/getPPTActiveInfo"))
            .query(&[("activeId", aid)])
            .json()?;
        details(&r, c, aid, &info["data"])
    }
    fn photo(&self, photo: &str, folder: &str) -> Result {
        id(photo)?;
        let pan = self.pan(folder)?;
        let row = pan["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .find(|r| r["kind"] == "file" && r["id"] == photo)
            .ok_or_else(|| err("PHOTO_MISSING", "本人云盘中找不到照片。"))?;
        let name = string(&row["name"]).to_ascii_lowercase();
        require(
            [".jpg", ".jpeg", ".png"].iter().any(|s| name.ends_with(s))
                && !string(&row["object_id"]).is_empty(),
            "OFFICIAL_REQUIRED",
            "请在官方客户端拍照。",
        )?;
        Ok(row.clone())
    }
    pub fn prepare_checkin(&self, q: PrepareCheckin) -> Result {
        let c = self.course(&q.course)?;
        let aid = q.activity_id;
        let info = self.checkin(&c, &aid)?;
        require(
            info["requires_device"] == false,
            "OFFICIAL_REQUIRED",
            "此活动需要本人在现场通过官方客户端完成验证。",
        )?;
        let mut display = info.clone();
        let mut args = json!({});
        let inputs = (
            !q.code.is_empty(),
            !q.qr_link.is_empty(),
            !q.photo_id.is_empty(),
        );
        let mode = string(&info["mode"]);
        match (mode.as_str(), inputs) {
            ("normal", (false, false, false)) => {}
            ("gesture" | "code", (true, false, false))
                if q.code.len() <= 20 && q.code.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                args["code"] = json!(q.code)
            }
            ("qr", (false, true, false)) => args["qr"] = json!(qr_input(&q.qr_link, &aid)?),
            ("photo", (false, false, true)) => {
                let image = self.photo(&q.photo_id, &q.folder)?;
                display["photo"] = image["name"].clone();
                args = json!({"photo":q.photo_id,"folder":q.folder,"digest":fingerprint(&image)?});
            }
            _ => {
                return Err(err(
                    "INPUT_REQUIRED",
                    "请按本次现场活动的要求提供对应输入。",
                ));
            }
        }
        let label = format!(
            "现场签到 · {} [{}] · {} [{aid}]",
            c.name,
            c.key,
            string(&info["title"])
        );
        Preview {
            client: self,
            kind: "checkin",
            target: json!(["checkin", c.key, aid]),
            label,
            payload: json!({"details":info,"values":args}),
            display,
            ttl: if mode == "qr" { 20 } else { 90 },
        }
        .save()
    }
    pub fn commit_checkin(&self, body: &Value) -> Result {
        let d = &body["details"];
        let aid = string(&d["id"]);
        let c = self.course(&string(&d["course"]))?;
        require(
            &self.checkin(&c, &aid)? == d && d["requires_device"] == false,
            "STALE",
            "现场要求已变化，请重新预览。",
        )?;
        require(
            !self.who.name.is_empty(),
            "ACCOUNT_UNVERIFIED",
            "未确认本人姓名。",
        )?;
        let v = &body["values"];
        let mut pairs = BTreeMap::from([
            ("activeId", aid.clone()),
            ("uid", self.who.uid.clone()),
            ("fid", self.who.fid.clone()),
            ("name", self.who.name.clone()),
            ("appType", "15".to_owned()),
        ]);
        if v["code"].is_string() {
            pairs.insert("signCode", string(&v["code"]));
        }
        if v["qr"].is_string() {
            pairs.insert("enc", string(&v["qr"]));
        }
        if v["photo"].is_string() {
            let image = self.photo(&string(&v["photo"]), &string(&v["folder"]))?;
            require(
                fingerprint(&image)? == string(&v["digest"]),
                "STALE",
                "照片已变化。",
            )?;
            pairs.insert("objectId", string(&image["object_id"]));
        }
        let pre = self
            .http
            .get(format!("{MOBILE}/newsign/preSign"))
            .query(&[
                ("courseId", c.id.as_str()),
                ("classId", &c.class),
                ("activePrimaryId", &aid),
                ("activeId", &aid),
                ("uid", &self.who.uid),
                ("general", "1"),
                ("appType", "15"),
                ("ut", "s"),
            ])
            .send()?;
        let html = pre.text()?;
        require(
            !html.is_empty()
                && ![
                    "开启定位",
                    "完成验证",
                    "人脸识别",
                    "打开学习通",
                    "签到已结束",
                ]
                .iter()
                .any(|s| html.contains(s)),
            "OFFICIAL_REQUIRED",
            "请在现场通过官方客户端完成要求。",
        )?;
        self.begin_write()?;
        let reply = receipt(
            self.http
                .get(format!("{MOBILE}/pptSign/stuSignajax"))
                .query(&pairs)
                .header("Referer", pre.url.as_str())
                .single()
                .send(),
        )?;
        let current = self.activity(&c, &aid, false)?;
        Ok(readback(
            reply,
            current["type_id"] == 2 && current["participated"] == true,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn qr_binding() {
        let url = "https://mobilelearn.chaoxing.com/a?activeId=11&enc=123456";
        assert!(qr_input(url, "22").is_err());
        assert!(qr_input(&format!("{url}&enc=123456"), "11").is_err());
        assert!(qr_input(url, "11").is_ok());
    }
    #[test]
    fn required_device() {
        let c = Course {
            key: "1:2".into(),
            id: "1".into(),
            class: "2".into(),
            cpi: "3".into(),
            name: "课程".into(),
            teacher: "".into(),
        };
        let row = json!({"type_id":2,"subtype":"0"});
        for field in ["ifFace", "ifBluetooth", "locationRange", "needVerify"] {
            assert_eq!(
                details(&row, &c, "12", &json!({"ifphoto":false,field:1})).unwrap()["requires_device"],
                true
            );
        }
        assert!(details(&row, &c, "12", &json!({"classId":"2"})).is_err());
    }
}
