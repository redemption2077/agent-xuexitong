//! A private, deterministic practice exam. Only instantiated by Core::demo().
use super::paper::{Mark, Page, Question};
use super::*;
use crate::catalog::Answer;
const FILE: &str = "demo-exam.json";
pub(super) const DONE: &str = "demo-exam-completed";
#[derive(Serialize, Deserialize)]
struct Practice {
    scope: String,
    name: String,
    key: String,
    window: String,
    started: Option<i64>,
    position: Option<usize>,
    items: Vec<Question>,
    submitted: bool,
}
fn questions() -> Result<Vec<Question>> {
    serde_json::from_value(json!([
        {"id":"101","kind":"single","stem":"红色和蓝色中，哪一种通常给人冷感？","options":[{"label":"A","text":"红色"},{"label":"B","text":"蓝色"}]},
        {"id":"102","kind":"multiple","stem":"请选择平面构成中的基本要素。","options":[{"label":"A","text":"点"},{"label":"B","text":"线"},{"label":"C","text":"面"},{"label":"D","text":"温度"}]},
        {"id":"103","kind":"judge","stem":"改变光源会改变物体呈现的颜色。","options":[{"label":"true","text":"对"},{"label":"false","text":"错"}]},
        {"id":"104","kind":"blanks","stem":"在色相、明度和纯度三个属性中，明暗程度叫作____，鲜艳程度叫作____。","blanks":2},
        {"id":"105","kind":"text","stem":"写一组互补色，并举出一个应用场景。"}
    ])).map_err(|_|unknown())
}
impl Practice {
    fn screen(&self) -> Screen {
        let seconds = self.started.map(|t| 3600 - (now() - t)).unwrap_or(3600);
        let active = self.started.is_some() && !self.submitted && seconds > 0;
        let phase = if self.submitted {
            Phase::Submitted
        } else if seconds <= 0 {
            Phase::Closed
        } else if active {
            Phase::Answering
        } else {
            Phase::Instructions
        };
        let mut visible = vec![];
        let mut navigation = vec![];
        let mut sheet = vec![];
        if active {
            sheet = self
                .items
                .iter()
                .enumerate()
                .map(|(i, q)| Mark {
                    number: i + 1,
                    answered: q.answered(),
                })
                .collect();
            if let Some(i) = self.position {
                if i > 0 {
                    navigation.push(ExamPage::Previous);
                }
                if i + 1 < self.items.len() {
                    navigation.push(ExamPage::Next);
                }
                navigation.push(ExamPage::Overview);
                visible.push(self.items[i].clone());
            } else {
                visible = self.items.clone();
                navigation.push(ExamPage::Back);
            }
        }
        Screen {
            key: self.key.clone(),
            name: self.name.clone(),
            window_id: self.window.clone(),
            binding: "practice".into(),
            page: Page {
                phase,
                notice: "离线练习 · 共 5 题，60 分钟，不会访问真实账号。".into(),
                remaining: if active {
                    format!("{:02}:{:02}", seconds / 60, seconds % 60)
                } else {
                    String::new()
                },
                total: Some(self.items.len()),
                questions: visible,
                navigation,
                sheet,
                can_submit: active,
                can_start: self.started.is_none(),
                busy: false,
            },
        }
    }
}
fn current(c: &Client<'_>, id: &str) -> Result<Practice> {
    c.app
        .paths
        .get::<Practice>(FILE)?
        .filter(|p| p.scope == c.scope && (id.is_empty() || p.window == id))
        .ok_or_else(|| err("NO_WINDOW", "请先确认进入考试。"))
}
pub(super) fn open(c: &Client<'_>, entry: &Value) -> Result {
    require(
        current(c, "").is_err(),
        "BUSY",
        "已有考试窗口，可直接读取试卷。",
    )?;
    let exam = Practice {
        scope: c.scope.clone(),
        name: string(&entry["name"]),
        key: string(&entry["exam_key"]),
        window: random_id()?,
        started: None,
        position: Some(0),
        items: questions()?,
        submitted: false,
    };
    c.begin_write()?;
    c.app.paths.put(FILE, &exam)?;
    Ok(
        json!({"state":"opened","window_id":exam.window,"phase":"instructions","message":"模拟考试说明已打开，尚未开始计时。"}),
    )
}
pub(super) fn inspect(c: &Client<'_>, id: &str) -> Result<Screen> {
    Ok(current(c, id)?.screen())
}
pub(super) fn execute(c: &Client<'_>, before: &Screen, op: &Operation) -> Result {
    let mut p = current(c, &before.window_id)?;
    require(
        p.screen().revision(&c.scope)? == before.revision(&c.scope)?,
        "STALE",
        "模拟试卷已更新。",
    )?;
    match op {
        Operation::Start => p.started = Some(now()),
        Operation::Page(direction) => {
            p.position = match direction {
                ExamPage::Back => Some(0),
                ExamPage::Overview => None,
                ExamPage::Next => Some(p.position.ok_or_else(bad)? + 1),
                ExamPage::Previous => {
                    Some(p.position.and_then(|i| i.checked_sub(1)).ok_or_else(bad)?)
                }
            };
        }
        Operation::Save(map) => {
            for q in &mut p.items {
                if let Some(a) = map.get(&q.id) {
                    q.answer = Some(Answer::clone(a));
                }
            }
        }
        Operation::Submit { .. } => p.submitted = true,
    }
    c.app.paths.put(FILE, &p)?;
    if p.submitted {
        c.app.paths.write(DONE, b"submitted")?;
    }
    let after = inspect(c, &before.window_id)?;
    let message = match op {
        Operation::Start => "模拟考试已开始。",
        Operation::Page(_) => "已切换页面。",
        Operation::Save(_) => "演示平台已暂存，尚未交卷。",
        Operation::Submit { .. } => "演示平台已收到交卷请求。",
    };
    Ok(json!({"state":"verified","phase":after.page.phase,"verified":true,"message":message}))
}
