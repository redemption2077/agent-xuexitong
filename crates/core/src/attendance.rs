mod history;
mod location;
mod media;
mod requirements;
#[cfg(test)]
mod tests;

use crate::{
    auth::Client,
    catalog::PrepareCheckin,
    classroom::{check_detail, check_open, display_time, response},
    common::*,
    courses::Course,
    journal::{Preview, personal_readback, receipt},
    net::{MOBILE, safe},
};
use media::Image;
use requirements::{details, eligible, preflight};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn qr_error() -> Problem {
    err("QR_MISMATCH", "请输入与当前活动一致的完整现场二维码。")
}
pub(crate) use media::{scan_capture, scan_staged};
pub(crate) fn qr_input(link: &str, aid: &str) -> Result<String> {
    let link = link.trim();
    require(
        link.len() <= 4096 && !link.chars().any(|c| c.is_control() || c.is_whitespace()),
        "QR_MISMATCH",
        "现场二维码格式异常。",
    )?;
    let pairs = if let Some(query) = link.strip_prefix("SIGNIN:") {
        url::form_urlencoded::parse(query.trim_start_matches('?').as_bytes())
            .into_owned()
            .collect::<Vec<_>>()
    } else {
        let u = safe(link, false).map_err(|_| qr_error())?;
        if !matches!(
            u.host_str(),
            Some("mobilelearn.chaoxing.com" | "passport2.chaoxing.com")
        ) {
            return Err(qr_error());
        }
        u.query_pairs().into_owned().collect()
    };
    let (mut key, mut value) = (None, None);
    for (k, v) in pairs {
        match k.as_str() {
            "activeId" | "activeid" | "activePrimaryId" | "id" | "aid" => {
                if key.replace(v).is_some() {
                    return Err(qr_error());
                }
            }
            "enc" => {
                if value.replace(v).is_some() {
                    return Err(qr_error());
                }
            }
            _ => {}
        }
    }
    let enc = value.ok_or_else(qr_error)?;
    if key.as_deref() != Some(aid)
        || !(6..=256).contains(&enc.len())
        || !enc
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.=-".contains(&c))
    {
        return Err(qr_error());
    }
    Ok(enc)
}

impl Client<'_> {
    pub fn checkin(&self, c: &Course, aid: &str) -> Result {
        let row = self.activity(c, aid, false)?;
        require(
            matches!(int(&row["type_id"]), Some(2 | 54 | 74)),
            "NOT_SIGN",
            "请选择签到或签退活动。",
        )?;
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/active/getPPTActiveInfo"))
            .query(&[("activeId", aid)])
            .json()?;
        let mut v = details(&row, c, aid, response(&raw)?)?;
        match self.record(c, &v) {
            Ok(record) => {
                v["record_checked"] = json!(true);
                v["participated"] = record["participated"].clone();
                v["record"] = record;
            }
            Err(e) if e.fatal() => return Err(e),
            Err(e) => {
                v["record_checked"] = json!(false);
                v["record_error"] = json!(e.code);
            }
        }
        let blocked = eligible(&v).err();
        v["can_prepare"] = json!(blocked.is_none());
        if let Some(reason) = blocked {
            v["block_code"] = json!(reason.code);
            v["block_message"] = json!(reason.message);
        }
        Ok(v)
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
                && media::valid_object(&string(&row["object_id"]))
                && row["puid"] == self.who.uid,
            "PHOTO_MISSING",
            "请从本人云盘选择 PNG 或 JPEG 照片。",
        )?;
        Ok(row.clone())
    }
    pub fn prepare_checkin(&self, mut q: PrepareCheckin) -> Result {
        let c = self.course(&q.course)?;
        if !q.scan_ref.is_empty() {
            require(
                q.qr_link.is_empty() && q.qr_file.is_empty(),
                "INPUT_REQUIRED",
                "现场二维码只能选择一种来源。",
            )?;
            q.qr_link = self
                .app
                .captured_signin(&q.scan_ref, &q.activity_id, &c, &self.who.uid)?;
        }
        let aid = q.activity_id.clone();
        let info = self.checkin(&c, &aid)?;
        eligible(&info)?;
        let mut display = info.clone();
        let mut args = json!({});
        let mode = string(&info["mode"]);
        if mode == "qr" && info["rotating"] == true {
            display["qr_notice"] =
                json!("现场二维码会更新，可能早于预览失效。请核对现场显示的二维码。");
        }
        let inputs = [&q.code, &q.qr_link, &q.photo_id, &q.qr_file, &q.photo_file]
            .into_iter()
            .filter(|s| !s.is_empty())
            .count();
        require(
            inputs == usize::from(!matches!(mode.as_str(), "normal" | "location"))
                && (q.folder.is_empty() || !q.photo_id.is_empty()),
            "INPUT_REQUIRED",
            "请只提供当前活动所需的一种现场材料。",
        )?;
        match mode.as_str() {
            "normal" | "location" => {}
            "gesture" | "code"
                if !q.code.is_empty()
                    && q.code.len() <= 20
                    && q.code.bytes().all(|b| {
                        if mode == "gesture" {
                            b.is_ascii_digit()
                        } else {
                            b.is_ascii_alphanumeric()
                        }
                    }) =>
            {
                args["code"] = json!(q.code);
                display["code_length"] = json!(q.code.len());
            }
            "qr" if !q.qr_link.is_empty() => args["qr"] = json!(qr_input(&q.qr_link, &aid)?),
            "qr" if !q.qr_file.is_empty() => {
                let photo = Image::staged(self, &q.qr_file)?;
                photo.scan(&aid)?;
                args["qr_file"] = photo.info();
                display["qr_scanned"] = json!(true);
            }
            "photo" if !q.photo_id.is_empty() => {
                let image = self.photo(&q.photo_id, &q.folder)?;
                display["photo"] = image["name"].clone();
                args = json!({"photo":q.photo_id,"folder":q.folder,"digest":fingerprint(&image)?});
            }
            "photo" if !q.photo_file.is_empty() => {
                let file = Image::staged(self, &q.photo_file)?.info();
                display["photo"] = file.clone();
                display["upload"] = json!(
                    "确认后先把原图上传本人学习通云盘。原图可能包含拍摄位置等信息，考勤失败时云盘仍可能保留照片。"
                );
                args["photo_file"] = file;
            }
            _ => return Err(err("INPUT_REQUIRED", "请按活动类型提供有效的现场输入。")),
        }
        let mut ttl = self
            .attach_location(&q, &info, &mut args, &mut display)?
            .min(if mode == "qr" { 20 } else { 90 });
        let t = now();
        if let Some(end) = int(&info["ends_at"]) {
            ttl = ttl.min((end + 999) / 1000 - t);
        }
        require(ttl > 0, "CLOSED", "活动已结束。")?;
        let label = format!(
            "现场{} · {} [{}] · {} [{aid}]",
            string(&info["action"]),
            c.name,
            c.key,
            string(&info["title"])
        );
        Preview {
            client: self,
            kind: "checkin",
            target: json!(["checkin", c.key, aid]),
            label,
            payload: json!({"details":info,"values":args,"valid_until":t+ttl}),
            display,
            ttl,
        }
        .save()
    }

    pub fn commit_checkin(&self, body: &Value) -> Result {
        let d = &body["details"];
        let aid = string(&d["id"]);
        let c = self.course(&string(&d["course"]))?;
        let fresh = self.checkin(&c, &aid)?;
        eligible(&fresh)?;
        require(&fresh == d, "STALE", "现场要求已变化，请重新预览。")?;
        require(
            !self.who.name.is_empty(),
            "ACCOUNT_UNVERIFIED",
            "未确认本人姓名。",
        )?;
        let v = &body["values"];
        let mut pairs = BTreeMap::from([
            ("activeId", aid.clone()),
            ("courseId", c.id.clone()),
            ("classId", c.class.clone()),
            ("uid", self.who.uid.clone()),
            ("fid", self.who.fid.clone()),
            ("name", self.who.name.clone()),
            ("appType", "15".into()),
        ]);
        if v["code"].is_string() {
            pairs.insert("signCode", string(&v["code"]));
        }
        if v["qr"].is_string() {
            pairs.insert("enc", string(&v["qr"]));
        }
        if v["photo"].is_string() {
            let photo = self.photo(&string(&v["photo"]), &string(&v["folder"]))?;
            require(
                fingerprint(&photo)? == string(&v["digest"]),
                "STALE",
                "照片已变化。",
            )?;
            pairs.insert("objectId", string(&photo["object_id"]));
        }
        let mut upload = None;
        for k in ["qr_file", "photo_file"] {
            if !v[k].is_object() {
                continue;
            }
            let image = Image::staged(self, &string(&v[k]["name"]))?;
            require(image.info() == v[k], "STALE", "待交照片已变化。")?;
            if k == "qr_file" {
                pairs.insert("enc", image.scan(&aid)?);
            } else {
                upload = Some(image);
            }
        }
        let still_open = || {
            check_open(d)?;
            require(
                int(&body["valid_until"]).is_some_and(|t| t > now()),
                "STALE",
                "现场材料或预览已过期，请重新预览。",
            )
        };
        still_open()?;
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
            .single()
            .send()?;
        preflight(pre.status, pre.text()?, &aid)?;
        still_open()?;
        let position = self.resolved_position(d, v)?;
        if let Some(pos) = &position {
            location::add_fields(pos, &mut pairs)?;
        }
        let ready = || {
            still_open()?;
            if let Some(pos) = &position {
                pos.check()?;
            }
            Ok(())
        };
        let uploaded = upload.is_some();
        if let Some(file) = upload {
            let object = match file.upload(self, ready) {
                Ok(object) => object,
                Err(e) if !self.started.get() => return Err(e),
                Err(e) => {
                    return Ok(json!({"state":"uncertain","verified":false,
                    "phase":"photo_upload","code":e.code,"photo_uploaded":null,"checkin_sent":false,
                    "message":"未能核实照片是否已上传，未发送考勤请求。请先检查本人云盘。"}));
                }
            };
            pairs.insert("objectId", object);
            if let Err(e) = self.verify_generation().and_then(|_| ready()) {
                return Ok(json!({"state":"uncertain","verified":false,
                    "phase":"photo_uploaded","code":e.code,"photo_uploaded":true,"checkin_sent":false,
                    "message":"照片已上传本人云盘。现场条件已变化，未发送考勤请求。"}));
            }
        } else {
            ready()?;
            self.begin_write()?;
        }
        let reply = receipt(
            self.http
                .get(format!("{MOBILE}/pptSign/stuSignajax"))
                .query(&pairs)
                .header("Referer", pre.url.as_str())
                .single()
                .send(),
        );
        let (reply, current) =
            match reply.and_then(|r| self.record(&c, d).map(|record| (r, record))) {
                Ok(pair) => pair,
                Err(e) => {
                    return Ok(json!({"state":"uncertain","verified":false,
                "phase":"attendance","code":e.code,"photo_uploaded":uploaded,
                "message":"未能核实本人的考勤记录，请先核对平台状态，勿重复提交。"}));
                }
            };
        let recorded = current["participated"] == true && current["activity_id"] == aid;
        let matched = matches!(int(&current["status_code"]), Some(1 | 9));
        let mut result = personal_readback(reply, recorded, matched);
        result["record"] = current;
        result["photo_uploaded"] = json!(uploaded);
        Ok(result)
    }
}
