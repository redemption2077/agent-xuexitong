//! Synthetic card pages and receipts. No page URL or actual playback is used.
use super::*;
impl Campus {
    pub(super) fn study_tree(&self, course: &str) -> String {
        let extra = if course == "11" {
            r#"<div class="chapter_item" id="cur102"><span class="chapterNumber">2</span><span class="articlename">水彩与声音</span></div>"#
        } else {
            ""
        };
        let count = 6
            + usize::from(self.study_passed.load(SeqCst))
            + usize::from(course == "11" && self.root.join("demo-reader-open").is_file());
        format!(
            r#"<p>已完成任务点：{count} / 10</p><div class="chapter_item" id="cur101"><span class="chapterNumber">1</span><span class="articlename">色彩基础</span></div>{extra}"#
        )
    }
    pub(super) fn study_cards(&self, get: impl Fn(&str) -> String) -> Result<String> {
        let ch = get("knowledgeid");
        let page = get("num");
        let changed = self.change.load(SeqCst);
        let passed = self.study_passed.load(SeqCst);
        let (count, attachments) = match (ch.as_str(), page.as_str()) {
            ("101", "0") => (
                1,
                json!([
                {"jobid":"task1","type":"video","job":true,"isPassed":passed,"attDuration":380,
                    "property":{"name":"光与色彩","objectid":if changed{"different-resource"}else{"resource-a"}}},
                {"jobid":"task2","type":"work","job":true,"isPassed":self.quiz.load(SeqCst),"property":{"name":"单元练习","workid":"22"}}]),
            ),
            ("102", "0") if get("courseid") == "11" => (
                2,
                json!([
                {"jobid":"sound","type":"video","property":{"module":"insertaudio","name":"校园环境声","duration":78},"job":true},
                {"jobid":"book","type":"document","isPassed":self.root.join("demo-reader-open").is_file(),"property":{"module":"insertbook","bookname":"水彩入门图鉴"},"job":true},
                {"jobid":"notes","type":"document","property":{"module":"insertdoc","name":"调色步骤.pdf"},"job":true}]),
            ),
            ("102", "1") if get("courseid") == "11" => (
                2,
                json!([
                {"type":"live","job":true,"jobid":"live-1010000000000099","property":{"module":"insertlive","liveId":"1010000000000099","title":"水彩写生示范"}},
                {"type":"document","property":{"module":"insertdoc","name":"水彩练习讲义.pdf"}},
                {"type":"microCourse","jobid":"course-micro-1","job":true,"attDuration":320,
                    "property":{"title":"湿画法图文速课","url":"https://appswh.chaoxing.com/vclass/page/view/demo-lesson"}},
                {"type":"document","property":{"module":"insertppt","name":"水彩课堂课件.pptx","objectid":"demo-ppt"}}]),
            ),
            _ => return Err(bad()),
        };
        let defaults = json!({"knowledgeid":ch,"courseid":get("courseid"),"clazzId":get("clazzid"),"cardCount":count});
        Ok(format!(
            "mArg={};",
            json!({"defaults":defaults,"attachments":attachments})
        ))
    }
}
