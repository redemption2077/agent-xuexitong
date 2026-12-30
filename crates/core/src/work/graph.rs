//! Fanya's student graph overview. This HTML gives course-level indicators and the names of
//! top-level points, not the full graph or a per-point measure of mastery.
use super::*;
use crate::forms::visible::{shown, text_of};
use std::collections::BTreeMap;
const INDEX: &str = "https://stat2-ans.chaoxing.com/study-knowledge/index";

fn graph_target(url: &Url, c: &Course, uid: &str) -> Result<()> {
    require(
        url.host_str() == Some("stat2-ans.chaoxing.com")
            && matches!(
                url.path(),
                "/study-knowledge/index" | "/stat2/study-knowledge/index"
            )
            && dom::param(url, "courseid")?.as_ref() == Some(&c.id)
            && dom::param(url, "clazzid")?.as_ref() == Some(&c.class)
            && dom::param(url, "classid")?.is_none_or(|v| v == c.class)
            && dom::param(url, "uid")?.is_none_or(|v| v == uid)
            && dom::param(url, "puid")?.is_none_or(|v| v == uid)
            && dom::param(url, "userId")?.is_none_or(|v| v == uid)
            && dom::param(url, "cpi")?.is_none_or(|v| v == c.cpi)
            && dom::param(url, "ut")?.is_none_or(|v| v == "s"),
        "TARGET_CHANGED",
        "知识图谱跳转与当前班级或学生身份不一致。",
    )
}

fn graph(raw: &str, c: &Course, uid: &str, query: &str) -> Result {
    let doc = Html::parse_document(raw);
    for field in doc.select(&sel("input[type=hidden]")) {
        let key = field
            .attr("name")
            .unwrap_or_else(|| attr(field, "id"))
            .to_ascii_lowercase();
        let expected = match key.as_str() {
            "courseid" => &c.id,
            "clazzid" | "classid" => &c.class,
            "puid" | "uid" | "currentpuid" => uid,
            "cpi" => &c.cpi,
            _ => continue,
        };
        require(
            attr(field, "value").is_empty() || attr(field, "value") == expected,
            "TARGET_CHANGED",
            "知识图谱与当前账号或班级不一致。",
        )?;
    }
    let metric = |selector: &'static str| -> Result<Option<f64>> {
        let mut result = None;
        for n in doc.select(&sel(selector)).filter(|n| shown(*n)) {
            let Some(value) = text_of(n)
                .trim_end_matches(['%', '％'])
                .trim()
                .parse::<f64>()
                .ok()
            else {
                continue;
            };
            require(
                value.is_finite()
                    && (0.0..=100.).contains(&value)
                    && result.is_none_or(|old| old == value),
                "UNKNOWN_PAGE",
                "图谱指标缺失或有冲突。",
            )?;
            result = Some(value);
        }
        Ok(result)
    };
    let total = doc
        .select(&sel("#knowldegeCount,#knowledgeCount"))
        .filter(|n| shown(*n))
        .find_map(|n| text_of(n).parse::<u64>().ok());
    let mut seen = BTreeMap::new();
    let mut rows = vec![];
    let term = query.trim().to_lowercase();
    for n in doc
        .select(&sel("li[id^='firstLevel-']"))
        .filter(|n| shown(*n))
    {
        let id = attr(n, "id").trim_start_matches("firstLevel-");
        let name = clean(&text_of(n), 400);
        if name.is_empty() || !is_id(id) {
            continue;
        }
        if let Some(prior) = seen.insert(id, name.clone()) {
            require(prior == name, "AMBIGUOUS", "知识点编号重复，请核对图谱。")?;
            continue;
        }
        require(
            seen.len() <= 3000,
            "TOO_LARGE",
            "图谱内容过多，请在原页面查看。",
        )?;
        if name.to_lowercase().contains(&term) {
            rows.push(json!({"point_id":id,"name":name}));
        }
    }
    let mut tags = BTreeSet::new();
    for n in doc
        .select(&sel("label[for^='cb_'] .ellips"))
        .filter(|n| shown(*n))
    {
        let tag = clean(&text_of(n), 100);
        if !tag.is_empty() && !tag.ends_with('级') && !tag.contains("关系") && tags.len() < 200 {
            tags.insert(tag);
        }
    }
    require(
        !seen.is_empty() || total.is_some(),
        "NO_GRAPH",
        "未能确认本课程已开放知识图谱。",
    )?;
    require(
        total.is_none_or(|n| n >= seen.len() as u64),
        "UNKNOWN_PAGE",
        "知识点数量与课程图谱冲突。",
    )?;
    Ok(
        json!({"course":c,"scope":"first_level","point_count":total,"first_level_count":seen.len(),"items":rows,"tags":tags,
        "mine":{"mastery_percent":metric("#ownGraspWeightRate")?,"completion_percent":metric("#ownCompleteWeightRate")?},
        "class":{"mastery_percent":metric("#graspWeightRate")?,"completion_percent":metric("#completeWeightRate")?}}),
    )
}
impl Client<'_> {
    pub fn course_graph(&self, course: &str, query: &str) -> Result {
        require(
            query == clean(query, 150),
            "INVALID_INPUT",
            "请缩短知识点关键词。",
        )?;
        let c = self.course(course)?;
        let mut url = Url::parse_with_params(INDEX, [("courseId", &c.id), ("clazzId", &c.class)])
            .map_err(|_| bad())?;
        for _ in 0..=2 {
            graph_target(&url, &c, &self.who.uid)?;
            let page = self.http.get(url.as_str()).single().send()?;
            if page.status == 200 {
                return graph(page.text()?, &c, &self.who.uid, query);
            }
            let next = page
                .headers
                .get("Location")
                .and_then(|h| h.to_str().ok())
                .ok_or_else(unknown)?;
            url = join(url.as_str(), next, false)?;
        }
        Err(err("NO_GRAPH", "知识图谱跳转次数过多。"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn graph_redirects_are_limited_to_this_document_and_class() {
        let c = Course {
            key: "11:21".into(),
            id: "11".into(),
            class: "21".into(),
            cpi: "300".into(),
            name: "课程".into(),
            teacher: String::new(),
        };
        let link =
            "https://stat2-ans.chaoxing.com/stat2/study-knowledge/index?courseId=11&clazzId=21";
        assert!(graph_target(&Url::parse(link).unwrap(), &c, "101").is_ok());
        for altered in [
            link.replace("21", "22"),
            link.replace("stat2-ans", "mooc1"),
            format!("{link}&ut=t"),
            format!("{link}&uid=201"),
            format!("{link}&puid=999"),
            format!("{link}&classId=22"),
            format!("{link}&courseid=11"),
        ] {
            assert!(graph_target(&Url::parse(&altered).unwrap(), &c, "101").is_err());
        }
    }
    #[test]
    fn graph_is_partial_and_does_not_leak_hidden_points() {
        let c = crate::Core::demo().unwrap();
        let v = c.call("course_graph", json!({"course":"11:21","query":"明度"}));
        assert_eq!(v["ok"], true, "{v}");
        let d = &v["data"];
        assert_eq!(d["mine"]["completion_percent"], 0.);
        assert_eq!(d["class"]["mastery_percent"], 71.5);
        assert!(d["class"]["completion_percent"].is_null());
        assert_eq!(d["first_level_count"], 3);
        assert_eq!(d["items"].as_array().unwrap().len(), 1);
        assert_eq!(d["point_count"], 12);
        assert_eq!(d["tags"], json!(["重点"]));
        assert!(!d.to_string().contains("隐藏"));
        assert_eq!(
            c.call("course_graph", json!({"course":"13:23"}))["error"]["code"],
            "NO_GRAPH"
        );
    }
}
