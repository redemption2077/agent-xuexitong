use super::*;
use crate::{enrollment::trailer, net::Http};
use std::collections::BTreeMap;

fn portal_error() -> Problem {
    err(
        "PUBLIC_COURSE_CHANGED",
        "未识别课程公开页。该课可能已下架或只对指定学校开放。",
    )
}

struct Portal {
    data: Value,
    fields: BTreeMap<String, String>,
    shell: bool,
}

impl Portal {
    fn parse(doc: &Html, id: &str) -> Result<Self> {
        let mut fields = BTreeMap::new();
        for input in doc.select(&sel("input[id][value]")) {
            let field = attr(input, "id");
            if !matches!(
                field,
                "courseId"
                    | "courseName"
                    | "courseEnc"
                    | "orgCourseId"
                    | "jinkeType"
                    | "t"
                    | "beginDate"
                    | "endDate"
            ) {
                continue;
            }
            if fields
                .insert(field.to_owned(), attr(input, "value").to_owned())
                .is_some()
            {
                return Err(portal_error());
            }
        }
        require(
            fields.get("courseId").is_some_and(|v| v == id),
            "COURSE_UNVERIFIED",
            "返回的公开课与指定编号不一致。",
        )?;
        let shell = doc
            .select(&sel(".front_page_content_title"))
            .next()
            .is_some();
        let root = doc.root_element();
        let mut title = visible(root, ".front_page_content_title,.mgCard_h2", 160);
        if title.is_empty() {
            title = fields
                .get("courseName")
                .map(|v| short(v, 160))
                .unwrap_or_default();
        }
        if title.is_empty() {
            return Err(portal_error());
        }
        let start = fields
            .get("beginDate")
            .map(|v| short(v, 32))
            .unwrap_or_default();
        let end = fields
            .get("endDate")
            .map(|v| short(v, 32))
            .unwrap_or_default();
        let mut dates = [start, end]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" 至 ");
        let mut hours = visible(
            root,
            ".front_page_content_icon_item.width_3 .num_22,.width_3 .num_22",
            24,
        );
        for dd in doc.select(&sel(".mgCard_deta dd")) {
            let text = short(&text(dd), 140);
            if let Some(v) = text.strip_prefix("起止日期：") {
                dates = v.to_owned();
            }
            if let Some(v) = text.strip_prefix("学时：") {
                hours = v.trim_end_matches("学时").to_owned();
            }
        }
        let mut terms = Vec::new();
        let mut seen = BTreeSet::new();
        for entry in doc
            .select(&sel(
                "select.term-select option[value], .mgCard_dijiqi_con a[href]",
            ))
            .take(90)
        {
            let value = attr(entry, "value");
            let key = attr(entry, "href")
                .strip_prefix("/detail/")
                .unwrap_or(value);
            if public_course_id(key).is_ok() && seen.insert(key.to_string()) {
                terms
                    .push(json!({"course_id":key,"name":short(&text(entry),40),"current":key==id}));
            }
        }
        let teacher = visible(
            root,
            ".front_page_content_icon_item_content.teacher,.mgCard_deta dd.teacher",
            180,
        );
        let summary = visible(root, ".kechengIntr_con,.front_page_content_docs", 750);
        let mut data = json!({"course_id":id,"name":title,"period":dates,"hours":hours,
            "teacher":teacher.trim_start_matches("主讲教师：").trim(),"summary":summary.trim_start_matches("课程简介：").trim(),
            "status":visible(root,".front_page_top_content_state,.mgCard_state .current",50),
            "textbook":visible(root,".textbook .front_page_content_icon_item_content_text",160),
            "term":visible(root,".front_page_bottom_class_title,.mgCard_dijiqi_name",48),
            "terms":terms,"anonymous":true,"trailer_available":trailer::from_page(doc).is_ok(),
            "official_page":format!("{SITE}/detail/{id}"),"enrollment":"official_page_only",
            "sections":[],"chapters":[]});
        if data["hours"] == "0" {
            data["hours"] = Value::Null;
        }
        Ok(Self {
            data,
            fields,
            shell,
        })
    }

    // Only the given public page's own same-site modules may be read. Never follow a
    // user-supplied origin or interpret course HTML as navigation instructions.
    fn module(&self, http: &Http, chapters: bool) -> Result<Html> {
        let course = dom::field(&self.fields, "courseId")?;
        let org = self
            .fields
            .get("orgCourseId")
            .map_or(course, String::as_str);
        let kind = self.fields.get("jinkeType").map_or("0", String::as_str);
        let t = self.fields.get("t").map_or("0", String::as_str);
        let nonce = dom::field(&self.fields, "courseEnc")?;
        if !is_id(org)
            || !is_id(kind)
            || !is_id(t)
            || nonce.len() > 128
            || !nonce
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(portal_error());
        }
        let mut params = vec![
            ("courseId", course),
            ("orgCourseId", org),
            ("jinkeType", kind),
            ("enc", nonce),
        ];
        if self.shell {
            params.push(("detailShell", "1"));
        }
        let part = if chapters {
            params.push(("t", t));
            "knowledge-catalog"
        } else {
            "introduce"
        };
        let request =
            Url::parse_with_params(&format!("{SITE}/detail/{part}"), params).map_err(|_| bad())?;
        let response = http.public_get(request.as_str())?;
        let doc = Html::parse_document(response.text()?);
        if doc
            .select(&sel("input#courseId"))
            .any(|e| attr(e, "value") != course)
            || doc.select(&sel("input[type=password]")).next().is_some()
        {
            return Err(portal_error());
        }
        Ok(doc)
    }
}

fn syllabus(doc: &Html) -> Result {
    let mut chapters = Vec::new();
    let mut remaining = 420_usize;
    let mut truncated = false;
    for section in doc.select(&sel(".xyzh_kcchapter_cont,.mkCata_item")) {
        if chapters.len() >= 80 || remaining == 0 {
            truncated = true;
            break;
        }
        let title = visible(
            section,
            ".xyzh_kcchapter_head .xyzh_kcchapter_title,.mkCata_name",
            140,
        );
        let mut lessons = Vec::new();
        for node in section.select(&sel(
            ".xyzh_kcchapter_item .xyzh_kcchapter_name,.mkCata_list li > span",
        )) {
            if remaining == 0 {
                truncated = true;
                break;
            }
            let name = short(&text(node), 120);
            if !name.is_empty() {
                lessons.push(name);
                remaining -= 1;
            }
        }
        if !title.is_empty() || !lessons.is_empty() {
            chapters.push(json!({"name":title,"lessons":lessons}));
        }
    }
    if chapters.is_empty() {
        return Err(portal_error());
    }
    Ok(json!({"items":chapters,"truncated":truncated}))
}

fn introduction(doc: &Html) -> Result {
    let mut sections = Vec::new();
    for item in doc
        .select(&sel(".xyzh_courseintr_item,.kc_intro_item"))
        .take(8)
    {
        let heading = visible(item, ".xyzh_courseintr_title,.kc_intro_h2", 80);
        let content = visible(item, ".xyzh_courseintr_cont,.kc_intro_text", 601);
        if content.is_empty() {
            continue;
        }
        sections.push(json!({"name":heading,"text":short(&content,600),"truncated":content.chars().count()>600}));
    }
    if sections.is_empty() {
        return Err(portal_error());
    }
    Ok(json!(sections))
}

impl Core {
    pub(crate) fn public_course(&self, course_id: &str) -> Result {
        let http = self.public_course_http()?;
        let doc = trailer::fetch_page(&http, course_id)?;
        let mut portal = Portal::parse(&doc, course_id)?;
        let mut issues = Vec::new();
        let mut blocked = false;
        match portal
            .module(&http, false)
            .and_then(|doc| introduction(&doc))
        {
            Ok(sections) => {
                if portal.data["summary"] == "" {
                    portal.data["summary"] = sections[0]["text"].clone();
                }
                portal.data["sections"] = sections;
            }
            Err(e) => {
                blocked = e.fatal() || e.code == "CATALOG_RESTRICTED";
                issues.push(json!({"part":"introduction","code":e.code}));
            }
        }
        if !blocked {
            match portal.module(&http, true).and_then(|doc| syllabus(&doc)) {
                Ok(outline) => {
                    portal.data["chapters"] = outline["items"].clone();
                    if outline["truncated"] == true {
                        issues.push(json!({"part":"chapters","code":"OUTPUT_LIMIT"}));
                    }
                }
                Err(e) => issues.push(json!({"part":"chapters","code":e.code})),
            }
        } else {
            issues.push(json!({"part":"chapters","code":"NOT_READ"}));
        }
        portal.data["complete"] = json!(issues.is_empty());
        portal.data["issues"] = json!(issues);
        Ok(portal.data)
    }
}
