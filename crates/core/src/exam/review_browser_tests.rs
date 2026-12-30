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
    use crate::feeds::exam_list_tests::{LIST, single};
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
