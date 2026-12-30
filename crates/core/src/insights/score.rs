//! Course grades are never reconstructed by adding raw scores. Publish each source separately.
use super::*;
const COMPONENTS: &[(&str, &str)] = &[
    ("video", "音视频"),
    ("audio", "音频"),
    ("ceyan", "章节测验"),
    ("work", "作业"),
    ("test", "考试"),
    ("pbl", "分组任务"),
    ("attend", "签到"),
    ("active", "课堂活动"),
    ("bbs", "讨论"),
    ("visitTime", "访问次数"),
    ("readTime", "阅读时长"),
    ("liveTime", "直播"),
    ("cxClass", "在线课堂"),
    ("offline", "线下成绩"),
    ("videoTest", "视频测验"),
    ("aiEvaluate", "AI 评价"),
    ("topic", "专题"),
    ("bonus", "加分"),
    ("taskEngine", "任务引擎"),
];

#[derive(Default)]
struct Table {
    my: Value,
    average: Value,
    weights: Value,
    headers: BTreeMap<String, f64>,
    total: Option<f64>,
}
fn read_table(portal: &Portal<'_, '_>, doc: &Html) -> Result<Table> {
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?s)\{\s*"username"\s*:\s*I18N\.(Weight|MyPoint|AveragePoint)\s*,\s*([^{}]+)\}"#,
        )
        .unwrap()
    });
    let mut table = Table::default();
    for node in doc.select(&dom::sel("script:not([src])")) {
        for m in ROW.captures_iter(&node.text().collect::<String>()) {
            require(m[2].len() <= 16384, "TOO_LARGE", "分项成绩行超过上限。")?;
            // Accept data-only pairs from the student's own three published rows. Never run JS.
            let Ok(row) = serde_json::from_str::<Value>(&format!(
                "{{{}}}",
                m[2].trim().trim_end_matches(',')
            )) else {
                continue;
            };
            let slot = match &m[1] {
                "Weight" => &mut table.weights,
                "MyPoint" => {
                    portal.check(&row)?;
                    require(
                        score_allowed(&row),
                        "SCORE_HIDDEN",
                        "课程没有开放本人分项成绩。",
                    )?;
                    &mut table.my
                }
                _ => &mut table.average,
            };
            require(
                slot.is_null() || *slot == row,
                "AMBIGUOUS",
                "页面同时提供了不同的成绩行。",
            )?;
            *slot = row;
        }
    }
    for item in doc
        .select(&dom::sel("div.model"))
        .filter(|el| visible::shown(*el))
    {
        if item.select(&dom::sel("p")).any(|n| {
            visible::shown(n)
                && matches!(
                    visible::text_of(n).as_str(),
                    "总分" | "我的总分" | "综合成绩"
                )
        }) {
            let selector = dom::sel(".num");
            let mut cells = item.select(&selector).filter(|el| visible::shown(*el));
            if let Some(n) = cells.next()
                && cells.next().is_none()
            {
                let value = number(&json!(visible::text_of(n)));
                require(
                    table.total.is_none() || table.total == value,
                    "AMBIGUOUS",
                    "页面存在不同的总分。",
                )?;
                table.total = value;
            }
        }
    }
    for el in doc.select(&dom::sel("h2")).filter(|el| visible::shown(*el)) {
        let text = visible::text_of(el);
        let Some((key, v)) = text.split_once([':', '：']) else {
            continue;
        };
        if key.chars().count() <= 24
            && v.trim_end().ends_with(['%', '％'])
            && let Some(weight) = percentage(&json!(v))
        {
            table.headers.insert(clean(key.trim(), 24), weight);
        }
    }
    Ok(table)
}

fn score_allowed(raw: &Value) -> bool {
    ["showScore", "allowScore"]
        .iter()
        .all(|key| raw.get(*key).is_none_or(truth))
}
fn table_rows(table: &Table, base: &Value) -> Vec<Value> {
    let mut rows = vec![];
    for &(field, name) in COMPONENTS {
        let weight =
            percentage(&table.weights[field]).or_else(|| percentage(&base["weight"][field]));
        let score = number(&table.my[field]).or_else(|| number(&base["score"][field]));
        let average = number(&table.average[field]);
        if weight.is_none() && score.is_none() && average.is_none() {
            continue;
        }
        rows.push(json!({"name":name,"key":field,"weight_percent":weight,"score":score,"class_average":average}))
    }
    for (name, weight) in &table.headers {
        if !rows.iter().any(|row| row["name"] == *name) {
            rows.push(
                json!({"name":name,"weight_percent":weight,"score":null,"class_average":null}),
            );
        }
    }
    rows
}
fn detail_rows(portal: &Portal<'_, '_>, v: &Value, work: bool) -> Result<Vec<Value>> {
    require(
        score_allowed(v),
        "SCORE_HIDDEN",
        "课程尚未公开这一项成绩明细。",
    )?;
    let items = if work { &v["details"] } else { &v["data"] };
    let items = items.as_array().ok_or_else(unknown)?;
    require(
        items.len() <= 500,
        "TOO_LARGE",
        "本课程成绩明细超过单页上限。",
    )?;
    let mut list = vec![];
    for item in items {
        portal.check(item)?;
        if !item.is_object() || !score_allowed(item) {
            continue;
        }
        if work {
            let title = label(&item["title"]);
            if !title.is_empty() {
                list.push(json!({"name":title,"score":number(&item["score"]),"weight_text":label(&item["weightText"])}))
            }
        } else {
            let name = label(&item["weightName"]);
            if !name.is_empty() {
                list.push(json!({"name":name,"weight_percent":percentage(&item["weightValue"]),
                    "score":number(&item["weightScore"]),"description":plain(&item["weightScoreDesc"],1000)}));
            }
        }
    }
    Ok(list)
}
fn restricted(c: &Course, reason: &str) -> Value {
    let msg = match reason {
        "hidden" => "平台标明本课程未开放综合成绩。可切换至学习记录查看本人进度。",
        "denied" => "成绩模块未授权显示本人成绩。可切换至学习记录查看本人进度。",
        _ => "学习记录页没有可核对的成绩开放标记，暂时无法确认分数。",
    };
    json!({"course":c,"available":false,"score_access":reason,"score":null,"class_average":null,"rank":null,
        "components":[],"standards":[],"work":[],"errors":[],"complete":false,
        "message":msg})
}
impl Client<'_> {
    pub(crate) fn course_insights(&self, course: &str, details: bool) -> Result {
        let portal = Portal::open(self, course)?;
        let c = &portal.course;
        if !portal.enabled("showScore") {
            let reason = match portal.config.get("showScore").map(String::as_str) {
                Some("0" | "false" | "False") => "hidden",
                _ => "unknown",
            };
            return Ok(restricted(c, reason));
        }
        let mut errors = vec![];
        let base = match portal.module("score") {
            Err(e) if e.code == "SCORE_HIDDEN" => return Ok(restricted(c, "denied")),
            result => partial(&mut errors, "score", result)?.unwrap_or_default(),
        };
        portal.check(&base["score"])?;
        if !score_allowed(&base) || !score_allowed(&base["score"]) {
            return Ok(restricted(c, "denied"));
        }
        let mut table = Table::default();
        let mut rank = None;
        let mut standards = vec![];
        let mut work = vec![];
        if let Some((page, doc)) = partial(
            &mut errors,
            "overall",
            portal.html("/overall-score/stu-score", false),
        )? {
            if controls(&doc)?
                .get("showScore")
                .is_some_and(|v| !truth(&json!(v)))
            {
                return Ok(restricted(c, "denied"));
            }
            table = match read_table(&portal, &doc) {
                Err(e) if e.code == "SCORE_HIDDEN" => return Ok(restricted(c, "denied")),
                result => partial(&mut errors, "components", result)?.unwrap_or_default(),
            };
            let referer = page.as_str();
            if let Some(v) = partial(
                &mut errors,
                "rank",
                portal.json("/mobile/study/rank", referer, &portal.params(false), false),
            )? && truth(&v["showRank"])
                && let (Some(n), Some(total)) = (count(&v["rank"]), count(&v["studentCount"]))
                && n > 0
                && n <= total
            {
                rank = Some(json!({"mine":n,"total":total}));
            }
            if details {
                let query = vec![
                    ("courseId", c.id.as_str()),
                    ("classId", &c.class),
                    ("personId", &c.cpi),
                    ("ut", "s"),
                    ("customWeightId", "0"),
                ];
                let rules = portal
                    .json("/overall-score/score/detail", referer, &query, true)
                    .and_then(|v| detail_rows(&portal, &v, false));
                standards = partial(&mut errors, "standards", rules)?.unwrap_or_default();
                let query = vec![
                    ("courseid", c.id.as_str()),
                    ("clazzid", &c.class),
                    ("cpi", &c.cpi),
                    ("ut", "s"),
                ];
                let results = portal
                    .json(
                        "/overall-score/stu-work-score-detail",
                        referer,
                        &query,
                        true,
                    )
                    .and_then(|v| detail_rows(&portal, &v, true));
                work = partial(&mut errors, "work_weights", results)?.unwrap_or_default();
            }
        }
        let components = table_rows(&table, &base);
        let mut totals = vec![];
        for value in [
            number(&base["score"]["score"]),
            number(&table.my["score"]),
            table.total,
        ]
        .into_iter()
        .flatten()
        {
            if !totals.contains(&value) {
                totals.push(value)
            }
        }
        let score = if totals.len() > 1 {
            errors.push(json!({"section":"score","code":"INCONSISTENT","message":"平台两处总分不一致，请稍后刷新。"}));
            None
        } else {
            totals.first().copied()
        };
        let available =
            score.is_some() || !components.is_empty() || !standards.is_empty() || !work.is_empty();
        require(
            available || !errors.is_empty(),
            "STATS_UNAVAILABLE",
            "平台未返回可识别的成绩或权重。",
        )?;
        Ok(
            json!({"course":c,"available":available,"score_access":"open","score":score,"class_average":number(&table.average["score"]),
            "rank":rank,"components":components,"standards":standards,"work":work,"errors":errors,
            "complete":errors.is_empty()&&available,"details":details,"source":"student_statistics"}),
        )
    }
}
