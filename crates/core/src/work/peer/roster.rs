//! The public desktop list and mobile list use different work ID keys. Match the same
//! enrollment and the same work before accepting any student evaluation entry.
use super::*;
use crate::forms::visible::{inside_question, shown, text_of};

pub(super) struct Roster {
    pub rows: Vec<Slot>,
    pub complete: bool,
    pub window: String,
}
pub(super) struct Slot {
    pub key: String,
    pub number: usize,
    pub state: &'static str,
    pub page: Url,
}
impl Roster {
    pub fn display(&self) -> Value {
        json!(
            self.rows
                .iter()
                .map(|s| json!({"review_ref":s.key,"number":s.number,"status":s.state}))
                .collect::<Vec<_>>()
        )
    }
}

fn bound_link(raw: &str, c: &Course, work: &Work, list: bool) -> Result<Url> {
    static FORM_ROUTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^/mooc-ans/work/phone/[a-zA-Z-]*[eE]val[a-zA-Z-]*$").unwrap()
    });
    let link = join(API, raw, false)?;
    let path = link.path();
    let allowed = if list {
        path == "/mooc-ans/work/phone/eval-list"
    } else {
        FORM_ROUTE.is_match(path)
            && ![
                "submit", "delete", "save", "remove", "update", "list", "cancel", "finish",
            ]
            .iter()
            .any(|s| path.to_ascii_lowercase().contains(s))
    };
    require(
        link.host_str() == Some("mooc1-api.chaoxing.com") && allowed,
        "BAD_PEER_LINK",
        "互评链接不属于本次学生评阅页面。",
    )?;
    for (k, want) in [
        ("courseid", &c.id),
        ("classid", &c.class),
        ("clazzid", &c.class),
        ("workid", &work.work_id),
        ("workrelationid", &work.work_id),
        ("cpi", &c.cpi),
    ] {
        require(
            dom::param(&link, k)?.is_none_or(|v| v == *want),
            "TARGET_CHANGED",
            "作业互评链接与当前课程、班级或作业不一致。",
        )?;
    }
    if list {
        require(
            dom::param(&link, "workRelationId")?
                .or(dom::param(&link, "workId")?)
                .is_some()
                && dom::param(&link, "courseId")?.is_some()
                && dom::param(&link, "classId")?
                    .or(dom::param(&link, "clazzId")?)
                    .is_some(),
            "TARGET_CHANGED",
            "不能确认互评入口的课程范围。",
        )?;
    }
    Ok(link)
}

fn mobile_list(client: &Client<'_>, c: &Course, work: &Work) -> Result<Option<Url>> {
    let mut pages = 1;
    let mut links = BTreeSet::new();
    for index in 1..=20 {
        if index > pages {
            break;
        }
        if index > 1 {
            client.pause(120);
        }
        let data = client
            .http
            .get(format!("{API}/mooc-ans/work/task-list"))
            .query(&[
                ("courseId", &c.id),
                ("classId", &c.class),
                ("cpi", &c.cpi),
                ("pageNum", &index.to_string()),
            ])
            .single()
            .send()?;
        require(
            data.status == 200,
            "NO_PEER_REVIEW",
            "互评任务入口发生跳转。",
        )?;
        let doc = Html::parse_document(data.text()?);
        if let Some(p) = doc.select(&sel("input#totalPage")).next() {
            let n = attr(p, "value").parse::<usize>().map_err(|_| unknown())?;
            require(
                (1..=20).contains(&n) && (index == 1 || pages == n),
                "PAGE_LIMIT",
                "互评列表分页不完整。",
            )?;
            pages = n;
        }
        for item in doc
            .select(&sel("li[data]"))
            .filter(|n| shown(*n) && !inside_question(*n))
        {
            let raw = attr(item, "data");
            let Ok(url) = join(API, raw, false) else {
                continue;
            };
            if !url.path().ends_with("/eval-list") {
                continue;
            }
            if dom::param(&url, "workRelationId")?
                .or(dom::param(&url, "workId")?)
                .as_deref()
                != Some(&work.work_id)
            {
                continue;
            }
            let link = bound_link(raw, c, work, true)?;
            require(links.insert(link), "AMBIGUOUS", "互评列表出现重复入口。")?;
        }
    }
    require(links.len() <= 1, "AMBIGUOUS", "同一作业有多个互评入口。")?;
    Ok(links.pop_first())
}
fn parse(client: &Client<'_>, c: &Course, work: &Work, raw: &str) -> Result<Roster> {
    static GO: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*goEval\(\s*this\s*\)\s*;?\s*$").unwrap());
    let doc = Html::parse_document(raw);
    let mut rows = vec![];
    let mut keys = BTreeSet::new();
    let mut complete = true;
    for a in doc
        .select(&sel("a[data][onclick]"))
        .filter(|e| shown(*e) && !inside_question(*e))
    {
        if !GO.is_match(attr(a, "onclick")) {
            continue;
        }
        let page = bound_link(attr(a, "data"), c, work, false)?;
        let answer = dom::param(&page, "workAnswerId")?.unwrap_or_default();
        let evaluation = dom::param(&page, "evaluationId")?.unwrap_or_default();
        let index = dom::param(&page, "index")?.unwrap_or_default();
        if ![&answer, &evaluation, &index]
            .iter()
            .all(|s| s.is_empty() || is_id(s))
            || answer.is_empty() && evaluation.is_empty()
        {
            complete = false;
            continue;
        }
        let key = fingerprint(&(
            &client.scope,
            &c.key,
            &work.work_id,
            &answer,
            &evaluation,
            if answer.is_empty() {
                index.as_str()
            } else {
                ""
            },
        ))?;
        require(
            keys.insert(key.clone()),
            "AMBIGUOUS",
            "互评答卷编号不唯一。",
        )?;
        let visible = text_of(a);
        let state = if ["已评", "已批阅", "已互评", "已完成", "查看批阅", "查看评价"]
            .iter()
            .any(|s| visible.contains(s))
        {
            "已评"
        } else if [
            "去评",
            "互评",
            "待评",
            "评分",
            "批阅",
            "去批",
            "待批",
            "立即评价",
        ]
        .iter()
        .any(|s| visible.contains(s))
        {
            "待评"
        } else {
            "待核实"
        };
        rows.push(Slot {
            key,
            number: rows.len() + 1,
            state,
            page,
        });
        require(rows.len() <= 100, "TOO_LARGE", "互评答卷超过本次读取上限。")?;
    }
    if rows.is_empty()
        && !["暂无互评", "暂无待批阅", "暂无需要互评", "未分配互评"]
            .iter()
            .any(|m| raw.contains(m))
    {
        complete = false;
    }
    Ok(Roster {
        rows,
        complete,
        window: links::window(raw)?,
    })
}

pub(super) fn load(client: &Client<'_>, c: &Course, work: &Work) -> Result<Roster> {
    let Some(link) = mobile_list(client, c, work)? else {
        return Ok(Roster {
            rows: vec![],
            complete: false,
            window: String::new(),
        });
    };
    let page = client.http.get(link.as_str()).single().send()?;
    require(page.status == 200, "NO_PEER_REVIEW", "互评名单页发生跳转。")?;
    parse(client, c, work, page.text()?)
}
