use crate::{auth::Client, common::*, dom, exam::parse_exams, net::ANS};

impl Client<'_> {
    pub fn exams(&self, query: &str) -> Result {
        let page = self.http.get(crate::exam::LIST).single().send()?;
        require(
            page.status == 200,
            "EXAM_LIST",
            "考试列表发生跳转，请核对登录状态。",
        )?;
        let page = page.text()?;
        parse_exams(page, &self.owner, query)
    }
    pub fn mistakes(&self, course: &str, keyword: &str, kind: &str) -> Result {
        require(
            keyword == clean(keyword, 200) && kind == clean(kind, 40),
            "INVALID_INPUT",
            "错题筛选条件无效。",
        )?;
        let c = self.course(course)?;
        let fields = dom::fields(&self.course_page(&c)?);
        let page = self
            .http
            .get(format!("{ANS}/wrongque/page"))
            .query(&[
                ("courseid", c.id.as_str()),
                ("clazzid", &c.class),
                ("cpi", &c.cpi),
                ("enc", dom::field(&fields, "enc")?),
                (
                    "openc",
                    fields.get("openc").map(String::as_str).unwrap_or(""),
                ),
                ("ut", "s"),
                ("t", &(now() * 1000).to_string()),
            ])
            .single()
            .send()?;
        require(page.status == 200, "NO_DETAIL", "错题入口发生跳转。")?;
        let p = dom::fields(page.text()?);
        let stu = dom::field(&p, "stuId")?;
        id(stu)?;
        for (key, want) in [
            ("courseid", &c.id),
            ("classid", &c.class),
            ("clazzid", &c.class),
            ("puid", &self.who.uid),
            ("uid", &self.who.uid),
        ] {
            require(
                !p.iter()
                    .any(|(k, v)| k.eq_ignore_ascii_case(key) && !v.is_empty() && v != want),
                "TARGET_CHANGED",
                "错题集与当前课程或本人账号不一致。",
            )?;
        }
        let html = self
            .http
            .post(format!("{ANS}/wrongque/data"))
            .header("Referer", page.url.as_str())
            .form(&[
                ("clazzid", c.class.as_str()),
                ("courseid", &c.id),
                ("cpi", &c.cpi),
                ("keyWord", keyword.trim()),
                ("topicArr", ""),
                ("type", kind.trim()),
                ("stuId", stu),
            ])
            .single()
            .send()?;
        require(html.status == 200, "NO_DETAIL", "未能读取当前课程错题。")?;
        let mut rows = crate::forms::visible::mistakes(html.text()?)?;
        self.review_mistakes(&c, &mut rows)?;
        Ok(rows)
    }
}

#[cfg(test)]
pub(crate) mod exam_list_tests;
