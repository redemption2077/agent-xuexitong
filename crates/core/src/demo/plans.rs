//! Fixtures for course-level learning plans and published graph indicators.
use super::*;

pub(super) fn exchange(campus: &Campus, request: &Request) -> Result<Stream> {
    let url = request.url();
    let arg = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    let course = arg("courseId");
    let value = match url.path() {
        "/study-knowledge/index" if course == "11" && arg("clazzId") == "21" => format!(
            r#"<input type="hidden" id="uid" value="{}">
          <h2 id="knowldegeCount">12</h2><span id="ownGraspWeightRate">64.5</span><span id="graspWeightRate">71.5</span>
          <span id="ownCompleteWeightRate">0</span><span id="completeWeightRate">--</span>
          <ul><li id="firstLevel-501">色相与色环</li><li id="firstLevel-502">明度对比</li><li id="firstLevel-503">色彩空间</li>
          <li id="firstLevel-504" hidden>隐藏的知识点</li></ul>
          <label for="cb_1"><div class="ellips">重点</div></label>
          <label for="cb_2"><div class="ellips">前后置关系</div></label>"#,
            campus.uid
        ),
        "/study-knowledge/index" => "<p>课程未开放图谱。</p>".into(),
        "/v2/apis/active/getData" => {
            require(
                arg("DB_STRATEGY") == "DEFAULT",
                "BAD_REQUEST",
                "任务请求不完整。",
            )?;
            if course == "11" && arg("classId") == "21" {
                json!({"result":1,"data":[{"id":71,"courseId":11,"classId":21,"name":"第一周 · 色彩观察",
                    "planCount":2,"planFinishCount":1,"userTaskQualifyStatus":0,"taskStudyProgress":"50%"},
                    {"id":72,"courseId":11,"classId":21,"name":"第二周 · 光与影","planCount":1,"planFinishCount":1,
                    "userTaskQualifyStatusName":"未达标"}]}).to_string()
            } else {
                json!({"result":1,"data":[]}).to_string()
            }
        }
        "/api/v1/middlePageApi/jumpStudyPlanList" => {
            require(
                matches!(arg("taskId").as_str(), "71" | "72") && arg("moocClassId") == "21",
                "BAD_REQUEST",
                "任务定位不一致。",
            )?;
            if arg("taskId") == "71" {
                return redirect(
                    "https://task.chaoxing.com/userStudyPlan/list?taskId=71&moocClassId=21&encryTaskUserId=local-only-plan-71",
                );
            }
            r#"<script>const eTaskUserId = "local-only-plan-72";</script>"#.into()
        }
        "/userStudyPlan/getUserStandard" => {
            let plan = match arg("encryTaskUserId").as_str() {
                "local-only-plan-71" => {
                    json!({"taskId":71,"moocClassId":21,"puid":campus.uid,"planUserBOList":[
                    {"finish":0,"plan":{"id":81,"planType":1,"name":"色彩基础导读","externalDataId":88,"introduce":"进入课程目录，阅读本节导语。"}},
                    {"finish":1,"plan":{"id":82,"planType":4,"name":"观察练习","introduce":"<p>提交一则观察记录。</p><script>hidden</script>","endDate":"2027-01-12 21:30:00"}}]})
                }
                "local-only-plan-72" => json!({"taskId":72,"moocClassId":21,"puid":campus.uid,
                    "passStandardCalcResultDTOList":[{"planUserBO":{"finish":1,"plan":{"id":84,"planType":4,"name":"明度练习","introduce":"分析照片的明度层次。"}}}]}),
                _ => return Err(bad()),
            };
            json!({"success":true,"data":{"userTaskQualifyDTO":plan}}).to_string()
        }
        "/mooc2-ans/coursetopic/topicdetailsmiddle" => {
            require(
                arg("taskEngine") == "true"
                    && arg("topicid") == "88"
                    && arg("courseid") == "11"
                    && arg("clazzid") == "21",
                "BAD_REQUEST",
                "章节与课程不符。",
            )?;
            return redirect(
                "https://mooc1.chaoxing.com/mooc-ans/mycourse/studentstudy?courseId=11&clazzId=21&chapterId=101",
            );
        }
        _ => return Err(unknown()),
    };
    Ok(stream(value))
}
