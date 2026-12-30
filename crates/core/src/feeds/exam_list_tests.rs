use super::*;
use serde_json::{Value, json};

// REAL_REDACTED. The desktop student list has a countdown before the
// two distinct state cells. Values, dates and the transfer URL are fictional.
pub(crate) const LIST: &str = r#"<table>
<tr><th>编号</th><th>考试名称</th><th>考试时间</th><th>考试时长（分钟）</th>
<th>考试倒计时</th><th>考试状态</th><th>作答状态</th><th>分数</th><th>考试方式</th><th>操作</th></tr>
<tr tabindex="-1" aria-hidden="true" class="dataTr">
<td>1</td><td tabindex="0" role="button">样例练习</td><td>2026-03-01 09:00 至 2026-03-03 09:00</td>
<td>60</td><td>剩余2小时</td><td>进行中</td><td>未交</td><td>---</td><td>未设置终端</td>
<td><a class="col_blue" href="javascript:void(0);" onclick="go('/exam-ans/mycourse/transfer?moocId=11&amp;clazzid=22&amp;ut=s&amp;refer=%2Fexam-ans%2Fexam%2Ftest%2Fexamcode%2Fexamnotes%3FcourseId%3D11%26classId%3D22%26examId%3D33%26nohead%3D0', '0')">开始考试</a></td>
</tr></table>"#;

pub(crate) fn single(page: &str) -> Value {
    let data = parse_exams(page, "test-owner", "样例练习").unwrap();
    assert_eq!(data["unparsed"], 0);
    assert_eq!(data["items"].as_array().unwrap().len(), 1);
    data["items"][0].clone()
}

#[test]
fn real_redacted_countdown_is_not_exam_or_submission_status() {
    let v = single(LIST);
    assert_eq!(v["status"], "进行中");
    assert_eq!(v["answer"], "未交");
    assert_eq!(v["mode"], "未设置终端");
    assert_eq!(v["course_key"], "11:22");
    assert_eq!(v["can_review"], false);
    assert_eq!(v["can_open"], true);
    assert_eq!(v["score"], "");
    assert_eq!(
        v["exam_key"],
        single(&LIST.replace("剩余2小时", "剩余59分钟"))["exam_key"]
    );
    assert_ne!(
        v["exam_key"],
        single(&LIST.replace("examId%3D33", "examId%3D44"))["exam_key"]
    );
    let output = public(v).to_string();
    for s in ["examnotes", "_exam_id", "refer=", "transfer?"] {
        assert!(!output.contains(s));
    }
}

#[test]
fn synthetic_unknown_columns_and_incomplete_list_fail_closed() {
    for page in [
        LIST.replace("考试倒计时", "未知字段"),
        LIST.replace("考试状态", "作答状态"),
    ] {
        let v = parse_exams(&page, "owner", "").unwrap();
        assert_eq!(v["unparsed"], 1);
        assert_eq!(v["complete"], false);
        assert_eq!(v["items"], json!([]));
    }
    assert!(parse_exams("<table><th>考试名称</th></table>", "owner", "").is_err());
    assert!(parse_exams("<script>const s='暂无考试'</script>", "owner", "").is_err());
    let v = parse_exams(
        &format!("{LIST}<div class='page'><a onclick='changePage(2)'>下一页</a></div>"),
        "owner",
        "",
    )
    .unwrap();
    assert_eq!(v["complete"], false);
}

#[test]
fn synthetic_inconsistent_and_disabled_transfers_never_authorize_entry() {
    for page in [
        LIST.replace("moocId=11", "moocId=12"),
        LIST.replace("classId%3D22", "classId%3D23"),
        LIST.replace("examId%3D33", "examId%3D33%26examId%3D88"),
        LIST.replace("', '0')", "', '1')"),
        LIST.replace(
            "/exam-ans/mycourse/",
            "https://example.invalid/exam-ans/mycourse/",
        ),
        LIST.replace("examnotes", "unknown"),
        LIST.replace("go('", "bogus('"),
        LIST.replace("<a class", "<a hidden class"),
    ] {
        assert_eq!(single(&page)["can_open"], false);
    }
}

#[test]
fn synthetic_unknown_states_cannot_start_and_hidden_marks_are_not_published() {
    for variant in [
        LIST.replace("进行中", "状态变化"),
        LIST.replace(">未交<", ">待核实<"),
        LIST.replace("未设置终端", "需人脸核验"),
    ] {
        assert_eq!(single(&variant)["can_open"], false);
    }
    let scored = LIST
        .replace("未交", "已交卷")
        .replace("开始考试", "查看试卷")
        .replace("%2Fexamcode%2Fexamnotes", "%2Flook")
        .replace("---", "<span hidden>80</span>0分");
    let record = single(&scored);
    assert_eq!(record["exam_key"], single(LIST)["exam_key"]);
    assert_eq!(record["score"], "0分");
    assert_eq!(record["can_review"], true);
    assert_eq!(record["can_open"], false);
    assert_eq!(
        single(&scored.replace("0分", "<span aria-hidden='true'>0分</span>"))["score"],
        ""
    );
}
