//! Personal inbox and course announcements. Listing a notice never opens
//! its official detail page, which can itself acknowledge that it was read.
use crate::{auth::Client, common::*};
use serde_json::{Value, json};

#[cfg(any(target_os = "android", target_os = "ios", test))]
pub(crate) mod native;

const PAGE: &str = "https://notice.chaoxing.com/pc/notice/myNotice";
const DRIVER: &str = include_str!("notice/driver.js");
use crate::{
    catalog::{CourseBulletins, NoticeFile},
    courses::Course,
    dom,
    net::ANS,
};
pub(crate) use actions::Action;
pub(crate) use inbox::{Kind, Status};
pub(crate) use local::Mark;
mod actions;
use model::Notice;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
mod inbox;
mod local;
mod model;

fn valid_key(k: &str) -> Result<()> {
    require(
        k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()),
        "INVALID_INPUT",
        "请使用当前通知返回的编号或版本。",
    )
}
impl Client<'_> {
    pub(crate) fn notice_detail(&self, key: &str) -> Result {
        let mut n = self.locate_notice(key)?;
        n.view["local"] = self.notice_state()?.meta(key);
        n.view["opened_official_page"] = json!(false);
        Ok(n.view)
    }
    pub(crate) fn notice_file(&self, q: NoticeFile) -> Result {
        valid_key(&q.notice_key)?;
        valid_key(&q.revision)?;
        let n = if q.course.is_empty() {
            self.locate_notice(&q.notice_key)?
        } else {
            let course = self.course(&q.course)?;
            let rows = self.announcement_rows(&course)?;
            let mut matches = rows.into_iter().filter(|n| n.key == q.notice_key);
            let row = matches
                .next()
                .ok_or_else(|| err("NOTICE_MISSING", "课程公告已变化，请刷新。"))?;
            require(
                matches.next().is_none(),
                "AMBIGUOUS",
                "同一公告出现多次，请重新核对。",
            )?;
            row
        };
        require(
            n.revision == q.revision,
            "STALE",
            "通知或附件已变化，请重新查看。",
        )?;
        let file = n
            .files
            .iter()
            .find(|f| f.item["ref"] == q.r#ref)
            .ok_or_else(|| err("FILE_MISSING", "未找到对应附件。"))?;
        let link = file
            .link
            .as_deref()
            .ok_or_else(|| err("NO_DOWNLOAD", "该附件没有可直接下载的文件地址。"))?;
        let name = match file.item["title"].as_str() {
            Some(name) if !name.is_empty() => name,
            _ if file.item["kind"] == "image" => "通知图片",
            _ => "通知附件",
        };
        self.verify_generation()?;
        self.download_registered(
            self.http.get(link).single(),
            name,
            file.item["bytes"].as_u64(),
        )
    }

    fn announcement_rows(&self, c: &Course) -> Result<Vec<Notice>> {
        let reply = self
            .http
            .get(format!("{ANS}/mycourse/coursenotices"))
            .query(&[("courseId", &c.id), ("clazzId", &c.class), ("cpi", &c.cpi)])
            .single()
            .send()?;
        require(
            reply.status == 200,
            "UNKNOWN_PAGE",
            "课程公告发生跳转，请核对登录。",
        )?;
        let html = reply.text()?;
        let doc = scraper::Html::parse_fragment(html);
        let mut rows = vec![];
        for li in doc.select(&dom::sel(".course-details li")) {
            let label = li
                .select(&dom::sel(".label"))
                .next()
                .map(dom::text)
                .unwrap_or_else(|| "课程公告".into());
            let content = li.select(&dom::sel(".right-box")).next().unwrap_or(li);
            if dom::text(content).is_empty()
                && content.select(&dom::sel("img[src]")).next().is_none()
            {
                continue;
            }
            rows.push(model::announcement(
                &self.owner,
                &c.key,
                &clean(label.trim_end_matches(['：', ':']), 128),
                &content.inner_html(),
            )?);
        }
        if rows.is_empty()
            && doc.select(&dom::sel(".course-details")).next().is_none()
            && !dom::plain(html).contains("暂无")
        {
            return Err(unknown());
        }
        Ok(rows)
    }
    pub(crate) fn announcements(&self, course: &str) -> Result {
        let c = self.course(course)?;
        Ok(json!(
            self.announcement_rows(&c)?
                .into_iter()
                .map(|r| r.view)
                .collect::<Vec<_>>()
        ))
    }
    pub(crate) fn course_bulletins(&self, q: CourseBulletins) -> Result {
        require(
            q.keyword.chars().count() <= 160,
            "INVALID_INPUT",
            "搜索词最多 160 字。",
        )?;
        let courses = if q.course.is_empty() {
            self.scoped()?
        } else {
            vec![self.course(&q.course)?]
        };
        let needle = q.keyword.trim().to_lowercase();
        let mut items = vec![];
        let mut errors = vec![];
        for (i, c) in courses.iter().skip(q.offset).take(q.limit).enumerate() {
            if i > 0 {
                self.pause(180);
            }
            match self.announcement_rows(c) {
                Ok(rows) => {
                    for row in rows {
                        if needle.is_empty()
                            || [
                                &c.name,
                                &string(&row.view["label"]),
                                &string(&row.view["content"]),
                            ]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&needle))
                        {
                            let mut data = row.view;
                            data["course_name"] = json!(c.name);
                            items.push(data);
                        }
                    }
                }
                Err(e) if e.fatal() => return Err(e),
                Err(e) => errors.push(json!({"course":c.key,"reason":e.code})),
            }
        }
        let next = q.offset.saturating_add(q.limit);
        Ok(
            json!({"items":items,"errors":errors,"total_courses":courses.len(),
            "complete":errors.is_empty() && next>=courses.len() && q.offset==0,
            "next_offset":(next<courses.len()).then_some(next)}),
        )
    }
}

#[cfg(test)]
mod tests;
