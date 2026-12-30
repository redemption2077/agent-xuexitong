//! Synthetic DOM only. The test browser blocks hostname resolution and never leaves about:blank.
use super::*;
fn run(b: &mut Browser, url: &str, args: Value) -> Value {
    let script = format!(
        "x=>((location)=>({DRIVER})(x))(new URL('https://mooc1-api.chaoxing.com/exam-ans/{url}'))"
    );
    b.eval(&script, args).unwrap()
}
fn set(b: &mut Browser, html: &str) {
    b.eval("s=>{document.body.innerHTML=s;return true}", json!(html))
        .unwrap();
}
fn inspect(b: &mut Browser, url: &str) -> Value {
    run(
        b,
        url,
        json!({"op":"inspect","uid":"101","exam":"离线试卷"}),
    )
}
fn perform(b: &mut Browser, url: &str, read: &Value, op: Value) -> Value {
    let page: Page = serde_json::from_value(read["page"].clone()).unwrap();
    run(
        b,
        url,
        json!({"op":"perform","uid":"101","exam":"离线试卷","identity":read["identity"],"operation":op,"expected":page}),
    )
}
#[test]
#[ignore = "Private Chromium with synthetic, offline exercise and attachment controls"]
fn material_parts_are_independent_and_an_image_requires_a_visible_upload() {
    let mut b = Browser::launch(false).unwrap();
    let path = "mooc2/exam/preview";
    set(
        &mut b,
        r#"
        <h1 class="examTitle">离线试卷</h1>
        <input type="hidden" id="userId" value="101">
        <input type="hidden" name="questionCount" value="2">
        <section class="questionLi" data=400 typename="阅读理解">
         <h3 class="mark_name">阅读以下材料 <img id="synthetic" width=40 height=40 alt="材料图"></h3>
         <div class="reading_answer" typename="单选题"><h4 class="questionStem">子题一</h4>
           <label><input name="a" value="A" type=radio>甲</label>
           <label><input name="a" value="B" type=radio>乙</label></div>
         <div class="reading_answer" typename="多选题"><h4 class="questionStem">子题二</h4>
           <label><input value="A" type=checkbox>甲</label>
           <label><input value="B" type=checkbox>乙</label></div>
        </section>
        <section class="questionLi" data=500 typename=简答题>
          <h3 class=mark_name>说明<input type=file accept="image/png" onchange="window.decoy=true"></h3>
          <div class=stem_answer><textarea></textarea>
            <input id="use" type=file accept="image/png" onchange="window.sent=(window.sent||0)+1;const span=document.createElement('span');span.className='attachment';span.textContent='已添加';this.parentElement.append(span)">
          </div>
        </section>
        <button onclick="window.submitTouched=true">交卷</button>
    "#,
    );
    b.eval(r#"()=>{const img=document.getElementById('synthetic');Object.defineProperty(img,'currentSrc',{value:'https://image.chaoxing.com/star3/lesson.png?token=private'});return true}"#,Value::Null).unwrap();
    let data = inspect(&mut b, path);
    let q = &data["page"]["questions"];
    assert_eq!(q[0]["kind"], "compound", "{data}");
    assert_eq!(q[0]["images"][0]["name"], "材料图");
    assert_eq!(q[0]["children"][0]["id"], "400.1");
    assert_eq!(q[1]["upload"], json!(["image/png"]));
    let change = json!({"op":"save","input":{"400.1":"B","400.2":["A","B"]}});
    assert_eq!(perform(&mut b, path, &data, change)["result"], "filled");
    let fresh = inspect(&mut b, path);
    let parts = &fresh["page"]["questions"][0]["children"];
    assert_eq!(parts[0]["answer"], "B");
    assert_eq!(parts[1]["answer"], json!(["A", "B"]));
    let image = crate::exam::demo::swatches().unwrap();
    let encoded = string(&image["base64"]);
    use base64::Engine as _;
    let len = base64::engine::general_purpose::STANDARD
        .decode(&encoded)
        .unwrap()
        .len();
    let input = json!({"op":"image","input":{"question_id":"500","name":"drawing.png","mime":"image/png","bytes":len,"encoded":encoded}});
    let result = perform(&mut b, path, &fresh, input.clone());
    assert_eq!(result["result"], "image_selected");
    assert_eq!(perform(&mut b, path, &fresh, input)["result"], "stale");
    assert_eq!(b.eval("()=>[window.sent,!!window.decoy,!!window.submitTouched,document.getElementById('use').files[0].name]",Value::Null).unwrap(),json!([1,false,false,"drawing.png"]));
    let q = &inspect(&mut b, path)["page"]["questions"][1];
    assert_eq!(q["answer_media"], true);
    assert_eq!(q["upload"], json!([]));
}

#[test]
#[ignore = "Private Chromium with offline marking and permission fixtures"]
fn only_released_marking_is_returned_and_review_never_enters_an_exam() {
    let mut b = Browser::launch(false).unwrap();
    set(
        &mut b,
        r#"<table><tr class=dataTr><td>1</td><td>离线试卷</td><td>2026-11-25 10:00 至 2026-11-25 13:00</td><td>60</td><td>已结束</td><td>已交卷</td><td>0分</td><td>在线</td>
    <td><button onclick="window.started=true">开始考试</button><button onclick="window.opened=true">查看试卷</button></td></tr></table>"#,
    );
    let row = json!({"name":"离线试卷","start":"2026-11-25T10:00:00","end":"2026-11-25T13:00:00",
        "durationMin":"60","status":"已结束","answer":"已交卷","mode":"在线","review_only":true});
    let entry = format!("x=>((location)=>({ENTRY})(x))(new URL('{LIST}'))");
    assert_eq!(b.eval(&entry, row).unwrap()["clicked"], true);
    assert_eq!(
        b.eval("()=>[window.opened,!!window.started]", Value::Null)
            .unwrap(),
        json!([true, false])
    );
    set(
        &mut b,
        r#"<h1 class=examTitle>离线试卷</h1><input type=hidden name=userId value=101><div class=totalScore>0 分</div>
        <button onclick="window.details=true">查看试卷详情</button><button onclick="window.started=true">开始考试</button>"#,
    );
    let look = "exam/test/look?examId=50&examAnswerId=51";
    let summary = inspect(&mut b, look);
    assert_eq!(summary["page"]["report"]["score"], "0 分");
    assert_eq!(
        perform(&mut b, look, &summary, json!({"op":"review"}))["result"],
        "clicked"
    );
    assert_eq!(
        b.eval("()=>[window.details,!!window.started]", Value::Null)
            .unwrap(),
        json!([true, false])
    );
    set(
        &mut b,
        r#"
        <h1 class=examTitle>离线试卷</h1><input type=hidden name=userId value=101>
        <section class=questionLi data=37>
         <h3 class=mark_name><span class=colorShallow>单选题</span>选择一项</h3>
         <ul class=qtDetail><li>A. 甲</li><li>B. 乙</li></ul>
         <div class=mark_answer><span class=stuAnswerContent>B</span>
         <span class=rightAnswerContent style="display:none">未公开参考答案</span>
         <span class=teacherComment>请检查题干</span><span class=mark_score>0分</span>
         <div class=analysisContent>先读题干</div></div>
         <input type=hidden name=correctAnswer value="不可见答案">
        </section><button onclick="window.started=true">继续考试</button>
    "#,
    );
    let path = "exam/test/reVersionPaperMarkContentNew?examId=50&examAnswerId=51";
    let view = inspect(&mut b, path);
    let feedback = &view["page"]["questions"][0]["feedback"];
    assert_eq!(view["page"]["phase"], "submitted");
    assert_eq!(feedback["mine"], "B");
    assert_eq!(feedback["analysis"], "先读题干");
    assert_eq!(feedback["score"], "0分");
    assert_eq!(feedback["reference"], "");
    assert!(!view.to_string().contains("不可见答案"));
    assert_eq!(
        perform(&mut b, path, &view, json!({"op":"start"}))["result"],
        "blocked"
    );
    b.eval(
        "()=>{document.querySelector('.rightAnswerContent').style.display='inline';return true}",
        Value::Null,
    )
    .unwrap();
    assert_eq!(
        inspect(&mut b, path)["page"]["questions"][0]["feedback"]["reference"],
        "未公开参考答案"
    );
    b.eval("()=>{document.body.insertAdjacentHTML('afterbegin','<div class=verify-mask>需要验证</div>');return true}",Value::Null).unwrap();
    let blocked = inspect(&mut b, path);
    assert_eq!(blocked["page"]["phase"], "needs_user");
    assert!(blocked["page"]["report"].is_null());
    assert_eq!(blocked["page"]["questions"], json!([]));
}

#[test]
#[ignore = "Private Chromium with a redacted list row and a local click counter"]
fn real_redacted_entry_requires_the_same_transfer_and_visible_action() {
    use crate::exam::list_tests::{LIST, single};
    let script = format!(
        "x=>((location)=>({ENTRY})(x))(new URL('https://mooc1-api.chaoxing.com/exam-ans/exam/test/examcode/examlist'))"
    );
    let mut b = Browser::launch(false).unwrap();
    let row = single(LIST);
    b.eval(
        "()=>{window.n=0;window.go=()=>{window.n++};return true}",
        Value::Null,
    )
    .unwrap();
    for page in [
        LIST.replace("examId%3D33", "examId%3D44"),
        LIST.replace("clazzid=22", "clazzid=55"),
        LIST.replace("', '0')", "', '1')"),
        LIST.replace("进行中", "已结束"),
        LIST.replace("<td>未交", "<td>已交"),
        LIST.replace("<a class", "<a style='display:none' class"),
        LIST.replace("go('", "other('"),
        format!("{LIST}{LIST}"),
    ] {
        set(&mut b, &page);
        assert_eq!(b.eval(&script, row.clone()).unwrap()["clicked"], false);
    }
    set(&mut b, &LIST.replace("剩余2小时", "剩余59分钟"));
    assert_eq!(b.eval(&script, row).unwrap()["clicked"], true);
    assert_eq!(b.eval("()=>window.n", Value::Null).unwrap(), 1);
}

#[test]
#[ignore = "SYNTHETIC: the first opened page must still belong to the selected class and exam"]
fn wrong_first_page_cannot_be_bound_to_the_list_target() {
    let mut b = Browser::launch(false).unwrap();
    let args = json!({"op":"inspect","exam":"样例练习","uid":"101","target":{"exam":"33","course":"11:22"}});
    let path = "exam/test/examcode/examnotes";
    let ok = "<input type=hidden id=examId value=33><input type=hidden id=classId value=22><input type=hidden id=courseId value=11><button>开始考试</button>";
    set(&mut b, ok);
    assert_eq!(
        run(&mut b, path, args.clone())["page"]["phase"],
        "instructions"
    );
    for id in ["11", "22", "33"] {
        set(&mut b, &ok.replace(id, "55"));
        assert_eq!(run(&mut b, path, args.clone())["code"], "TARGET_CHANGED");
    }
}

#[test]
#[ignore = "Private Chromium with redacted accessibility labels and synthetic markup"]
fn cover_consent_is_a_personal_step_even_when_start_is_visible() {
    // REAL_REDACTED: the visible student cover had a radio labelled 我已阅读并同意,
    // an exam name table and an enabled 进入考试 link. HTML variants are SYNTHETIC.
    let mut b = Browser::launch(false).unwrap();
    let url = "exam/test/examcode/examnotes?examId=33";
    let cover = |control: &str| {
        format!(
            r#"<table><tr><td>考试名称</td><td>离线试卷</td></tr></table>
        <p>示例说明</p>{control}<button onclick="window.started=true">进入考试</button>"#
        )
    };
    for control in [
        r#"<label><input type=radio>我已阅读并同意</label>"#,
        r#"<input type=radio id=ack><label for=ack>我已阅读并同意</label>"#,
        r#"<span role=radio aria-label="我已阅读并同意" aria-checked=false>确认</span>"#,
        r#"<a role=checkbox aria-checked=false>我已阅读并同意</a>"#,
        r#"<span>我已阅读并同意</span>"#,
    ] {
        set(&mut b, &cover(control));
        let state = inspect(&mut b, url);
        assert_eq!(state["page"]["phase"], "needs_user", "{control}");
        assert_eq!(state["page"]["can_start"], false);
        assert_eq!(
            b.eval(
                "()=>!!window.started||!!document.querySelector('input:checked')",
                Value::Null
            )
            .unwrap(),
            false
        );
    }
    for control in [
        r#"<label><input type=radio checked>我已阅读并同意</label>"#,
        r#"<span role=radio aria-label="我已阅读并同意" aria-checked=true>确认</span>"#,
    ] {
        set(&mut b, &cover(control));
        let state = inspect(&mut b, url);
        assert_eq!(state["page"]["phase"], "instructions");
        assert_eq!(state["page"]["can_start"], true);
        assert_eq!(b.eval("()=>!!window.started", Value::Null).unwrap(), false);
    }
    let wrong = cover("").replace("离线试卷", "其他考试");
    set(&mut b, &wrong);
    assert_eq!(inspect(&mut b, url)["code"], "TARGET_CHANGED");
}

// REAL_REDACTED: desktop single-question and overview layouts use different
// URL parameter names for the same record. The first heading is visually
// displayed even though the whole H3 is excluded from the accessibility tree.
// Synthetic text, counts and identifiers. No links, scripts or answers copied.
const DESKTOP_QUESTION: &str = r#"<div id="fanyaMarking" class="FullfanyaMarking TiMu">
<div id="tabMarkingLeft" class="marking_left_280"><div class="padlr24">
<h2 class="h2_subject">离线试卷</h2><div class="mark_timeDiv">82' 09''</div>
<div class="mark_info">题量: 3 满分: 4.0</div></div></div>
<div class="marking_content"><div class="mark_table">
<div class="whiteDiv questionLi singleQuesId ans-cc mainhet" data="71">
<div class="noSplitBx"><div class="splitS-left"><h2 class="type_tit">一、单选题</h2>
<h3 class="mark_name colorDeep" tabindex="0" aria-hidden="true">1.
<span class="colorShallow">(单选题, 1 分)</span>
<div class="stemText selectable-text" data="71">选出<b>示例</b>。<span hidden>不展示</span></div></h3></div>
<div class="splitS-right"><form id="submitTest">
<input type=hidden name="userId" value="101"><input type=hidden name="testUserRelationId" value="22">
<input type=hidden name="typeName71" value="单选题"><input type=hidden name="answer71" value="C">
<div class="stem_answer"><div class="answerBg singleoption" role="radio">
<span class="num_option check_answer" data="C" qid="71">A</span><div class="answer_p">示例</div></div>
<div class="answerBg singleoption" role="radio"><span class=num_option data="A" qid="71">B</span><div class=answer_p>其他</div></div></div>
</form></div></div>
<div class="nextDiv"><a class="jb_btn examQuestionNav" href="javascript:;">下一题</a></div></div></div></div>
<div id=rightHeight><div id=topicNumberScroll>
<ul class="topicNumber_list"><li class="current active" data-asq="71">1</li><li data-asq="72">2</li></ul>
<ul class="topicNumber_list"><li data-asq="81">1</li></ul>
</div></div></div>"#;
const SINGLE_PATH: &str = "exam/test/reVersionTestStartNew?courseId=1&classId=2&tId=11&id=22";
const PREVIEW_PATH: &str =
    "mooc2/exam/preview?courseId=1&classId=2&examRelationId=11&examRelationAnswerId=22";

#[test]
#[ignore = "REAL_REDACTED: section numbering, different route aliases, and visual stem"]
fn live_layouts_bind_question_sheet_header_and_attempt() {
    let mut b = Browser::launch(false).unwrap();
    set(&mut b, DESKTOP_QUESTION);
    let data = inspect(&mut b, SINGLE_PATH);
    let p = &data["page"];
    assert_eq!(p["questions"][0]["kind"], "single");
    assert_eq!(p["questions"][0]["stem"], "选出示例。");
    assert_eq!(p["questions"][0]["answer"], "A");
    assert_eq!(p["remaining"], "82' 09''");
    assert_eq!(p["navigation"], json!(["next"]));
    assert_eq!(p["total"], 3);
    assert_eq!(p["sheet"][2]["number"], 3);
    assert_eq!(
        p["sheet"][2]["position"],
        json!({"question_id":"81","section":2,"ordinal":1})
    );
    assert_eq!(p["sheet"][0]["answered"], true);
    assert_eq!(data["identity"], r#"["11","22"]"#);
    let preview = DESKTOP_QUESTION
        .replace("data-asq=\"", "id=\"answerSheet")
        .replace("id=\"tabMarkingLeft\"", "")
        .replace("aria-hidden=\"true\"", "")
        .replace("<div class=\"nextDiv\">", "<div>")
        .replace("class=\"jb_btn examQuestionNav\"", "class=\"ordinary\"");
    let header = "<div class='subNav top-subNav'><a class='subBack fl' href='javascript:;'>返回</a><div class='sub-button'><a class='completeBtn'>交卷</a></div></div>";
    set(&mut b, &format!("{header}{preview}"));
    let view = inspect(&mut b, PREVIEW_PATH);
    assert_eq!(view["identity"], data["identity"]);
    assert_eq!(view["page"]["navigation"], json!(["back"]));
    assert_eq!(view["page"]["can_submit"], true);
    assert_eq!(view["page"]["sheet"], p["sheet"]);
}

#[test]
#[ignore = "SYNTHETIC: collisions, hidden headings and false navigation"]
fn exam_layout_rejects_wrong_sheet_and_unrelated_navigation() {
    let mut b = Browser::launch(false).unwrap();
    for bad in [
        DESKTOP_QUESTION.replace("data-asq=\"81\"", "data-asq=\"72\""),
        DESKTOP_QUESTION.replace("data-asq=\"71\"", "data-asq=\"70\""),
        DESKTOP_QUESTION.replace("题量: 3", "题量: 4"),
        DESKTOP_QUESTION.replace("data-asq=\"81\">1", "data-asq=\"81\">2"),
    ] {
        set(&mut b, &bad);
        assert_eq!(inspect(&mut b, SINGLE_PATH)["code"], "EXAM_STRUCTURE");
    }
    for bad in [
        DESKTOP_QUESTION.replace("<h3 ", "<h3 hidden "),
        DESKTOP_QUESTION.replace(
            "class=\"stemText",
            "style=\"display:none\" class=\"stemText",
        ),
    ] {
        set(&mut b, &bad);
        assert_eq!(
            inspect(&mut b, SINGLE_PATH)["page"]["questions"][0]["kind"],
            "unsupported"
        );
    }
    set(
        &mut b,
        &DESKTOP_QUESTION.replace("class=\"nextDiv\"", "class=\"mark_name\""),
    );
    assert_eq!(
        inspect(&mut b, SINGLE_PATH)["page"]["navigation"],
        json!([])
    );
    set(
        &mut b,
        &DESKTOP_QUESTION.replace("value=\"22\"", "value=\"44\""),
    );
    assert_eq!(inspect(&mut b, SINGLE_PATH)["code"], "TARGET_CHANGED");
}

#[test]
#[ignore = "Visible prompts observed during the real flow; synthetic markup, no challenge material"]
fn entry_dialog_or_visible_verification_never_implies_started() {
    let mut b = Browser::launch(false).unwrap();
    for text in ["确认进入考试？", "请完成安全验证"] {
        set(
            &mut b,
            &format!(
                r#"<button>进入考试</button><div role="alertdialog" class="maskDiv">{text}<button>进入考试</button><button>取消</button></div>"#
            ),
        );
        let page = inspect(&mut b, "exam/test/examcode/examnotes?examId=11");
        assert_eq!(page["page"]["can_start"], false);
        assert_eq!(page["page"]["phase"], "needs_user");
        assert!(
            string(&page["page"]["notice"]).contains(if text.contains("验证") {
                "验证"
            } else {
                "确认"
            })
        );
    }
}

#[test]
#[ignore = "REAL_REDACTED: visual agreement icon, section card, and timer during navigation"]
fn student_preview_visible_card_and_covered_current_answer() {
    let mut b = Browser::launch(false).unwrap();
    let cover = "exam/test/examcode/examnotes?examId=11";
    set(
        &mut b,
        r#"<div class="face_agreement" tabindex="0" role="radio"><i class="agree_check agree_checked">✓</i><span>我已阅读并同意</span></div><a href="javascript:;">进入考试</a>"#,
    );
    assert_eq!(inspect(&mut b, cover)["page"]["can_start"], true);
    b.eval(
        "()=>{document.querySelector('i').classList.remove('agree_checked');return true}",
        Value::Null,
    )
    .unwrap();
    assert_eq!(inspect(&mut b, cover)["page"]["can_start"], false);
    let preview = DESKTOP_QUESTION
        .replace("data-asq=\"", "id=\"answerSheet")
        .replace("id=rightHeight", "id=rightHeight aria-hidden=true")
        .replace(
            "id=topicNumberScroll",
            "id=topicNumberScroll aria-hidden=true",
        )
        .replace("aria-hidden=\"true\"", "");
    let preview = format!("<input type=hidden name=remainTime value=0>{preview}");
    set(&mut b, &preview);
    let v = inspect(&mut b, PREVIEW_PATH);
    assert_eq!(v["page"]["phase"], "answering");
    assert_eq!(v["page"]["sheet"].as_array().unwrap().len(), 3);
    set(
        &mut b,
        &preview.replace(
            "id=topicNumberScroll",
            "id=topicNumberScroll style='display:none'",
        ),
    );
    assert_eq!(inspect(&mut b, PREVIEW_PATH)["code"], "EXAM_STRUCTURE");
    set(
        &mut b,
        &DESKTOP_QUESTION.replace("current active", "current"),
    );
    let v = inspect(&mut b, SINGLE_PATH);
    assert_eq!(v["page"]["sheet"][0]["answered"], true);
    set(
        &mut b,
        &DESKTOP_QUESTION
            .replace("current active", "current")
            .replace("check_answer", "")
            .replace("value=\"C\"", "value=\"\""),
    );
    assert_eq!(
        inspect(&mut b, SINGLE_PATH)["page"]["sheet"][0]["answered"],
        false
    );
}

// SYNTHETIC: reproduce the contradiction observed on an edited desktop
// question. The selected glyph changed immediately but accessibility still
// reported the original radio. A fresh page was the only persistence check.
#[test]
#[ignore = "Local click and readback with a stale radio accessibility state"]
fn edited_radio_is_not_two_answers_or_a_server_receipt() {
    let mut b = Browser::launch(false).unwrap();
    let html=DESKTOP_QUESTION.replacen(r#"role="radio""#,r#"role="radio" aria-checked="true""#,1)
        .replace(r#"<div class="answerBg singleoption" role="radio">"#,
          r#"<div class="answerBg singleoption" role="radio" onclick="document.querySelector('.check_answer').classList.remove('check_answer');this.querySelector('span').classList.add('check_answer');document.querySelector('[name=answer71]').value='A'">"#);
    set(&mut b, &html);
    let state = inspect(&mut b, SINGLE_PATH);
    assert_eq!(state["page"]["questions"][0]["answer"], "A");
    let changed = perform(
        &mut b,
        SINGLE_PATH,
        &state,
        json!({"op":"save","input":{"71":"B"}}),
    );
    assert_eq!(changed["result"], "filled");
    let after = inspect(&mut b, SINGLE_PATH);
    assert_eq!(after["page"]["questions"][0]["answer"], "B");
    assert_eq!(after["page"]["questions"][0]["kind"], "single");
    set(&mut b, &html);
    assert_eq!(
        inspect(&mut b, SINGLE_PATH)["page"]["questions"][0]["answer"],
        "A"
    );
}

#[test]
#[ignore = "REAL_REDACTED status form and review caption with SYNTHETIC targets"]
fn filtered_review_never_selects_retake_or_an_untrusted_form() {
    use crate::exam::list_tests::{FORM, LIST as ROW, single};
    let mut b = Browser::launch(false).unwrap();
    let script = format!("x=>((location)=>({ENTRY})(x))(new URL('{LIST}'))");
    let page = ROW
        .replace(">未交<", ">待批阅<")
        .replace("开始考试", "查看");
    let mut row = single(&page);
    row["review_only"] = json!(true);
    let filter = json!({"_search":"apply","name":row["name"]});
    set(&mut b, &format!("{FORM}{page}"));
    b.eval("()=>{window.found=0;window.forms=0;window.go=()=>window.found++;document.querySelector('form').onsubmit=e=>{e.preventDefault();window.forms++};return true}",Value::Null).unwrap();
    assert_eq!(b.eval(&script, filter.clone()).unwrap()["searching"], true);
    assert_eq!(
        b.eval(&script, json!({"_search":"check","name":row["name"]}))
            .unwrap()["ready"],
        true
    );
    assert_eq!(b.eval(&script, row.clone()).unwrap()["clicked"], true);
    set(
        &mut b,
        &format!(
            "{}{}",
            FORM.replace("/exam-ans/exam/test/examcode/examlist", "/exam-ans/other"),
            page.replace("查看", "重考")
        ),
    );
    assert_eq!(b.eval(&script, filter).unwrap()["clicked"], false);
    assert_eq!(b.eval(&script, row).unwrap()["clicked"], false);
    assert_eq!(
        b.eval("()=>[window.found,window.forms]", Value::Null)
            .unwrap(),
        json!([1, 1])
    );
}

// REAL_REDACTED. All marks and identifiers changed. The results link uses
// the student course transfer wrapper, not a direct link to the detail page.
#[test]
#[ignore = "Private Chromium: independently released result and marking surfaces"]
fn recorded_objective_score_is_not_a_final_grade_or_permission_to_retake() {
    let mut b = Browser::launch(false).unwrap();
    let result = r#"<main class="result_Main">
    <h2 class="result_number">本次客观题成绩 <span>12.5</span> 分</h2>
    <div class="result_gray_div"><p>提交时间：<span>2026-03-12 09:35</span></p>
    <p>考试用时：<span>15</span> 分钟</p><p>提交方式：学生交卷</p></div>
    <a href="javascript:;">重考</a>
    <p><a class="btnBlue" href="/exam-ans/mycourse/transfer?moocId=1&amp;clazzid=2&amp;ut=s&amp;refer=%2Fexam-ans%2Fexam%2Ftest%2FreVersionPaperMarkContentNew%3FcourseId%3D1%26classId%3D2%26id%3D22">查看试卷详情</a></p></main>"#;
    let route = "exam/test/look?courseId=1&classId=2&examId=11&examAnswerId=22";
    set(&mut b, result);
    let read = inspect(&mut b, route);
    let r = &read["page"]["report"];
    assert_eq!(r["objective_score"], "12.5");
    assert_eq!(r["score"], "");
    assert_eq!(r["submitted_at"], "2026-03-12 09:35");
    assert_eq!(r["duration_minutes"], 15);
    assert_eq!(r["submission_method"], "学生交卷");
    assert_eq!(r["can_review"], true);
    for forbidden in [
        result.replace("id%3D22", "id%3D23"),
        result.replace("clazzid=2", "clazzid=5"),
        result.replace("courseId%3D1", "courseId%3D3"),
        result.replace("id%3D22", "id%3D22%26id%3D99"),
        result.replace("reVersionPaperMarkContentNew", "reVersionTestStartNew"),
        result.replace("查看试卷详情", "重考"),
        result.replace("<p><a ", "<p hidden><a "),
    ] {
        set(&mut b, &forbidden);
        assert_eq!(
            inspect(&mut b, route)["page"]["report"]["can_review"],
            false
        );
    }
    let page = r#"<input type=hidden name=examId value=11><div class="detailsHead"><h2 class="mark_title">离线试卷</h2><span class="resultNum">待批阅</span></div>
      <div class="mark_table"><div class="marBom60 questionLi scroll_71">
        <div class="aiArea"><div class="aiAreaContent">
        <h3 class="mark_name colorDeep">1.<span class="colorShallow">填空题</span><span class=qtContent>示例</span></h3>
        <div class=mark_answer><dl class="mark_fill"><dt>我的答案:</dt>
        <dd><span class="answer_span">(1)</span><div class="selectable-text stuAnswerContent">甲</div></dd>
        <dd><span class="answer_span">(2)</span><div class="selectable-text stuAnswerContent">乙</div></dd></dl>
        <dd class="rightAnswerContent" hidden>未公布</dd><div class="analysisDiv"><span class="qtAnalysis">可见说明</span></div></div>
        </div></div>
      </div></div>"#;
    set(&mut b, page);
    let after = inspect(
        &mut b,
        "exam/test/reVersionPaperMarkContentNew?courseId=1&classId=2&id=22",
    );
    assert_eq!(after["identity"], read["identity"]);
    assert_eq!(after["page"]["questions"][0]["id"], "71");
    assert_eq!(after["page"]["questions"][0]["stem"], "示例");
    assert_eq!(
        after["page"]["questions"][0]["feedback"]["mine_parts"],
        json!(["甲", "乙"])
    );
    assert_eq!(after["page"]["questions"][0]["feedback"]["reference"], "");
    assert!(!after.to_string().contains("未公布"));
    assert_eq!(after["page"]["report"]["grading"], "pending");
}

#[test]
#[ignore = "REAL_REDACTED option prefixes; SYNTHETIC hidden fragments, disabled review and invalid URLs"]
fn review_option_body_and_visibility_have_independent_evidence() {
    let mut b = Browser::launch(false).unwrap();
    let path = "exam/test/reVersionPaperMarkContentNew?courseId=1&classId=2&examId=11&id=22";
    set(
        &mut b,
        r#"<div class=questionLi data=77>
      <h3 class=mark_name><span class=colorShallow>单选题</span><span class=qtContent>测试</span></h3>
      <ul class=qtDetail><li>A. 甲</li><li>B. A. 作者</li><li>C. <span class=optionContent>C. 内容</span></li></ul>
      <div class=mark_answer><span class=stuAnswerContent>B</span>
      <span class=rightAnswerContent><span style="opacity:0">隐藏一</span><b aria-hidden=true>隐藏二</b>未公布</span></div>
      </div><div class=totalScore><span aria-hidden=true>隐藏三</span>0 分</div>"#,
    );
    let page = &inspect(&mut b, path)["page"];
    let q = &page["questions"][0];
    assert_eq!(q["options"][0]["text"], "甲");
    assert_eq!(q["options"][1]["text"], "A. 作者");
    assert_eq!(q["options"][2]["text"], "C. 内容");
    assert_eq!(q["feedback"]["mine"], "B");
    assert_eq!(q["feedback"]["reference"], "未公布");
    assert_eq!(page["report"]["score"], "0 分");
    assert!(!page.to_string().contains("隐藏"));
    for href in [
        "https://[",
        "/exam-ans/exam/test/reVersionPaperMarkContentNew?ID=99",
        "/exam-ans/exam/test/reVersionPaperMarkContentNew?id=22&amp;ClassId=99",
    ] {
        set(&mut b, &format!("<a href='{href}'>查看试卷详情</a>"));
        let look = "exam/test/look?courseId=1&classId=2&examId=11&examAnswerId=22";
        assert_eq!(inspect(&mut b, look)["page"]["report"]["can_review"], false);
    }
    set(&mut b, "<h2>无权查看</h2>");
    let denied = inspect(&mut b, "exam/test/look");
    assert_ne!(denied["page"]["phase"], "submitted");
    assert!(denied["page"]["report"].is_null());
}

// REAL_REDACTED search and list markup; SYNTHETIC redirects and stale form.
#[test]
#[ignore = "Local student exam list, with two main-frame loads as in a mobile host"]
fn native_review_filters_once_before_the_only_eligible_click() {
    use crate::exam::{
        list_tests::{FORM, LIST as ROW, single},
        native,
    };
    let mut b = Browser::launch(false).unwrap();
    let entry = ROW
        .replace(">未交<", ">待批阅<")
        .replace("开始考试", "查看");
    let mut row = single(&entry);
    row["review_only"] = json!(true);
    let evaluate = |b: &mut Browser, code: String| {
        b.eval(
            &format!("()=>((location)=>({code}))(new URL('{LIST}'))"),
            Value::Null,
        )
        .unwrap()
    };
    set(&mut b, &format!("{FORM}{entry}"));
    b.eval("()=>{window.found=0;window.forms=0;window.go=()=>window.found++;document.querySelector('form').onsubmit=e=>{e.preventDefault();window.forms++};return true}",Value::Null).unwrap();
    let result = evaluate(&mut b, native::entry(&row));
    assert_eq!(result["searching"], true);
    assert_eq!(
        b.eval("()=>[window.found,window.forms]", Value::Null)
            .unwrap(),
        json!([0, 1])
    );
    assert_eq!(
        evaluate(&mut b, native::filtered_entry(&row))["clicked"],
        true
    );
    set(&mut b, &format!("{FORM}{entry}"));
    assert_eq!(
        evaluate(&mut b, native::filtered_entry(&row))["clicked"],
        false
    );
    assert_eq!(
        b.eval("()=>[window.found,window.forms]", Value::Null)
            .unwrap(),
        json!([1, 1])
    );
}

// REAL_REDACTED. The official summary and marked paper switched to two
// different score labels after publication. Values and target IDs replaced.
#[test]
#[ignore = "Private Chromium, published review controls without network requests"]
fn published_grade_separates_attempt_final_and_retake_labels() {
    let mut b = Browser::launch(false).unwrap();
    let look = "exam/test/look?courseId=1&classId=2&examId=11&examAnswerId=22";
    let detail = "exam/test/reVersionPaperMarkContentNew?courseId=1&classId=2&id=22";
    let html = r#"<main class="result_Main">
      <h2 class="result_number">本次成绩 <b>0</b> 分</h2>
      <div class="last_number">最终成绩 <b>17.5</b> 分</div>
      <div class="Retake">本次考试允许重考<span>2</span>次，已重考<span>1</span>次
          <a href="javascript:;" onclick="window.restarted=true">重考</a></div>
      </main>"#;
    set(&mut b, html);
    let page = inspect(&mut b, look);
    let record = &page["page"]["report"];
    assert_eq!(record["attempt_score"], "0");
    assert_eq!(record["final_score"], "17.5");
    assert_eq!(record["score"], "17.5 分");
    assert!(record["objective_score"].is_null());
    assert_eq!(record["retakes_allowed"], 2);
    assert_eq!(record["retakes_used"], 1);
    assert_eq!(record["can_review"], false);
    assert_eq!(
        perform(&mut b, look, &page, json!({"op":"review"}))["result"],
        "blocked"
    );
    assert_eq!(
        b.eval("()=>!!window.restarted", Value::Null).unwrap(),
        false
    );
    let marked = r#"<input type="hidden" name="examId" value="11">
      <header class="detailsHead"><div class="rightPosition">
        <div class="Finalresult"><span>最终成绩 <i>17.5</i> 分<div class="ranktips" hidden>排名</div></span></div>
        <div class="AnswerCard"><span class="achievement">本次成绩 <i>0</i>分</span></div>
      </div></header>
      <section class="questionLi scroll_71">
         <h3 class=mark_name><span class=colorShallow>简答题</span><span class=qtContent>练习题</span></h3>
         <div class=mark_answer><div class=mark_score><div class="totalScore fr"><i>0</i>分</div></div></div>
      </section>"#;
    set(&mut b, marked);
    let submitted = inspect(&mut b, detail);
    let r = &submitted["page"]["report"];
    assert_eq!(r["attempt_score"], record["attempt_score"]);
    assert_eq!(r["final_score"], record["final_score"]);
    assert!(r["retakes_used"].is_null());
    assert_eq!(
        submitted["page"]["questions"][0]["feedback"]["score"],
        "0分"
    );
    // SYNTHETIC. The previous best may be released while the current
    // paper is still pending. Unknown retake counts are never a permission.
    let partial = html
        .replace("本次成绩", "本次客观题成绩")
        .replace("已重考<span>1", "已重考<span>9");
    set(&mut b, &partial);
    let view = inspect(&mut b, look);
    let r = &view["page"]["report"];
    assert_eq!(r["objective_score"], "0");
    assert_eq!(r["final_score"], "17.5");
    assert!(r["attempt_score"].is_null());
    assert!(r["retakes_allowed"].is_null() && r["retakes_used"].is_null());
    for blocked in [
        html.replace("class=\"last_number\"", "class=\"last_number\" hidden"),
        html.replace("最终成绩", "考核规则"),
        html.replace("17.5", "<span aria-hidden=true>17.5</span>"),
        html.replace(
            "</main>",
            "<div class=last_number>最终成绩 20 分</div></main>",
        ),
    ] {
        set(&mut b, &blocked);
        let state = inspect(&mut b, look);
        let r = &state["page"]["report"];
        assert_eq!(r["score"], "");
        assert!(r["final_score"].is_null());
        assert_eq!(r["attempt_score"], "0");
    }
}
