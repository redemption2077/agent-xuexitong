use super::*;

fn bounded_int(value: &Value) -> Result<i64> {
    let n = string(value);
    require(
        n.bytes().all(|ch| ch.is_ascii_digit()),
        "BAD_LIMIT",
        "选项数量限制格式无效。",
    )?;
    int(value).ok_or_else(|| err("BAD_LIMIT", "选项数量限制格式无效。"))
}
fn limits(q: &Value, n: i64) -> Result<(i64, i64)> {
    let map = &q["answerLimitMap"];
    let mut range = (1, n);
    for (lo, hi, complete) in [
        (&q["minSelect"], &q["maxSelect"], false),
        (&map["min"], &map["max"], !map.is_null()),
    ] {
        if complete || !lo.is_null() || !hi.is_null() {
            let min = if lo.is_null() && !complete {
                1
            } else {
                bounded_int(lo)?.max(1)
            };
            let max = if hi.is_null() && !complete {
                n
            } else {
                bounded_int(hi)?
            };
            require(
                min <= max && max <= n,
                "BAD_LIMIT",
                "选择数量限制与选项不一致。",
            )?;
            range = (range.0.max(min), range.1.min(max));
            require(range.0 <= range.1, "BAD_LIMIT", "多选题限制互相冲突。")?;
        }
    }
    Ok(range)
}

fn flag(v: &Value) -> Result<Option<bool>> {
    match v {
        Value::Null => Ok(None),
        Value::Bool(b) => Ok(Some(*b)),
        _ => match int(v) {
            Some(0) => Ok(Some(false)),
            Some(1) => Ok(Some(true)),
            _ => Err(err("UNKNOWN_WIDGET", "无法核对题目是否必答。")),
        },
    }
}

// A scale is still a single choice. Preserve each real option name, including
// non-numeric names. Never manufacture intermediate points or reverse labels.
fn scale(title: &str, options: &[Value]) -> bool {
    if !(3..=11).contains(&options.len())
        || ![
            "满意", "程度", "认同", "评价", "打分", "评分", "掌握", "熟悉",
        ]
        .iter()
        .any(|word| title.contains(word))
    {
        return false;
    }
    let labels = options
        .iter()
        .map(|o| string(&o["content"]))
        .collect::<Vec<_>>();
    let sequence = labels
        .iter()
        .map(|s| s.trim_end_matches('分').trim().parse::<i32>())
        .collect::<std::result::Result<Vec<_>, _>>();
    if let Ok(values) = sequence {
        return values.windows(2).all(|w| w[0].checked_add(1) == Some(w[1]));
    }
    [
        ["非常不满意", "不满意", "一般", "满意", "非常满意"],
        ["非常不同意", "不同意", "一般", "同意", "非常同意"],
        ["完全不理解", "不太理解", "一般", "基本理解", "完全理解"],
    ]
    .iter()
    .any(|set| labels.iter().eq(set.iter()) || labels.iter().rev().eq(set.iter()))
}

/// Separate the learner-visible definition from the minimal identifiers needed to submit.
pub(super) fn parse(
    q: &Value,
    kind: &str,
    assets: &mut Vec<Resource>,
    records: &mut mine::Records,
    uid: &str,
) -> Result<(Value, Value)> {
    let qid = string(&q["id"]);
    id(&qid)?;
    let ty = if q["type"].is_null() && kind == "poll" {
        0
    } else {
        int(&q["type"]).ok_or_else(unknown)?
    };
    let name = match ty {
        0 => "single",
        1 => "multiple",
        2 => "blanks",
        16 if kind == "poll" => "vote",
        3 | 16 => "judgement",
        4 => "text",
        6 if matches!(kind, "survey" | "form") => "text",
        _ => "unsupported",
    };
    let mut wire = json!({"id":q["id"],"type":q["type"]});
    for field in [
        "courseId",
        "classId",
        "testPaperId",
        "sequence",
        "nodeId",
        "pageNum",
        "classThemeId",
        "moduleType",
    ] {
        if kind == "class_quiz" && !q[field].is_null() && q[field] != "" {
            let value = string(&q[field]);
            require(is_id(&value), "UNKNOWN_WIDGET", "答题字段格式异常。")?;
            wire[field] = q[field].clone();
        }
    }

    let stem = media::fragment(q, assets)?;
    let mut supported = name != "unsupported"
        && (!stem.text.is_empty() || !stem.images.is_empty() || kind == "poll")
        && (kind != "poll" || matches!(ty, 0 | 16))
        && q.get("hasAnswerPermission").is_none_or(truth)
        && (kind != "survey" || (q["pageNum"].is_null() || int(&q["pageNum"]) == Some(0)))
        && ["jsonConfig", "config"]
            .iter()
            .all(|k| mine::empty(&q[k]) || q[k] == "{}");
    let mut missing = stem.missing;
    let mut options = vec![];
    let mut blanks = vec![];
    let mut must = flag(&q["ismust"])?;
    let mut range = (1, 1);
    if ty == 2 {
        let mut defs = array(&q["answer"])?;
        let template = array(&q["personAnswer"]["blankAnswer"])?;
        if defs.is_empty() {
            defs.clone_from(&template);
        }
        require(
            defs.len() <= 100 && (template.is_empty() || template.len() == defs.len()),
            "UNKNOWN_WIDGET",
            "填空题空位数量不一致。",
        )?;
        for (index, def) in defs.iter().enumerate() {
            let from_answer = string(&def["name"]);
            let from_template = template
                .get(index)
                .map_or_else(String::new, |item| string(&item["name"]));
            require(
                from_answer.is_empty() || from_template.is_empty() || from_answer == from_template,
                "UNKNOWN_WIDGET",
                "填空题空位顺序有误。",
            )?;
            let key = [from_answer, from_template]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or_else(|| (index + 1).to_string());
            require(
                key.len() <= 40
                    && key
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-')),
                "UNKNOWN_WIDGET",
                "无法核对填空题空位。",
            )?;
            blanks.push(key);
        }
        supported &=
            !blanks.is_empty() && blanks.iter().collect::<BTreeSet<_>>().len() == blanks.len();
        wire["blank_names"] = json!(blanks);
    } else if matches!(ty, 0 | 1 | 3 | 16) {
        let mut answers = array(&q["answer"])?;
        let mut backup = vec![];
        for entry in array(&q["options"])? {
            if entry
                .as_object()
                .is_some_and(|m| m.len() == 1 && m.contains_key("ismust"))
            {
                let flag = flag(&entry["ismust"])?;
                require(
                    must.is_none() || flag == must,
                    "UNKNOWN_WIDGET",
                    "题目必答标记不一致。",
                )?;
                must = flag;
            } else {
                backup.push(entry)
            }
        }
        if answers.is_empty() {
            answers = backup;
        } else if !backup.is_empty() {
            require(
                answers.len() == backup.len()
                    && answers
                        .iter()
                        .zip(&backup)
                        .all(|(a, b)| a["name"] == b["name"] && a["content"] == b["content"]),
                "AMBIGUOUS",
                "题目选项来源不一致。",
            )?;
        }
        require(
            answers.len() <= 100,
            "TOO_LARGE",
            "选项过多，请在官方页面查看。",
        )?;
        let mut names = BTreeSet::new();
        for opt in &answers {
            let value = string(&opt["name"]);
            require(
                !mine::blank(&value)
                    && value.len() <= 40
                    && value == clean(&value, 40)
                    && !value.contains(['<', '>', '\n', '\t'])
                    && names.insert(value.clone()),
                "AMBIGUOUS",
                "选项标识不完整或重复。",
            )?;
            let body = media::fragment(opt, assets)?;
            missing |= body.missing;
            supported &= !body.text.is_empty() || !body.images.is_empty();
            options.push(json!({"value":value,"content":body.text,"images":body.images}));
        }
        supported &= !options.is_empty();
        if ty == 1 {
            if kind == "class_quiz" {
                supported &= names.iter().all(|k| k.chars().count() == 1);
            }
            range = limits(q, options.len() as i64)?;
        }
    }
    let mine = records.read(q, ty, &options, &blanks, uid)?;
    let slots = (1..=blanks.len())
        .map(|i| i.to_string())
        .collect::<Vec<_>>();
    let required = !matches!(kind, "survey" | "form") || must.unwrap_or(true);
    let page = if matches!(kind, "survey" | "form") {
        int(&q["pageNum"]).unwrap_or(0)
    } else {
        0
    };
    let is_scale = matches!(kind, "survey" | "form") && ty == 0 && scale(&stem.text, &options);
    let mut question = json!({
        "id":qid,"type":ty,"kind":name,"title":stem.text,"images":stem.images,
        "unrendered_media":missing, "required":required, "options":options, "blanks":slots,
        "min_choices":range.0, "max_choices":range.1, "supported":supported && !missing, "my_answer":null,
        "page":page,"scale":is_scale
    });
    if let Some(mut values) = mine {
        if check_values(&question, &mut values).is_err() {
            // A partial answer is useful to display, but cannot establish a submission.
            records.unknown = true;
            if matches!(ty, 0 | 1 | 3 | 16) {
                return Ok((question, wire));
            }
        }
        question["my_answer"] = json!(values);
    }
    Ok((question, wire))
}
