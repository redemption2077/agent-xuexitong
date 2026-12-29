use super::*;
use crate::journal::{Preview, readback, receipt};

// Names and generic record ids never identify the signed-in student. An incomplete
// list can establish presence, but cannot establish absence.
fn listed(rows: &Value, uid: &str) -> Option<bool> {
    let items = rows.as_array()?;
    let mut complete = true;
    for row in items {
        let mut ids = ["userId", "uid", "puid"]
            .into_iter()
            .filter_map(|key| row.get(key).filter(|v| !v.is_null()).map(string));
        let Some(id) = ids.next() else {
            complete = false;
            continue;
        };
        if !is_id(&id) || id == "0" || ids.any(|other| other != id) {
            complete = false;
        } else if id == uid {
            return Some(true);
        }
    }
    complete.then_some(false)
}

fn pick_result(mut view: Value, data: &Value, uid: &str) -> Value {
    let chosen = &data["userListChoose"];
    let count = chosen
        .as_array()
        .map(Vec::len)
        .filter(|n| data["count"].is_null() || int(&data["count"]) == Some(*n as i64));
    let picked = listed(chosen, uid).filter(|found| *found || count.is_some());
    view["picked"] = json!(picked);
    view["selected_count"] = json!(count);
    view["state"] = json!(match picked {
        Some(true) => "picked",
        Some(false) if int(&data["status"]) == Some(2) || view["status_code"] == 2 => "not_picked",
        Some(false) => "waiting",
        None => "unknown",
    });
    view
}

fn bit(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}
// attendList contains participants, not winners. A class roster or an
// unscoped selection flag cannot establish a personal result.
fn buzz_state(d: &Value, uid: &str, own: Option<bool>) -> (Option<bool>, Option<bool>) {
    let flag = bit(&d["isChoose"]);
    let chosen = listed(&d["userListChoose"], uid);
    let picked = chosen.filter(|v| flag.is_none_or(|b| *v == b));
    let signals = [
        own,
        bit(&d["isAnswer"]),
        bit(&d["isAttend"]),
        listed(&d["attendList"], uid),
        chosen.filter(|b| *b),
    ];
    let joined = match (
        signals.contains(&Some(true)),
        signals.contains(&Some(false)),
    ) {
        (true, false) => Some(true),
        (false, true) if flag != Some(true) => Some(false),
        _ => None,
    };
    (joined, picked.filter(|b| !*b || joined == Some(true)))
}

fn answer_limit(config: &Value) -> Result<Option<usize>> {
    if config.is_null() || config == "" {
        return Ok(None);
    }
    let parsed: Value;
    let config = if let Some(text) = config.as_str() {
        parsed = serde_json::from_str(text).map_err(|_| unknown())?;
        &parsed
    } else {
        config
    };
    let fields = config.as_object().ok_or_else(unknown)?;
    let Some(raw) = fields.get("allowAnswerStuNum").filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let n = int(raw)
        .and_then(|i| usize::try_from(i).ok())
        .ok_or_else(unknown)?;
    Ok((n > 0).then_some(n))
}

impl Client<'_> {
    pub(crate) fn pick(&self, c: &Course, aid: &str) -> Result {
        let row = self.typed_activity(c, aid, 11, false)?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .to_string();
        let raw = self
            .http
            .get(format!("{MOBILE}/widget/webcache/pick/stu/pickAttend"))
            .query(&[
                ("activeId", aid),
                ("qasort", "0"),
                ("screenMode", "0"),
                ("webCacheId", aid),
                ("_", &stamp),
            ])
            .single()
            .json()?;
        let data = response(&raw)?;
        check_detail(c, aid, data)?;
        Ok(pick_result(context(c, &row), data, &self.who.uid))
    }
    pub(crate) fn buzz(&self, c: &Course, aid: &str, write: bool) -> Result {
        let row = self.typed_activity(c, aid, 4, write)?;
        let raw = self
            .http
            .get(format!("{MOBILE}/v2/apis/answer/getAnswerAttendInfo"))
            .query(&[
                ("courseId", c.id.as_str()),
                ("classId", &c.class),
                ("activeId", aid),
                ("role", "0"),
            ])
            .single()
            .json()?;
        self.buzz_detail(c, &row, response(&raw)?, write)
    }
    fn buzz_detail(&self, c: &Course, row: &Value, d: &Value, write: bool) -> Result {
        let aid = string(&row["id"]);
        check_detail(c, &aid, d)?;
        let active = &d["pptActive"];
        if !active.is_null() {
            check_active(c, row, active, write)?;
        }
        let limit = answer_limit(&active["configJson"]);
        let count = d["attendList"].as_array().map(Vec::len);
        let open = check_open(row).is_ok()
            && !truth(&d["isdelete"])
            && (d["status"].is_null() || int(&d["status"]) == Some(1))
            && (active.is_null() || check_active(c, row, active, true).is_ok())
            && limit
                .as_ref()
                .is_ok_and(|cap| cap.is_none_or(|n| count.is_some_and(|len| len < n)));
        if write {
            require(
                open,
                "CLOSED",
                "抢答未开放、已结束、人数已满或无法核实名额。",
            )?;
        }
        let (joined, picked) = buzz_state(d, &self.who.uid, self.own_attend(c, &aid, d)?);
        let mut data = context(c, row);
        let mut question = first(d, &["content", "question", "title"]);
        if question.is_empty() {
            question = string(&active["content"]);
        }
        data["question"] = json!(clean(&dom::plain(&question), 3000));
        data["participated"] = json!(joined);
        data["picked"] = json!(picked);
        data["open"] = json!(open);
        data["participant_limit"] = json!(limit.unwrap_or_default());
        if write {
            ensure_new(&data)?
        }
        // Other students joining does not invalidate the question or this approval.
        // The capacity check above still runs on every confirmation.
        let mut view = versioned(data)?;
        view["participant_count"] = json!(count);
        Ok(view)
    }
    pub(crate) fn prepare_buzz(&self, course: &str, aid: &str) -> Result {
        let c = self.course(course)?;
        let data = self.buzz(&c, aid, true)?;
        Preview {
            client: self,
            kind: "buzz",
            target: json!(["buzz", c.key, aid]),
            label: label("参与抢答", &c, &data),
            ttl: 20,
            payload: json!({"course":c.key,"activity":aid,"revision":data["revision"]}),
            display: json!({"activity":data,"effect":"发送一次抢答申请，是否选中取决于课堂结果。"}),
        }
        .save()
    }
    pub(crate) fn commit_buzz(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let aid = string(&b["activity"]);
        let data = self.buzz(&c, &aid, true)?;
        match_revision(&data, &string(&b["revision"]))?;
        self.begin_write()?;
        let reply = receipt(
            self.http
                .post(format!("{MOBILE}/v2/apis/answer/stuAnswer"))
                .query(&[
                    ("courseId", c.id.as_str()),
                    ("classId", &c.class),
                    ("activeId", &aid),
                    ("enterAnswer", ""),
                ])
                .single()
                .send(),
        )?;
        let after = self.buzz(&c, &aid, false)?;
        let mut r = readback(reply, after["participated"] == true);
        r["participated"] = after["participated"].clone();
        r["picked"] = after["picked"].clone();
        if r["verified"] == true {
            r["message"] = json!(if r["picked"] == true {
                "已参与抢答，平台显示本人被选中。"
            } else {
                "平台已记录本人参与抢答，未确认被选中。"
            });
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests;
