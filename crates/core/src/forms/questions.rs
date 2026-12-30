//! Keep the visible order separate from the platform's option values. A compound control
//! exposes one question per child, but the submit form contains a single parent record.
use super::visible::{inside_question, report, shown, text_of};
use super::*;

fn infer_type(node: ElementRef<'_>) -> i32 {
    let name = node
        .attr("typename")
        .map(str::to_owned)
        .or_else(|| {
            node.select(&sel(".colorShallow,.read_type,.questionType"))
                .next()
                .map(text_of)
        })
        .unwrap_or_default();
    for (label, n) in [
        ("单选", 0),
        ("多选", 1),
        ("填空", 2),
        ("判断", 3),
        ("简答", 4),
        ("名词解释", 5),
        ("论述", 6),
        ("计算", 7),
        ("连线", 11),
        ("阅读理解", 15),
        ("听力", 19),
        ("材料", 19),
        ("作文", 26),
    ] {
        if name.contains(label) {
            return n;
        }
    }
    -1
}
fn first_shown(root: ElementRef<'_>, selector: &'static str) -> String {
    root.select(&sel(selector))
        .filter(|e| shown(*e))
        .map(text_of)
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}
fn old_text(raw: &str) -> String {
    static BR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>|</p>\s*<p[^>]*>").unwrap());
    let value = BR.replace_all(raw, "\n");
    value
        .split('\n')
        .map(|line| {
            Html::parse_fragment(line)
                .root_element()
                .text()
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}
fn editable_html(raw: &str) -> Option<String> {
    let doc = Html::parse_fragment(raw);
    if doc
        .select(&sel(
            "img,iframe,video,audio,a,object,embed,script,style,template,noscript,svg,table,math,canvas",
        ))
        .next()
        .is_some()
    {
        return None;
    }
    Some(old_text(raw))
}
fn top_id(node: ElementRef<'_>, issues: &mut Vec<String>) -> String {
    let attr_id = attr(node, "id").trim_start_matches("question");
    let data = if node.value().classes().any(|s| s == "TiMu") {
        ""
    } else {
        attr(node, "data")
    };
    let mut ids = BTreeSet::new();
    for id in [attr_id, data] {
        if is_id(id) {
            ids.insert(id);
        }
    }
    for tag in node.select(&sel("input[id^='answertype'],input[name^='answertype']")) {
        for field in [attr(tag, "name"), attr(tag, "id")] {
            if let Some(id) = field.strip_prefix("answertype").filter(|s| is_id(s)) {
                ids.insert(id);
            }
        }
    }
    if ids.len() > 1 {
        issues.push("题块与控件编号不一致。".into());
    }
    ids.into_iter().next().unwrap_or_default().to_string()
}
fn option_nodes(node: ElementRef<'_>) -> Vec<ElementRef<'_>> {
    for spec in [
        ".answerBg,.hoverDiv",
        ".qtDetail li,li[qid],.TiMu li,.readCompreHensionItem li",
        "[role='radio'],[role='checkbox']",
        ".option-content,.optionContent,.answer_p",
    ] {
        let choices = node
            .select(&sel(spec))
            .filter(|el| shown(*el))
            .collect::<Vec<_>>();
        if !choices.is_empty() {
            return choices;
        }
    }
    vec![]
}
fn raw_choice(el: ElementRef<'_>) -> String {
    el.select(&sel("span.num_option[data],span.num_option_dx[data],label span[data],span[name^='answer'][data],input[type='radio'][value],input[type='checkbox'][value]"))
        .next().and_then(|e|e.attr("data").or_else(||e.attr("value"))).unwrap_or_default().to_owned()
}
fn blank_count(node: ElementRef<'_>, qid: &str, fields: &Fields, child: Option<&Child>) -> usize {
    if let Some(c) = child {
        let count = format!("blankNum{}{}", c.parent, c.item);
        return node
            .select(&sel("input[id^=blankNum]"))
            .find(|n| attr(*n, "id") == count)
            .and_then(|e| attr(e, "value").parse().ok())
            .unwrap_or_else(|| node.select(&sel("textarea[id^='answerEditor']")).count());
    }
    fields
        .get(&format!("tiankongsize{qid}"))
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| node.select(&sel("textarea[id^='answerEditor']")).count())
}
fn draft_answer(q: &mut Question, fields: &Fields, block: ElementRef<'_>) -> Option<Answer> {
    if let Some(c) = &q.child {
        let raw = fields.get(&format!("answer{}", c.parent))?;
        if raw.trim().is_empty() || raw == "[]" {
            return Some(Answer::Text(String::new()));
        }
        let data: Value = serde_json::from_str(raw).ok()?;
        let item = &data[0][&c.item];
        if item.is_null() {
            return Some(Answer::Text(String::new()));
        }
        if int(&item["type"]) != Some(q.ty as i64) {
            return None;
        }
        if q.ty == 2 {
            let values = item["answer"].as_array()?;
            if values.len() != q.blanks {
                return None;
            }
            let parts = values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    if string(&v["name"]) != (i + 1).to_string() {
                        return None;
                    }
                    editable_html(v["content"].as_str()?)
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(Answer::Parts(parts));
        }
        return decode(q, &string(&item["answer"]));
    }
    let id = &q.id;
    if q.ty == 2 {
        let parts = (1..=q.blanks)
            .map(|i| {
                let name = format!("answerEditor{id}{i}");
                editable_html(fields.get(&name).map_or("", String::as_str))
            })
            .collect::<Option<Vec<_>>>()?;
        return Some(Answer::Parts(parts));
    }
    let raw = fields
        .get(&format!("answer{id}"))
        .map_or("", String::as_str);
    if rich(q.ty) {
        let (text, saved) = retained::split(raw)?;
        q.retained_files = saved;
        return editable_html(&text).map(Answer::Text);
    }
    if raw.is_empty() && matches!(q.ty, 0 | 1 | 3) {
        let marked=block.select(&sel("span.check_answer[data],span.check_answer_dx[data],input[type=radio][checked],input[type=checkbox][checked]"))
            .filter_map(|n|n.attr("data").or_else(||n.attr("value"))).collect::<String>();
        return decode(q, &marked);
    }
    decode(q, raw)
}
fn decode(q: &Question, raw: &str) -> Option<Answer> {
    let s = raw.trim();
    if s.is_empty() {
        return Some(Answer::Text(String::new()));
    }
    let answer = match q.ty {
        0 | 1 => {
            let mut values = s
                .chars()
                .map(|letter| {
                    q.wire
                        .iter()
                        .position(|v| *v == letter.to_string())
                        .map(|idx| (b'A' + idx as u8) as char)
                })
                .collect::<Option<Vec<_>>>()?;
            values.sort_unstable();
            values.dedup();
            if values.len() != s.len() || q.ty == 0 && values.len() != 1 {
                return None;
            }
            values.into_iter().collect()
        }
        3 => match s.to_ascii_lowercase().as_str() {
            "right" | "true" | "正确" | "对" => "true".into(),
            "wrong" | "false" | "错误" | "错" => "false".into(),
            _ => return None,
        },
        11 => {
            let data: Value = serde_json::from_str(s).ok()?;
            let values = data
                .as_array()?
                .iter()
                .map(|v| Some(v["content"].as_str()?.to_owned()))
                .collect::<Option<Vec<_>>>()?;
            if values.len() != q.blanks {
                return None;
            }
            return Some(Answer::Parts(values));
        }
        _ => editable_html(s)?,
    };
    Some(Answer::Text(answer))
}
struct Reader<'a> {
    fields: &'a Fields,
    write: bool,
    review: bool,
    upload: bool,
    issues: &'a mut Vec<String>,
    resources: Vec<Resource>,
    questions: Vec<Question>,
}
impl Reader<'_> {
    fn assets(&mut self, root: ElementRef<'_>, shared: bool) -> Result<Vec<usize>> {
        let mut out = vec![];
        for el in root.select(&sel(
            "img,iframe[module='insertAttach'],a[download],a[href*='cldisk.com/download/']",
        )) {
            if !shown(el) {
                continue;
            }
            let parents = el
                .ancestors()
                .filter_map(ElementRef::wrap)
                .take_while(|n| *n != root);
            if parents.clone().any(|p| {
                p.value().classes().any(|s| {
                    matches!(
                        s,
                        "mark_answer"
                            | "myAnswer"
                            | "teacherComment"
                            | "mark_score"
                            | "answerEditor"
                    )
                })
            }) {
                continue;
            }
            if shared
                && parents.clone().any(|p| {
                    p.value()
                        .classes()
                        .any(|s| matches!(s, "reading_answer" | "readCompreHensionItem"))
                })
            {
                continue;
            }
            let index = self.resources.len() + 1;
            require(index <= 200, "TOO_LARGE", "题图或附件数量过多。")?;
            let res = asset(el, index)?;
            if !res.downloadable
                && el.value().name() == "img"
                && el.attr("src").is_some_and(|s| s.contains("/images/"))
                && el.attr("alt").is_none()
            {
                continue;
            }
            self.resources.push(res);
            out.push(index);
        }
        Ok(out)
    }
    fn question(
        &mut self,
        node: ElementRef<'_>,
        id: String,
        ty: i32,
        child: Option<Child>,
        material: String,
        mut resources: Vec<usize>,
    ) -> Result<()> {
        let mut stem = if child.is_some() {
            first_shown(node, ".reader_answer_tit,.clear .clearfix,.qtContent,.stem")
        } else {
            first_shown(
                node,
                ".qtContent,.Zy_TItle,.question-title,.stem,.questionStem",
            )
        };
        if stem.is_empty() {
            stem = first_shown(node, ".mark_name,.question-name");
        }
        if stem.is_empty() && node.value().classes().any(|s| s == "mark_name") {
            stem = text_of(node);
        }
        let own = self.assets(node, false)?;
        let mut options = vec![];
        let mut wire = vec![];
        let mut left = vec![];
        let mut consumed = 0;
        let mut blanks = 0;
        if matches!(ty, 0 | 1) {
            let choices = option_nodes(node);
            let mut given = 0;
            for (i, el) in choices.iter().enumerate().take(26) {
                let letter = ((b'A' + i as u8) as char).to_string();
                let value = raw_choice(*el);
                let explicit = el
                    .select(&sel(".num_option,.num_option_dx"))
                    .next()
                    .map(text_of)
                    .unwrap_or_default();
                if !explicit.is_empty() && explicit.trim_end_matches(['.', '、', '．']) != letter
                {
                    self.issues.push("选项显示顺序无法确认。".into());
                }
                if !value.is_empty() {
                    given += 1;
                }
                wire.push(if value.is_empty() {
                    letter.clone()
                } else {
                    value
                });
                let mut label = first_shown(*el, ".answer_p,.option-content,.optionContent,.after");
                if label.is_empty() {
                    label = text_of(*el);
                }
                if label.is_empty() {
                    label = attr(*el, "aria-label").to_owned();
                }
                let mut label = label.trim().to_owned();
                if let Some(rest) = label.strip_prefix(&letter)
                    && (rest.is_empty() || rest.starts_with(['.', '、', '．', ' ']))
                {
                    label = rest.trim_start_matches(['.', '、', '．', ' ']).to_owned();
                }
                let count = el.select(&sel("img")).filter(|e| shown(*e)).count();
                if count > 0 {
                    let total = node.select(&sel("img")).filter(|e| shown(*e)).count();
                    let before = node
                        .descendants()
                        .take_while(|n| n.id() != el.id())
                        .filter_map(ElementRef::wrap)
                        .filter(|e| e.value().name() == "img" && shown(*e))
                        .count();
                    if total == own.len() {
                        for n in own.iter().skip(before).take(count) {
                            label.push_str(&format!(" [附件{n}]"));
                            consumed += 1;
                        }
                    }
                }
                if label.is_empty() || label.chars().count() > 3000 {
                    self.issues.push("选项内容不完整。".into());
                }
                options.push(format!("{letter}. {}", clean(&label, 3000)));
            }
            if !(2..=26).contains(&choices.len())
                || given > 0 && given != wire.len()
                || wire
                    .iter()
                    .any(|s| s.len() != 1 || !s.as_bytes()[0].is_ascii_uppercase())
                || wire.iter().collect::<BTreeSet<_>>().len() != wire.len()
            {
                self.issues.push("选项或控件值不完整。".into());
            }
        } else if ty == 2 {
            blanks = blank_count(node, &id, self.fields, child.as_ref());
            if !(1..=128).contains(&blanks) && self.write {
                self.issues.push("未识别完整空位数。".into());
                blanks = 0;
            }
        } else if ty == 11 {
            left = node
                .select(&sel(".line_wid_half.fl .lineCt"))
                .filter(|e| shown(*e))
                .map(text_of)
                .collect();
            for el in node
                .select(&sel(".line_wid_half.fr .lineCt"))
                .filter(|e| shown(*e))
            {
                options.push(text_of(el));
                wire.push(
                    el.select(&sel("[data]"))
                        .next()
                        .map(|e| attr(e, "data").to_owned())
                        .unwrap_or_default(),
                );
            }
            blanks = left.len();
            let previous = self
                .fields
                .get(&format!("answer{id}"))
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let valid = previous
                .as_ref()
                .and_then(Value::as_array)
                .is_some_and(|a| {
                    a.len() == blanks
                        && a.iter().enumerate().all(|(i, v)| {
                            int(&v["name"]) == Some(i as i64 + 1) && v["content"].is_string()
                        })
                });
            if !valid
                || blanks != wire.len()
                || !(1..=26).contains(&blanks)
                || wire
                    .iter()
                    .enumerate()
                    .any(|(i, s)| *s != ((b'A' + i as u8) as char).to_string())
            {
                self.issues.push("连线题缺少可核对的成对控件。".into());
            }
        } else if !rich(ty) && ty != 3 {
            self.issues.push(format!(
                "第 {} 题需在官方页面处理。",
                self.questions.len() + 1
            ));
        }
        if consumed < own.len() {
            for n in &own {
                let tag = format!("[附件{n}]");
                if !options.iter().any(|s| s.contains(&tag)) {
                    stem.push_str(&format!(" {tag}"));
                }
            }
        }
        resources.extend(own);
        if stem.is_empty() || stem.chars().count() > 16000 || material.chars().count() > 24000 {
            self.issues.push("题干或材料不完整。".into());
        }
        let mut q = Question {
            id,
            ty,
            kind: kind(ty),
            stem: clean(&stem, 16000),
            options,
            blanks,
            left,
            can_attach: self.upload && rich(ty) && child.is_none(),
            retained_files: vec![],
            material: clean(&material, 24000),
            child,
            wire,
            resources,
            my_answer: None,
            feedback: serde_json::Map::new(),
        };
        if self.review {
            let mut feedback = report(node, ty);
            q.my_answer = serde_json::from_value(feedback["my_answer"].take()).ok();
            feedback.as_object_mut().unwrap().remove("my_answer");
            q.feedback = feedback.as_object().cloned().unwrap_or_default();
        } else if self.write {
            match draft_answer(&mut q, self.fields, node) {
                Some(Answer::Text(s)) if s.is_empty() => {}
                Some(Answer::Parts(v)) if v.iter().all(String::is_empty) => {}
                Some(a) => q.my_answer = Some(a),
                None => self
                    .issues
                    .push("已有答案包含附件、富文本或未知结构，需在原页面保留和修改。".into()),
            }
        }
        self.questions.push(q);
        Ok(())
    }

    fn top(&mut self, node: ElementRef<'_>, seen: &mut BTreeSet<String>) -> Result<()> {
        let id = top_id(node, self.issues);
        if (id.is_empty() || !seen.insert(id.clone())) && self.write {
            self.issues
                .push(format!("第 {} 题缺少唯一编号。", self.questions.len() + 1));
        }
        let ty = self
            .fields
            .get(&format!("answertype{id}"))
            .and_then(|v| v.parse().ok())
            .or_else(|| {
                node.select(&sel(".TiMu[data]"))
                    .next()
                    .and_then(|e| attr(e, "data").parse().ok())
            })
            .unwrap_or_else(|| infer_type(node));
        let parts = node
            .select(&sel(".reading_answer,.readCompreHensionItem"))
            .filter(|e| shown(*e))
            .collect::<Vec<_>>();
        if parts.is_empty() {
            let material = node
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find(|e| e.value().classes().any(|n| n == "readComprehensionQues"))
                .map(|parent| first_shown(parent, ".reading_tit"))
                .unwrap_or_default();
            return self.question(node, id, ty, None, material, vec![]);
        }
        require(parts.len() <= 128, "TOO_LARGE", "单题的小题数过多。")?;
        let mut material = first_shown(
            node,
            ".reading_tit,.readingMaterial,.read_content,.Zy_TItle,.qtContent",
        );
        if material.is_empty() {
            material = node
                .child_elements()
                .filter(|e| e.value().name() == "p" && shown(*e))
                .map(text_of)
                .collect::<Vec<_>>()
                .join("\n");
        }
        if material.is_empty() {
            material = first_shown(node, ".mark_name");
        }
        let resources = self.assets(node, true)?;
        let parent_key = format!("answer{id}");
        let field = self.fields.get(&parent_key);
        if !matches!(ty, 15 | 19)
            || (self.write && field.is_none())
            || node
                .select(&sel(".readComprehensionQues[data]"))
                .any(|el| attr(el, "data") != id)
        {
            self.issues.push("复合题缺少可核对的父级控件。".into());
        }
        let mut item_ids = BTreeSet::new();
        for (i, part) in parts.into_iter().enumerate() {
            let meta = part.select(&sel("[itemid]")).next().unwrap_or(part);
            let get = |name: &str| {
                part.select(&sel("input[name]"))
                    .find(|e| attr(*e, "name") == name)
                    .map(|e| attr(e, "value"))
                    .unwrap_or_default()
            };
            let field_id = get("readCompreHension-childId");
            let item = meta.attr("itemid").unwrap_or(field_id);
            let field_type = get("readCompreHension-childType");
            let subtype = meta.attr("qtype").unwrap_or(field_type);
            let child_ty = subtype.parse::<i32>().unwrap_or_else(|_| infer_type(part));
            if !matches!(child_ty, 0..=3)
                || !matches!(item.len(), 1..=80)
                || !item
                    .bytes()
                    .all(|v| v.is_ascii_alphanumeric() || b"_-".contains(&v))
                || matches!(item, "__proto__" | "prototype" | "constructor")
                || !item_ids.insert(item.to_owned())
                || !field_id.is_empty() && item != field_id
                || !field_type.is_empty() && field_type != subtype
            {
                self.issues.push("小题编号、题型或对应控件不一致。".into());
            }
            let child = Child {
                parent: id.clone(),
                ty,
                item: item.to_owned(),
            };
            self.question(
                part,
                format!("{id}.{}", i + 1),
                child_ty,
                Some(child),
                material.clone(),
                resources.clone(),
            )?;
        }
        if let Some(raw) = field.filter(|s| !s.is_empty() && *s != "[]") {
            let old = serde_json::from_str::<Value>(raw).ok();
            if !old.as_ref().and_then(Value::as_array).is_some_and(|a| {
                a.len() == 1
                    && a[0]
                        .as_object()
                        .is_some_and(|o| o.keys().all(|key| item_ids.contains(key)))
            }) {
                self.issues.push("原有小题记录无法完整核对。".into());
            }
        }
        Ok(())
    }
}
pub(super) fn parse(
    holder: ElementRef<'_>,
    fields: &Fields,
    write: bool,
    review: bool,
    upload: bool,
    meta: &Value,
    issues: &mut Vec<String>,
) -> Result<(Vec<Question>, Vec<Resource>)> {
    let mut reader = Reader {
        fields,
        write,
        review,
        upload,
        issues,
        questions: vec![],
        resources: vec![],
    };
    let mut nodes = holder
        .select(&sel(
            ".questionLi,.question-item,.singleQuesId,.mark_item,.TiMu,div[id^=question]",
        ))
        .filter(|n| visible::is_question(*n) && !inside_question(*n) && shown(*n))
        .collect::<Vec<_>>();
    if nodes.is_empty() {
        nodes = holder
            .select(&sel(".mark_name,.question-title"))
            .filter(|n| shown(*n))
            .collect();
    }
    require(nodes.len() <= 512, "TOO_LARGE", "题目数量超出上限。")?;
    let count = nodes.len();
    let mut ids = BTreeSet::new();
    for node in nodes {
        reader.top(node, &mut ids)?;
        require(
            reader.questions.len() <= 512,
            "TOO_LARGE",
            "小题总数超出上限。",
        )?;
    }
    // The presentation of a work cover may contain files but no editable question blocks.
    for n in holder.select(&sel("img.ans-ued-img,iframe[module='insertAttach'],a[download],a[href*='cldisk.com/download/']"))
        .filter(|n|shown(*n)&&!inside_question(*n)){
        let index=reader.resources.len()+1;
        require(index<=200,"TOO_LARGE","附件过多。")?;
        reader.resources.push(asset(n,index)?);
    }
    if write {
        if reader.questions.is_empty() {
            reader.issues.push("未能识别题目。".into());
        }
        if int(&meta["question_count"])
            .is_some_and(|n| n as usize != count && n as usize != reader.questions.len())
        {
            reader.issues.push("识别题数与页面标注不匹配。".into());
        }
        let expected = fields
            .keys()
            .filter_map(|s| s.strip_prefix("answertype"))
            .filter(|s| is_id(s))
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        if expected != ids {
            reader.issues.push("题号与表单字段不一致。".into());
        }
        if let Some(order) = fields.get("answerwqbid").filter(|s| !s.is_empty()) {
            let actual = reader
                .questions
                .iter()
                .map(|q| q.top())
                .fold(Vec::new(), |mut out, k| {
                    if out.last() != Some(&k) {
                        out.push(k);
                    }
                    out
                });
            if order.trim_end_matches(',').split(',').ne(actual) {
                reader.issues.push("题目顺序与答卷字段不符。".into());
            }
        }
    }
    Ok((reader.questions, reader.resources))
}
