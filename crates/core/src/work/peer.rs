//! One assigned student evaluation at a time. Use anonymous, account-bound review references,
//! never a student identifier, user-selected URL or an inferred grade.
use super::*;
use crate::{
    catalog::PreparePeerReview,
    forms::Fields,
    journal::{Preview, readback, receipt},
};
use roster::Slot;
mod form;
mod roster;
#[cfg(test)]
mod tests;

const API: &str = "https://mooc1-api.chaoxing.com";
const SUBMIT: &str = "https://mooc1-api.chaoxing.com/mooc-ans/work/phone/evalMark-submit";

struct Sheet {
    display: Value,
    slot: Slot,
    fields: Fields,
    ids: Vec<String>,
}
impl Sheet {
    fn validate(&self, revision: &str, scores: &[f64], notes: &[String]) -> Result<()> {
        require(
            self.display["revision"] == revision,
            "STALE",
            "答卷或评分标准已变化，请重新阅读。",
        )?;
        require(
            self.display["writable"] == true,
            "CLOSED",
            "已评、未开放或页面无法完整核实，请先查看原互评。",
        )?;
        require(
            scores.len() == self.ids.len() && notes.len() == self.ids.len(),
            "INCOMPLETE",
            "请逐项核实并填写评分和评语。",
        )?;
        for (i, (score, note)) in scores.iter().zip(notes).enumerate() {
            let row = &self.display["criteria"][i];
            let min = row["minimum"].as_f64().ok_or_else(unknown)?;
            let max = row["maximum"].as_f64().ok_or_else(unknown)?;
            let step = row["step"].as_f64().ok_or_else(unknown)?;
            let steps = (*score - min) / step;
            require(
                score.is_finite()
                    && (min..=max).contains(score)
                    && (steps - steps.round()).abs() < 1e-7,
                "BAD_SCORE",
                "评分超出允许范围或不符合评分间隔。",
            )?;
            require(
                (row["can_comment"] == true || note.is_empty())
                    && (row["comment_required"] != true || !note.trim().is_empty())
                    && note.trim() == note
                    && note == &clean(note, 2000)
                    && !dom::unescape(note).contains(['<', '>', '\r'])
                    && note.encode_utf16().count()
                        <= row["comment_limit"].as_u64().unwrap_or(0) as usize,
                "BAD_COMMENT",
                "请核对必填要求，评语限纯文本，不得含标记或凭据。",
            )?;
        }
        Ok(())
    }
    fn body(&self, scores: &[f64], notes: &[String]) -> Fields {
        let mut out = self.fields.clone();
        out.insert("tempSave".into(), "false".into());
        for (i, id) in self.ids.iter().enumerate() {
            out.insert(format!("score{id}"), scores[i].to_string());
            out.insert(format!("comment{id}"), notes[i].clone());
        }
        if notes.len() == 1 {
            let text = &notes[0];
            let rendered = if text.is_empty() {
                String::new()
            } else {
                format!(
                    "<p>{}</p>",
                    html_escape::encode_text(text).replace('\n', "<br>")
                )
            };
            out.insert("editorValue".into(), rendered);
        }
        out
    }
    fn observed(&self, prior: &Sheet, scores: &[f64], notes: &[String]) -> bool {
        self.fields == prior.fields
            && self.ids == prior.ids
            && self.display["status"] == "已评"
            && self.display["review_ref"] == prior.display["review_ref"]
            && self.display["title"] == prior.display["title"]
            && scores
                .iter()
                .zip(notes)
                .enumerate()
                .all(|(i, (score, note))| {
                    let actual = &self.display["criteria"][i];
                    let expected = &prior.display["criteria"][i];
                    actual["question"] == expected["question"]
                        && actual["work"] == expected["work"]
                        && actual["maximum"] == expected["maximum"]
                        && actual["my_score"].as_f64() == Some(*score)
                        && actual["my_comment"] == *note
                })
    }
}

impl Client<'_> {
    fn peer_work(&self, c: &Course, w: &str) -> Result<Work> {
        id(w)?;
        self.work_index(c)?
            .peers
            .into_iter()
            .find(|row| row.work_id == w)
            .ok_or_else(|| err("NO_PEER_REVIEW", "未找到本班对应的互评入口。"))
    }
    pub fn peer_reviews(&self, course: &str, w: &str) -> Result {
        let c = self.course(course)?;
        if w.is_empty() {
            return Ok(json!({"course":c,"items":self.work_index(&c)?.peers}));
        }
        let row = self.peer_work(&c, w)?;
        let page = self.http.get(row.url.as_str()).single().send()?;
        require(
            page.status == 200,
            "NO_PEER_REVIEW",
            "互评入口发生变化，请重新核对。",
        )?;
        let raw = page.text()?;
        let fields = dom::fields(raw);
        for (name, v) in [
            ("courseId", &c.id),
            ("classId", &c.class),
            ("clazzId", &c.class),
            ("workId", &row.work_id),
        ] {
            require(
                !fields.iter().any(|(k, value)| {
                    k.eq_ignore_ascii_case(name) && !value.is_empty() && value != v
                }),
                "TARGET_CHANGED",
                "互评作业范围不一致。",
            )?;
        }
        let window = links::window(raw)?;
        let mut data = json!({"course":c,"work_id":row.work_id,"title":row.title,"status":row.status,
            "window":(!window.is_empty()).then_some(&window),"items":[],"complete":false});
        let list = match roster::load(self, &c, &row) {
            Ok(v) => v,
            Err(e) if matches!(e.code, "HTTP_ERROR" | "UNKNOWN_PAGE" | "NO_PEER_REVIEW") => {
                data["reason"] = json!("未核实分配的互评答卷，请查看原页面。");
                return Ok(data);
            }
            Err(e) => return Err(e),
        };
        if window.is_empty() && !list.window.is_empty() {
            data["window"] = json!(list.window);
        }
        data["items"] = list.display();
        data["complete"] = json!(list.complete);
        Ok(data)
    }
    fn peer_sheet(&self, c: &Course, w: &str, reference: &str) -> Result<Sheet> {
        require(
            reference.len() == 64 && reference.bytes().all(|v| v.is_ascii_hexdigit()),
            "INVALID_ID",
            "请选择当前账号的互评记录。",
        )?;
        let work = self.peer_work(c, w)?;
        let roster = roster::load(self, c, &work)?;
        let slot = roster
            .rows
            .into_iter()
            .find(|s| s.key == reference)
            .ok_or_else(|| err("NO_PEER_REVIEW", "当前分配列表中未找到这份答卷。"))?;
        let page = self
            .http
            .get(slot.page.as_str())
            .single()
            .limit(3 * 1024 * 1024)
            .send()?;
        require(
            page.status == 200,
            "NO_PEER_REVIEW",
            "评阅页面需要进一步核实。",
        )?;
        form::parse(self, c, &work, slot, page.text()?)
    }
    pub fn peer_review(&self, course: &str, w: &str, r: &str) -> Result {
        Ok(self.peer_sheet(&self.course(course)?, w, r)?.display)
    }
    pub fn prepare_peer_review(&self, q: PreparePeerReview) -> Result {
        let c = self.course(&q.course)?;
        let sheet = self.peer_sheet(&c, &q.work_id, &q.review_ref)?;
        let comments = if q.comments.is_empty() {
            vec![String::new(); q.scores.len()]
        } else {
            q.comments
        };
        sheet.validate(&q.revision, &q.scores, &comments)?;
        let label = format!(
            "提交互评 · {} [{}] · {} [{}] · {}",
            c.name,
            c.key,
            string(&sheet.display["title"]),
            q.work_id,
            string(&sheet.display["label"])
        );
        let items = q
            .scores
            .iter()
            .zip(&comments)
            .enumerate()
            .map(|(i, (value, comment))| {
                json!({"number":i+1,
            "maximum":sheet.display["criteria"][i]["maximum"],"score":value,"comment":comment})
            })
            .collect::<Vec<_>>();
        Preview{client:self,kind:"peer_review",label,ttl:180,
          target:json!(["peer_review",c.key,q.work_id,q.review_ref]),
          payload:json!({"course":c.key,"work":q.work_id,"review_ref":q.review_ref,"revision":q.revision,"scores":q.scores,"comments":comments}),
          display:json!({"title":sheet.display["title"],"paper":sheet.display["label"],"items":items,
            "message":"本次互评可能影响同学成绩，确认后仅提交这一份答卷。"})}.save()
    }
    pub fn commit_peer_review(&self, b: &Value) -> Result {
        let c = self.course(&string(&b["course"]))?;
        let work = string(&b["work"]);
        let key = string(&b["review_ref"]);
        let scores: Vec<f64> = serde_json::from_value(b["scores"].clone()).map_err(|_| bad())?;
        let comments: Vec<String> =
            serde_json::from_value(b["comments"].clone()).map_err(|_| bad())?;
        let sheet = self.peer_sheet(&c, &work, &key)?;
        sheet.validate(&string(&b["revision"]), &scores, &comments)?;
        let body = sheet.body(&scores, &comments);
        self.begin_write()?;
        let reply = receipt(
            self.http
                .post(SUBMIT)
                .header("Referer", sheet.slot.page.as_str())
                .header("Origin", API)
                .header("X-Requested-With", "XMLHttpRequest")
                .form(&body)
                .single()
                .send(),
        )?;
        if reply == "rejected" {
            return Ok(readback(reply, false));
        }
        self.pause(500);
        let verified = self
            .peer_sheet(&c, &work, &key)?
            .observed(&sheet, &scores, &comments);
        let mut result = readback(reply, verified);
        result["evaluation_matched"] = json!(verified);
        if verified {
            result["message"] = json!("已从同一份答卷核对本人评分和评语。");
        }
        Ok(result)
    }
}
