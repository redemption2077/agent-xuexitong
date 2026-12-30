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
    #[serde(default)]
    reviewed: bool,
}
fn questions() -> Result<Vec<Question>> {
    serde_json::from_value(json!([
        {"id":"101","kind":"single","stem":"红色和蓝色中，哪一种通常给人冷感？","has_media":true,
        "images":[{"slot":"stem","name":"冷暖色对照","_source":"demo:exam-colors"}],"options":[{"label":"A","text":"红色"},{"label":"B","text":"蓝色"}]},
        {"id":"102","kind":"multiple","stem":"请选择平面构成中的基本要素。","options":[{"label":"A","text":"点"},{"label":"B","text":"线"},{"label":"C","text":"面"},{"label":"D","text":"温度"}]},
        {"id":"103","kind":"judge","stem":"改变光源会改变物体呈现的颜色。","options":[{"label":"true","text":"对"},{"label":"false","text":"错"}]},
        {"id":"104","kind":"blanks","stem":"在色相、明度和纯度三个属性中，明暗程度叫作____，鲜艳程度叫作____。","blanks":2},
        {"id":"105","kind":"text","stem":"写一组互补色，并举出一个应用场景。","upload":["image/png","image/jpeg"]}
    ])).map_err(|_|unknown())
}
pub(super) fn swatches() -> Result {
    let pixels = image::RgbImage::from_fn(360, 144, |x, _| {
        if x < 180 {
            image::Rgb([200, 53, 52])
        } else {
            image::Rgb([49, 103, 207])
        }
    });
    let mut out = std::io::Cursor::new(Vec::new());
    pixels
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|_| unknown())?;
    crate::polls::reencode_pixels(out.get_ref())
}
fn feedback(q: &Question) -> paper::Feedback {
    let (reference, analysis) = match q.id.as_str() {
        "101" => ("B", "蓝色通常给人冷感，红色通常给人暖感。"),
        "102" => ("A、B、C", "点、线、面是平面构成的基本要素。"),
        "103" => ("true", "入射光的光谱会影响物体呈现的颜色。"),
        "104" => ("明度、纯度", "明度指明暗程度，纯度指色彩的鲜艳程度。"),
        _ => ("", ""),
    };
    let mine = match &q.answer {
        Some(Answer::Text(s)) => s.clone(),
        Some(Answer::Parts(parts)) => parts.join("、"),
        _ => String::new(),
    };
    let score = if reference.is_empty() {
        "待批阅"
    } else if reference == mine {
        "20 分"
    } else {
        "0 分"
    };
    paper::Feedback {
        mine,
        reference: reference.into(),
        analysis: analysis.into(),
        score: score.into(),
        comment: String::new(),
        ..Default::default()
    }
}
impl Practice {
    fn score(&self) -> String {
        let points = self
            .items
            .iter()
            .filter(|q| feedback(q).score == "20 分")
            .count()
            * 20;
        format!("客观题 {points} / 80 分")
    }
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
                    position: None,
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
        if self.submitted && self.reviewed {
            visible = self.items.clone();
            for q in &mut visible {
                q.feedback = Some(feedback(q));
                q.upload.clear();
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
                report: self.submitted.then(|| paper::Report {
                    score: self.score(),
                    comment: "离线演示，简答题待批阅。".into(),
                    can_review: !self.reviewed,
                    ..Default::default()
                }),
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
    if entry["review_only"] == true {
        let mut exam = current(c, "")?;
        require(
            exam.submitted && exam.key == entry["exam_key"],
            "NOT_SUBMITTED",
            "未找到已交模拟试卷。",
        )?;
        c.begin_write()?;
        exam.reviewed = true;
        c.app.paths.put(FILE, &exam)?;
        return Ok(
            json!({"state":"opened","window_id":exam.window,"phase":"submitted","message":"模拟试卷详情已打开。"}),
        );
    }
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
        reviewed: false,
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
        Operation::Image(photo) => {
            let q = p
                .items
                .iter_mut()
                .find(|q| q.id == photo.question_id)
                .ok_or_else(bad)?;
            q.answer_media = true;
            q.upload.clear();
        }
        Operation::Review => p.reviewed = true,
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
    if matches!(op, Operation::Submit { .. }) {
        c.app.paths.write(DONE, p.score().as_bytes())?;
    }
    let after = inspect(c, &before.window_id)?;
    let message = match op {
        Operation::Review => "已打开模拟试卷详情。",
        Operation::Image(_) => "模拟窗口已处理所选图片。未上传到真实平台。",
        Operation::Start => "模拟考试已开始。",
        Operation::Page(_) => "已切换页面。",
        Operation::Save(_) => "演示平台已暂存，尚未交卷。",
        Operation::Submit { .. } => "演示平台已收到交卷请求。",
    };
    Ok(json!({"state":"verified","phase":after.page.phase,"verified":true,"message":message}))
}
