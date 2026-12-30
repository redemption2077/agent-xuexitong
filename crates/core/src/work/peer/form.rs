//! Bind to the assigned form. Only the response body and grading instructions selected by
//! the platform are returned. Student names, photos, private IDs and file URLs are not included.
use super::*;
use crate::forms::visible::{inside_question, shown, text_of};
use scraper::ElementRef;

fn private_text(value: &str) -> String {
    static ID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:姓名|学号|姓名拼音|手机号|联系电话|邮箱|puid|uid|cookie|token|学籍号)\s*[:：=]\s*\S+|\b\d{8,}\b|[\w.+-]+@[\w.-]+\.[A-Za-z]{2,}|(?:https?:)?//\S+").unwrap()
    });
    ID.replace_all(&clean(value, 16000), "[已隐藏]")
        .into_owned()
}
fn content(block: ElementRef<'_>, selector: &'static str) -> String {
    block
        .select(&sel(selector))
        .filter(|v| shown(*v))
        .map(|el| private_text(&text_of(el)))
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
fn key(n: ElementRef<'_>) -> &str {
    n.attr("name")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| attr(n, "id"))
}
fn scope(raw: &Html, c: &Course, work: &Work, slot: &Slot, uid: &str) -> Result<Fields> {
    let mut fields = Fields::new();
    for n in raw.select(&sel("input[id],input[name]")) {
        let field = key(n);
        if !matches!(
            field,
            "courseId"
                | "classId"
                | "clazzId"
                | "workAnswerId"
                | "evaluationId"
                | "index"
                | "recordId"
                | "workId"
                | "workRelationId"
                | "reviewerPuid"
                | "currentPuid"
        ) {
            continue;
        }
        if inside_question(n) && field != "recordId" {
            continue;
        }
        let val = attr(n, "value");
        require(
            fields.insert(field.to_owned(), val.to_owned()).is_none(),
            "AMBIGUOUS",
            "评阅表单存在重复标识。",
        )?;
    }
    for k in [
        "courseId",
        "classId",
        "workAnswerId",
        "evaluationId",
        "index",
    ] {
        let value = fields.get(k).ok_or_else(unknown)?;
        require(
            is_id(value)
                && (k == "index" || value != "0")
                && dom::param(&slot.page, k)?.is_none_or(|x| x == *value),
            "TARGET_CHANGED",
            "互评答卷与分配记录不一致。",
        )?;
    }
    for (k, v) in [
        ("courseId", c.id.as_str()),
        ("classId", &c.class),
        ("clazzId", &c.class),
        ("workId", &work.work_id),
        ("workRelationId", &work.work_id),
        ("currentPuid", uid),
        ("reviewerPuid", uid),
    ] {
        require(
            fields.get(k).is_none_or(|actual| actual == v),
            "TARGET_CHANGED",
            "互评的课程、班级或评阅人已变化。",
        )?;
    }
    fields.retain(|k, _| {
        matches!(
            k.as_str(),
            "courseId" | "classId" | "workAnswerId" | "evaluationId" | "index" | "recordId"
        )
    });
    Ok(fields)
}
fn numeric(raw: &str) -> Option<f64> {
    let value = raw
        .trim()
        .trim_end_matches('分')
        .trim()
        .parse::<f64>()
        .ok()?;
    (value.is_finite() && (0.0..=10000.0).contains(&value)).then_some(value)
}
fn limit(score: ElementRef<'_>, container: ElementRef<'_>) -> Option<f64> {
    static FULL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:本题满分|满分|本题|总分)\s*[:：]?\s*(\d+(?:\.\d+)?)\s*分").unwrap()
    });
    let direct = ["max", "data-max", "data-max-score", "maxscore", "fullscore"]
        .into_iter()
        .filter_map(|k| score.attr(k))
        .find_map(numeric);
    let label = content(
        container,
        ".maxScore,.fullScore,.questionScore,.scoreMax,.score-tip,.mark_name .colorShallow",
    );
    direct
        .or_else(|| numeric(&label))
        .or_else(|| FULL.captures(&label).and_then(|m| numeric(&m[1])))
        .filter(|s| *s > 0.0)
}
fn ancestor(node: ElementRef<'_>) -> Option<ElementRef<'_>> {
    node.ancestors().filter_map(ElementRef::wrap).find(|n| {
        crate::forms::visible::is_question(*n)
            || n.value()
                .classes()
                .any(|k| matches!(k, "evalItem" | "markItem" | "rating-item" | "score-item"))
    })
}
fn answered_text(container: ElementRef<'_>) -> String {
    content(
        container,
        ".stuAnswerContent,.Py_answer,.stuAnswer,.answerCon,.Briefanswer,.studentAnswer,.mark_answer .answer-content",
    )
}
fn control_value(node: ElementRef<'_>) -> String {
    match node.value().name() {
        "textarea" => node.text().collect::<String>(),
        "input" => attr(node, "value").to_owned(),
        _ => text_of(node),
    }
}

pub(super) fn parse(
    client: &Client<'_>,
    c: &Course,
    work: &Work,
    slot: Slot,
    body: &str,
) -> Result<Sheet> {
    let doc = Html::parse_document(body);
    let fields = scope(&doc, c, work, &slot, &client.who.uid)?;
    let ids = fields
        .get("recordId")
        .ok_or_else(unknown)?
        .trim_end_matches(',')
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    require(
        (1..=40).contains(&ids.len())
            && ids.iter().all(|id| is_id(id) && id != "0")
            && ids.iter().collect::<BTreeSet<_>>().len() == ids.len(),
        "AMBIGUOUS",
        "评分记录不唯一。",
    )?;
    let roots = doc
        .select(&sel("form"))
        .filter(|f| {
            f.select(&sel("input[id='recordId'],input[name='recordId']"))
                .next()
                .is_some()
        })
        .collect::<Vec<_>>();
    require(roots.len() <= 1, "AMBIGUOUS", "该答卷的评阅表单不唯一。")?;
    let root = roots.first().copied().unwrap_or_else(|| doc.root_element());
    let page = text_of(doc.root_element());
    require(
        ![
            "请先登录",
            "人脸识别",
            "请完成安全验证",
            "请输入验证码",
            "无访问权限",
            "没有此页面访问权限",
        ]
        .iter()
        .any(|s| page.contains(s)),
        "VERIFICATION",
        "当前互评需本人在官方页面核验。",
    )?;
    let done = slot.state == "已评"
        || root
            .select(&sel(".eval-status,.evaluation-status,.markStatus"))
            .filter(|e| shown(*e))
            .any(|e| matches!(text_of(e).as_str(), "已批阅" | "已互评" | "已评" | "已评分"));
    let mut writable = !done
        && matches!(work.status.as_str(), "待互评" | "待互評")
        && slot.state == "待评"
        && ![
            "不在互评时间内",
            "互评已截止",
            "互评已结束",
            "尚未开始互评",
            "未到互评时间",
            "无批阅权限",
            "已提交评价",
        ]
        .iter()
        .any(|s| page.contains(s));
    let declared = root.attr("action").filter(|s| !s.is_empty());
    if let Some(action) = declared {
        let action = join(slot.page.as_str(), action, false)?;
        require(
            action.as_str() == SUBMIT,
            "BAD_FORM",
            "页面指定的评阅入口不一致。",
        )?;
    }
    if ids.len() > 1 {
        // A multi-part evaluation may be sent only if the real form explicitly names every
        // field and endpoint. Do not extrapolate a multi-score API from a single-score example.
        writable &= declared.is_some() && attr(root, "method").eq_ignore_ascii_case("post");
    }
    let controls = root
        .select(&sel("input,textarea,[contenteditable=true]"))
        .collect::<Vec<_>>();
    let mut criteria = vec![];
    let mut seen = vec![];
    let mut raw_identities = vec![];
    for (i, rid) in ids.iter().enumerate() {
        let score_key = format!("score{rid}");
        let comment_key = format!("comment{rid}");
        let mut scores = controls.iter().copied().filter(|n| key(*n) == score_key);
        let mut comments = controls.iter().copied().filter(|n| key(*n) == comment_key);
        let sc = scores
            .next()
            .ok_or_else(|| err("NO_CRITERION", "没有找到分配给本人的评分项。"))?;
        let note = comments.next();
        require(
            scores.next().is_none() && comments.next().is_none(),
            "AMBIGUOUS",
            "评分或评语控件有冲突。",
        )?;
        let block = ancestor(sc)
            .or_else(|| (ids.len() == 1).then_some(root))
            .ok_or_else(unknown)?;
        require(
            !seen.contains(&block.id()),
            "AMBIGUOUS",
            "无法区分多道评阅题目。",
        )?;
        seen.push(block.id());
        let maximum = limit(sc, block);
        let minimum = sc.attr("min").and_then(numeric).unwrap_or(0.);
        let step = sc
            .attr("step")
            .and_then(numeric)
            .filter(|v| *v > 0.)
            .unwrap_or(1.);
        let score = control_value(sc);
        let comment = note.map(control_value).unwrap_or_default();
        let marked = numeric(&score);
        let hint = content(
            block,
            ".mark_name,.eval-title,.question-title,.Zy_TItle,.criterion",
        );
        let answer = answered_text(block);
        let rubric = content(
            block,
            ".score-standard,.scoringRules,.mark_standard,.scoreStandard,.evaluation-standard,.rating-instruction",
        );
        let media=block.select(&sel(".stuAnswerContent img,.Py_answer img,.stuAnswer img,.answerCon img,.studentAnswer img,.mark_answer audio,.mark_answer video,.mark_answer iframe,.mark_answer a[download]")).any(shown);
        let comment_required = note
            .is_some_and(|v| v.attr("required").is_some() || attr(v, "aria-required") == "true");
        let comment_limit = note
            .and_then(|v| v.attr("maxlength"))
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(2000)
            .min(2000);
        let available = |n: ElementRef<'_>| {
            n.attr("disabled").is_none()
                && n.attr("readonly").is_none()
                && attr(n, "type") != "hidden"
                && (shown(n)
                    || n.value().name() == "textarea"
                        && n.attr("hidden").is_none()
                        && n.attr("aria-hidden") != Some("true")
                        && n.attr("style").is_none()
                        && n.parent().and_then(ElementRef::wrap).is_some_and(shown))
        };
        writable &= maximum.is_some_and(|max| max >= minimum)
            && available(sc)
            && note.is_none_or(available)
            && score.trim().is_empty()
            && comment.trim().is_empty()
            && !hint.is_empty()
            && !answer.is_empty()
            && !media;
        if ids.len() > 1 {
            writable &= sc.attr("name") == Some(score_key.as_str())
                && note.is_some_and(|e| e.attr("name") == Some(comment_key.as_str()));
        }
        require(
            answer.len() <= 24000 && hint.len() <= 12000 && rubric.len() <= 12000,
            "TOO_LARGE",
            "答卷过长，请在原页面完整核对。",
        )?;
        raw_identities.push(digest(block.inner_html()));
        criteria.push(json!({"number":i+1,"question":hint,"work":answer,"rubric":rubric,"has_media":media,
            "minimum":minimum,"maximum":maximum,"step":step,"can_comment":note.is_some(),"comment_required":comment_required,
            "comment_limit":comment_limit,"my_score":if done{marked}else{None},"my_comment":if done{private_text(&dom::plain(&comment))}else{String::new()}}));
    }
    let submit = root
        .select(&sel(
            "button,input[type=submit],input[type=button],a,[role=button]",
        ))
        .filter(|e| shown(*e) && e.attr("disabled").is_none())
        .filter(|e| {
            matches!(
                control_value(*e).trim(),
                "提交" | "提交评价" | "提交互评" | "提交批阅" | "提交评分"
            )
        })
        .collect::<Vec<_>>();
    writable &= submit.len() == 1 && submit[0].attr("formaction").is_none();
    let mark = if done { "已评" } else { slot.state };
    let label = format!("答卷 {}", slot.number);
    let mut display = json!({"course":c.key,"work_id":work.work_id,"title":work.title,"review_ref":slot.key,
        "number":slot.number,"label":label,"status":mark,"criteria":criteria,"writable":writable});
    display["revision"] = json!(fingerprint(&(
        &client.scope,
        &fields,
        &display,
        &raw_identities
    ))?);
    Ok(Sheet {
        display,
        slot,
        fields,
        ids,
    })
}
