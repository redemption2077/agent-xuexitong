//! A personal histogram computed locally from published scores. No class roster requests.
use super::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Category {
    #[default]
    All,
    Work,
    Quiz,
    Exam,
}

fn grades(row: &Value, kind: Category) -> Option<(f64, f64)> {
    if ["showScore", "allowScore"]
        .iter()
        .any(|key| row.get(*key).is_some_and(|s| !truth(s)))
    {
        return None;
    }
    let status = label(&row["statusStr"]);
    if !matches!(
        status.as_str(),
        "已批改" | "已批阅" | "已评阅" | "已完成" | "已交卷" | "已评分" | "已批"
    ) {
        return None;
    }
    let score = match kind {
        Category::Work => number(&row["selfScore"]),
        Category::Quiz if !row["scoreStr"].is_null() => number(&row["scoreStr"]),
        Category::Quiz => number(&row["actualScore"]),
        Category::Exam if !row["getScore"].is_null() => number(&row["getScore"]),
        Category::Exam => number(&row["examScore"]),
        Category::All => None,
    }?;
    let total = number(if kind == Category::Quiz {
        &row["fullScore"]
    } else {
        &row["totalScore"]
    })?;
    (total > 0.0).then_some((score, total))
}
impl Portal<'_, '_> {
    fn distribution_page(&self, kind: Category, n: usize) -> Result<(Vec<Value>, usize)> {
        let page = n.to_string();
        let (path, referer) = match kind {
            Category::Work => ("/work-stastics/stu-works", "/work-stastics/stu-index"),
            Category::Quiz => ("/chapter-exam/s/tests/data", "/chapter-exam/s/index"),
            Category::Exam => ("/exam-stastics/stu-exams", "/exam-stastics/stu-index"),
            Category::All => return Err(bad()),
        };
        let mut params = self.params(false);
        if kind != Category::Quiz {
            params.retain(|(key, _)| *key != "pEnc");
        }
        let mut parent = Url::parse(&format!("{API}{referer}")).map_err(|_| bad())?;
        parent.query_pairs_mut().extend_pairs(&params);
        if kind == Category::Quiz {
            params.push(("status", "0"))
        } else {
            params.push(("personId", &self.course.cpi))
        }
        params.extend([("pageSize", "16"), ("page", page.as_str())]);
        let mut raw = self.json(path, parent.as_str(), &params, false)?;
        require(
            [&raw, &raw["data"]].iter().all(|item| {
                item.get("showScore").is_none_or(truth) && item.get("allowScore").is_none_or(truth)
            }),
            "SCORE_HIDDEN",
            "本模块成绩未开放。",
        )?;
        let (data, pages) = if kind == Category::Quiz {
            (
                raw["data"]["results"].take(),
                count(&raw["data"]["pageInfo"]["totalPage"]),
            )
        } else {
            (raw["data"].take(), count(&raw["totalPage"]))
        };
        let pages = pages.ok_or_else(unknown)? as usize;
        let Value::Array(rows) = data else {
            return Err(unknown());
        };
        require(
            rows.len() <= 100
                && pages <= 1000
                && n <= pages.max(1)
                && (pages > 0 || rows.is_empty())
                && (pages <= 1 || !rows.is_empty()),
            "INCOMPLETE",
            "成绩列表页数或总量发生变化。",
        )?;
        Ok((rows, pages))
    }
    fn graded_items(
        &self,
        kind: Category,
        start: usize,
    ) -> Result<(Vec<Value>, usize, Option<usize>)> {
        let mut page = start;
        let mut end = None;
        let mut seen = BTreeSet::new();
        let mut items = vec![];
        let mut excluded = 0;
        loop {
            let (rows, pages) = self.distribution_page(kind, page)?;
            require(
                end.is_none_or(|n| n == pages),
                "INCOMPLETE",
                "成绩列表页数发生变化。",
            )?;
            end = Some(pages);
            for row in rows {
                self.check(&row)?;
                let id = match kind {
                    Category::Quiz if row.get("workId").is_none() => continue,
                    Category::Quiz => first(&row, &["workAnswerId", "workId"]),
                    Category::Work => first(&row, &["wrId", "workId"]),
                    _ => first(&row, &["wrId", "examId"]),
                };
                require(
                    is_id(&id) && seen.insert(id),
                    "AMBIGUOUS",
                    "成绩记录编号缺失或重复。",
                )?;
                let Some((points, total)) = grades(&row, kind) else {
                    excluded += 1;
                    continue;
                };
                let percent = points * 100.0 / total;
                // Bin by raw values before rounding the displayed percentage.
                let band = [60., 70., 80., 90.]
                    .iter()
                    .take_while(|cut| points * 100.0 >= total * **cut)
                    .count();
                items.push(
                    json!({"category":kind,"title":label(&row["title"]),"score":points,
                    "maximum":total,"percent":percent,"band":band,
                    "status":label(&row["statusStr"])}),
                );
            }
            if page >= pages {
                return Ok((items, excluded, None));
            }
            page += 1;
            if page >= start + 8 {
                return Ok((items, excluded, Some(page)));
            }
        }
    }
}
impl Client<'_> {
    pub(crate) fn score_distribution(
        &self,
        course: &str,
        category: Category,
        start: usize,
    ) -> Result {
        require(
            (1..=1000).contains(&start) && (start == 1 || category != Category::All),
            "BAD_PAGE",
            "续查时请指定成绩类别和起始页。",
        )?;
        let portal = Portal::open(self, course)?;
        require(
            portal.enabled("showScore"),
            "SCORE_HIDDEN",
            "当前课程未明确开放本人综合成绩，未读取分数明细。",
        )?;
        let mut items = vec![];
        let mut missing = 0;
        let mut next = vec![];
        let mut errors = vec![];
        let mut known = false;
        for (kind, key) in [
            (Category::Work, "work"),
            (Category::Quiz, "quiz"),
            (Category::Exam, "exam"),
        ] {
            if category != Category::All && category != kind {
                continue;
            }
            if let Some((mut rows, skip, page)) =
                partial(&mut errors, key, portal.graded_items(kind, start))?
            {
                known = true;
                if let Some(n) = page {
                    next.push(json!({"category":kind,"page":n}))
                }
                missing += skip;
                items.append(&mut rows);
            }
        }
        require(
            known,
            "STATS_UNAVAILABLE",
            "未能核对个人成绩记录，不能推断为没有成绩。",
        )?;
        let names = [
            "低于 60%",
            "60% 至不足 70%",
            "70% 至不足 80%",
            "80% 至不足 90%",
            "90% 及以上",
        ];
        let buckets=names.iter().enumerate().map(|(i,name)|json!({"label":name,"count":items.iter().filter(|v|v["band"]==i).count()})).collect::<Vec<_>>();
        Ok(
            json!({"course":portal.course,"source":"local_personal_scores","category":category,"page":start,
            "buckets":buckets,"included":items.len(),"excluded":missing,"items":items,"next":next,
            "complete":start==1&&next.is_empty()&&errors.is_empty(),"errors":errors,
            "message":"按本人各项已公布得分与满分之比在本地分组。课程权重和班级成绩不参与计算。"}),
        )
    }
}
