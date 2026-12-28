//! Platform-independent transitions. A browser only runs the fixed, bundled page adapter.
use super::paper::Page;
use super::*;
use std::{thread, time::Duration};
pub(super) const DRIVER: &str = include_str!("page.js");
pub(super) const ENTRY: &str = include_str!("entry.js");
pub(super) trait Engine {
    fn run_page(&mut self, input: Value) -> Result;
    fn sync_tab(&mut self) -> Result<()> {
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Call {
    Inspect,
    Change {
        revision: String,
        operation: Operation,
    },
}
pub(super) struct ExamTab<B: Engine> {
    pub browser: B,
    pub name: String,
    pub key: String,
    pub id: String,
    pub owner: String,
    pub bound: Option<String>,
}
impl<B: Engine> ExamTab<B> {
    fn evaluate(&mut self, input: Value) -> Result {
        let r = self.browser.run_page(input)?;
        match r["code"].as_str() {
            Some("TARGET_CHANGED") => Err(err("TARGET_CHANGED", "试卷或账号已改变。")),
            Some("OFFICIAL_REQUIRED") => Err(err("OFFICIAL_REQUIRED", "请本人处理平台要求。")),
            Some("EXAM_STRUCTURE") => Err(err("EXAM_STRUCTURE", "当前控件或题号有歧义。")),
            _ => Ok(r),
        }
    }
    pub fn inspect(&mut self) -> Result<Screen> {
        self.browser.sync_tab()?;
        let mut r = self.evaluate(json!({"op":"inspect","exam":self.name,"uid":self.owner}))?;
        let page: Page = serde_json::from_value(r["page"].take()).map_err(|_| unknown())?;
        let identity = string(&r["identity"]);
        if page.phase == Phase::Answering {
            require(!identity.is_empty(), "TARGET_CHANGED", "无法绑定唯一试卷。")?;
            require(
                self.bound.as_ref().is_none_or(|s| *s == identity),
                "TARGET_CHANGED",
                "试卷已切换。",
            )?;
            self.bound = Some(identity.clone());
        }
        let state = Screen {
            key: self.key.clone(),
            name: self.name.clone(),
            window_id: self.id.clone(),
            binding: identity,
            page,
        };
        state.verify()?;
        Ok(state)
    }
    /// Each platform page evaluation has a timeout. Use small groups, re-check
    /// the document and every previously filled answer before starting another.
    fn fill(&mut self, mut current: Screen, answers: &Answers) -> Result {
        let mut confirmed = Answers::new();
        let mut indicator = true;
        let cutoff = std::time::Instant::now() + Duration::from_secs(115);
        let mut pending = answers.iter().peekable();
        let partial = |seen: &Answers| -> Value {
            let missing: Vec<_> = answers
                .keys()
                .filter(|id| !seen.contains_key(*id))
                .collect();
            json!({"state":"uncertain","verified":false,"matched_ids":seen.keys().collect::<Vec<_>>(),"unverified_ids":missing,
            "message":"本页可能只填写了部分答案。请在原窗口核对未核实的题号，勿重复发送整批。"})
        };
        while pending.peek().is_some() {
            if std::time::Instant::now() >= cutoff {
                return Ok(partial(&confirmed));
            }
            let mut chunk = Answers::new();
            let mut inputs = 0;
            while let Some((id, value)) = pending.peek().copied() {
                let item = current
                    .page
                    .questions
                    .iter()
                    .find(|q| q.id == *id)
                    .ok_or_else(unknown)?;
                let cost = match value {
                    crate::catalog::Answer::Text(_) => 1,
                    crate::catalog::Answer::Parts(parts) => parts.len().max(item.options.len()),
                };
                if !chunk.is_empty() && cost + inputs > 12 {
                    break;
                }
                inputs += cost;
                chunk.insert(id.clone(), value.clone());
                pending.next();
            }
            let view = json!({"op":"perform","exam":current.name,"uid":self.owner,"identity":current.binding,"expected":current.page,
                "operation":Operation::Save(chunk.clone())});
            let outcome = self.evaluate(view);
            match outcome.as_ref().ok().and_then(|v| v["result"].as_str()) {
                Some("stale") if confirmed.is_empty() => {
                    return Ok(json!({"state":"stale","message":"试卷已变化，没有填写答案。"}));
                }
                Some("blocked") if confirmed.is_empty() => {
                    return Ok(json!({"state":"rejected","message":"此页需要本人处理。"}));
                }
                Some("filled") => indicator = false,
                Some("saved") => {}
                _ => return Ok(partial(&confirmed)),
            }
            let mut updated = None;
            for _ in 0..6 {
                thread::sleep(Duration::from_millis(180));
                if let Ok(next) = self.inspect()
                    && !next.page.busy
                {
                    updated = Some(next);
                    break;
                }
            }
            let Some(next) = updated else {
                return Ok(partial(&confirmed));
            };
            if next.page.phase != Phase::Answering
                || next.binding != current.binding
                || next.page.total != current.page.total
                || current.page.questions.len() != next.page.questions.len()
            {
                return Ok(partial(&confirmed));
            }
            let mut matches = true;
            for (old, new) in current
                .page
                .questions
                .iter()
                .zip(next.page.questions.iter())
            {
                let mut expected = old.clone();
                if let Some(value) = chunk.get(&old.id) {
                    expected.answer = Some(value.clone());
                }
                if &expected != new {
                    confirmed.remove(&old.id);
                    matches = false;
                } else if let Some(a) = chunk.get(&old.id) {
                    confirmed.insert(old.id.clone(), a.clone());
                }
            }
            if !matches {
                return Ok(partial(&confirmed));
            }
            current = next;
        }
        Ok(
            json!({"state":"accepted","verified":false,"phase":current.page.phase,"matched_ids":confirmed.keys().collect::<Vec<_>>(),
            "page_matched":true,"save_indicator":indicator,
            "message":if indicator{"页面已提示暂存，且回读答案一致。尚未交卷。"}else{"页面填写内容一致，服务器暂存未核实。请在官方窗口检查。"}}),
        )
    }
    pub fn handle(&mut self, scope: &str, call: Call) -> Result {
        let before = self.inspect()?;
        let Call::Change {
            revision,
            operation,
        } = call
        else {
            return Ok(json!(before));
        };
        let op = match before.validate(scope, &revision, operation) {
            Ok(op) => op,
            Err(_) => return Ok(json!({"state":"stale","message":"页面内容已变化，操作未发出。"})),
        };
        if let Operation::Save(answers) = &op {
            return self.fill(before, answers);
        }
        // Same-document validation in the driver closes the gap after the Rust snapshot check.
        let request = json!({"op":"perform","operation":op,"exam":before.name,"uid":self.owner,
            "identity":before.binding,"expected":before.page});
        let action = self.evaluate(request);
        if let Ok(a) = &action {
            match a["result"].as_str() {
                Some("stale") => {
                    return Ok(json!({"state":"stale","message":"页面已变化，未执行。"}));
                }
                Some("blocked") => {
                    return Ok(
                        json!({"state":"rejected","message":"请在官方窗口处理本人验证或不支持的控件。"}),
                    );
                }
                Some("uncertain") => {
                    return Ok(
                        json!({"state":"uncertain","message":"可能已经写入部分内容，请核对官方页面，勿重发。"}),
                    );
                }
                _ => {}
            }
        }
        if matches!(op, Operation::Submit { .. }) {
            // A navigation can tear down the JS context on a successful click.
            // A submission is verified only by the list readback in the caller.
            thread::sleep(Duration::from_millis(1000));
            return Ok(json!({"state":"accepted","verified":false}));
        }
        let mut last = None;
        for _ in 0..16 {
            thread::sleep(Duration::from_millis(300));
            let Ok(after) = self.inspect() else { continue };
            if after.page.busy {
                continue;
            }
            if matches!(
                after.page.phase,
                Phase::NeedsUser | Phase::Closed | Phase::Submitted
            ) {
                return Ok(
                    json!({"state":"uncertain","phase":after.page.phase,"message":"页面需要本人处理或已结束，请在官方窗口核对。"}),
                );
            }
            match &op {
                Operation::Save(_) => unreachable!("saved through checked groups"),
                Operation::Page(_) => {
                    if after.page.phase == Phase::Answering
                        && before.binding == after.binding
                        && (before.page.questions.iter().map(|q| &q.id).ne(after
                            .page
                            .questions
                            .iter()
                            .map(|q| &q.id))
                            || after.page.navigation != before.page.navigation)
                    {
                        return Ok(
                            json!({"state":"verified","verified":true,"phase":after.page.phase,"message":"已核对切换后的题目页面。"}),
                        );
                    }
                }
                Operation::Start if after.page.phase == Phase::Answering => {
                    return Ok(
                        json!({"state":"verified","verified":true,"phase":"answering","message":"已进入试卷，请以平台倒计时为准。"}),
                    );
                }
                _ => {}
            }
            last = Some(after.page.phase);
        }
        Ok(json!({"state":"uncertain","phase":last,"message":"尚未观察到预期结果，请核对原窗口。"}))
    }
}
