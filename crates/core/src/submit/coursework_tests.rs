use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

fn get(c: &Core, tool: &str, args: Value) -> Value {
    let r = c.call(tool, args);
    assert_eq!(r["ok"], true, "{tool} {r}");
    r["data"].clone()
}
fn confirm(c: &Core, plan: &Value) -> Value {
    get(
        c,
        "confirm",
        json!({"ticket":plan["ticket"],"target":plan["target"]}),
    )
}
fn open(c: &Core) -> Value {
    get(
        c,
        "assignment",
        json!({"course":"12:22","work_id":"82","open_form":true}),
    )
}
fn plan_input(d: &Value) -> Value {
    json!({"course":"12:22","work_id":"82","mode":"submit","revision":d["revision"],
        "answers":{"71.1":"A","71.2":"对","72":["灯","蛙鸣"],"73":"灯熄了，声音仍在。"}})
}

#[test]
fn compound_choice_values_and_partial_draft_preserve_previous_answers() {
    let (c, w) = Core::simulated().unwrap();
    let cover = get(&c, "assignment", json!({"course":"12:22","work_id":"82"}));
    assert_eq!(cover["writable"], false);
    assert_eq!(cover["can_start"], true);
    assert_eq!(cover["questions"], json!([]));
    let d = open(&c);
    assert_eq!(d["writable"], true, "{d}");
    assert_eq!(d["questions"].as_array().unwrap().len(), 4);
    assert_eq!(d["questions"][0]["options"], json!(["A. 傍晚", "B. 清晨"]));
    assert_eq!(d["questions"][1]["id"], "71.2");
    assert_eq!(d["questions"][2]["blanks"], 2);
    assert!(
        d["questions"][0]["material"]
            .as_str()
            .unwrap()
            .contains("最后一盏灯")
    );
    let mut draft = plan_input(&d);
    draft["mode"] = json!("draft");
    draft["answers"] = json!({"71.1":"A","72":["灯",""]});
    assert_eq!(
        c.call("prepare_homework", draft.clone())["error"]["code"],
        "INCOMPLETE"
    );
    draft["partial"] = json!(true);
    let p = get(&c, "prepare_homework", draft.clone());
    assert_eq!(w.writes.load(SeqCst), 0);
    assert_eq!(confirm(&c, &p)["state"], "verified");
    let saved = open(&c);
    assert_eq!(saved["questions"][0]["my_answer"], "A");
    assert_eq!(saved["questions"][2]["my_answer"], json!(["灯", ""]));
    assert!(saved["questions"][1]["my_answer"].is_null());
    assert_eq!(
        c.call("prepare_homework", draft.clone())["error"]["code"],
        "STALE"
    );
    draft["revision"] = saved["revision"].clone();
    draft["answers"] = json!({"71.2":"true"});
    let p = get(&c, "prepare_homework", draft);
    assert_eq!(p["preview"]["answers"]["71.1"], "A");
    assert_eq!(confirm(&c, &p)["verified"], true);
    let current = open(&c);
    assert_eq!(current["questions"][0]["my_answer"], "A");
    assert_eq!(current["questions"][1]["my_answer"], "true");
    let final_plan = get(&c, "prepare_homework", plan_input(&current));
    let result = confirm(&c, &final_plan);
    assert_eq!(result["state"], "verified", "{result}");
    assert_eq!(result["answers_matched"], true);
    let review = get(&c, "work_review", json!({"course":"12:22","work_id":"82"}));
    assert_eq!(review["writable"], false);
    assert_eq!(review["questions"][0]["my_answer"], "A");
    assert_eq!(review["questions"][3]["my_answer"], "灯熄了，声音仍在。");
    assert_eq!(w.writes.load(SeqCst), 3);
    assert_eq!(
        c.call("prepare_homework", plan_input(&current))["error"]["code"],
        "CLOSED"
    );
}
#[test]
fn only_published_feedback_belongs_in_the_paper_and_gradebook() {
    let (c, w) = Core::simulated().unwrap();
    let view = get(&c, "work_review", json!({"course":"11:21","work_id":"95"}));
    assert_eq!(view["detail"]["score"], "88", "{view}");
    assert_eq!(view["detail"]["full_score"], 100);
    assert_eq!(view["questions"][0]["score"], "40");
    assert_eq!(view["questions"][0]["verdict"], "正确");
    assert_eq!(view["questions"][0]["my_answer"], "A");
    assert_eq!(view["questions"][0]["correct_answer"], "A");
    assert!(view["questions"][1]["correct_answer"].is_null());
    assert_eq!(
        view["questions"][1]["comment"],
        "例子贴切，注意光源的明度。"
    );
    assert!(!view.to_string().contains("隐藏内容"));
    assert_eq!(
        get(&c, "grades", json!({"course":"11:21"}))["items"][0]["score"],
        "88"
    );
    assert_eq!(
        c.call("work_review", json!({"course":"11:21","work_id":"81"}))["error"]["code"],
        "NOT_SUBMITTED"
    );
    let list = get(&c, "homework", json!({"course":"11:21"}));
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    assert_eq!(list["peer_reviews"][0]["work_id"], "95");
    let r = get(&c, "peer_reviews", json!({"course":"11:21","work_id":"95"}));
    assert_eq!(r["window"], "05-06 08:30 至 05-12 19:00");
    assert!(!r.to_string().contains("同学姓名"));
    assert_eq!(
        c.call("peer_reviews", json!({"course":"12:22","work_id":"95"}))["ok"],
        false
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn assignment_and_quiz_assets_are_bound_to_revision_and_account() {
    let (c, w) = Core::simulated().unwrap();
    let cases = [
        (
            "assignment",
            "assignment_file",
            json!({"course":"11:21","work_id":"81","open_form":true}),
        ),
        (
            "quiz",
            "quiz_file",
            json!({"course":"11:21","chapter_id":"101","job_id":"task2"}),
        ),
    ];
    for (tool, file, mut args) in cases {
        let form = get(&c, tool, args.clone());
        assert_eq!(form["resources"].as_array().unwrap().len(), 2);
        assert!(!form.to_string().contains(".chaoxing.com"));
        assert!(!form.to_string().contains("demo-opaque"));
        args["revision"] = form["revision"].clone();
        args["ref"] = form["resources"][0]["ref"].clone();
        let image = get(&c, "work_image", args.clone());
        assert_eq!(image["mime"], "image/png");
        assert_eq!(image["width"], 400);
        let mut other = args.clone();
        other["account_id"] = json!("demo2");
        assert_eq!(c.call("work_image", other)["error"]["code"], "STALE");
        args["ref"] = form["resources"][1]["ref"].clone();
        assert_eq!(c.call("work_image", args.clone())["ok"], false);
        let result = get(&c, file, args.clone());
        assert!(result["name"].as_str().unwrap().contains("配色提示"));
        args["revision"] = json!("changed");
        assert_eq!(c.call(file, args)["error"]["code"], "STALE");
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn chapter_quiz_draft_is_separate_from_submission_and_review() {
    let (c, w) = Core::simulated().unwrap();
    let key = json!({"course":"11:21","chapter_id":"101","job_id":"task2"});
    let first = get(&c, "quiz", key.clone());
    assert_eq!(first["can_draft"], true);
    let mut args = key.clone();
    args["mode"] = json!("draft");
    args["partial"] = json!(true);
    args["answers"] = json!({"41":"B"});
    args["revision"] = first["revision"].clone();
    let draft = confirm(&c, &get(&c, "prepare_quiz", args.clone()));
    assert_eq!(draft["draft"], true);
    assert_eq!(draft["answers_matched"], true);
    let next = get(&c, "quiz", key.clone());
    assert_eq!(next["writable"], true);
    assert_eq!(next["questions"][0]["my_answer"], "B");
    args["answers"] = json!({"41":"B","42":"对比冷暖。"});
    args["mode"] = json!("submit");
    args["partial"] = json!(false);
    args["revision"] = next["revision"].clone();
    let result = confirm(&c, &get(&c, "prepare_quiz", args));
    assert_eq!(result["answers_matched"], true);
    assert_eq!(result["platform"], "passed");
    let after = get(&c, "quiz", key);
    assert_eq!(after["writable"], false);
    assert_eq!(after["questions"][1]["my_answer"], "对比冷暖。");
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn resumed_draft_preserves_an_existing_attachment_without_resending_its_link_in_public_data() {
    let (c, w) = Core::simulated().unwrap();
    let file = c.stage_bytes("说明.pdf", b"demo file").unwrap();
    let p = get(
        &c,
        "prepare_homework",
        json!({"course":"11:21","work_id":"81",
        "revision":get(&c,"assignment",json!({"course":"11:21","work_id":"81","open_form":true}))["revision"],"answers":{"41":"B","42":"课堂观察"},"files":{"42":file["name"]}}),
    );
    assert_eq!(confirm(&c, &p)["state"], "accepted");
    let view = get(
        &c,
        "assignment",
        json!({"course":"11:21","work_id":"81","open_form":true}),
    );
    assert_eq!(view["writable"], true, "{view}");
    assert_eq!(view["questions"][1]["my_answer"], "课堂观察");
    assert_eq!(
        view["questions"][1]["retained_files"][0]["name"],
        "说明.pdf"
    );
    assert!(!view.to_string().contains("demo-uploaded"));
    let plan = get(
        &c,
        "prepare_homework",
        json!({"course":"11:21","work_id":"81","mode":"submit","revision":view["revision"],
        "answers":{"41":"B","42":"补充了观察记录。"}}),
    );
    assert_eq!(
        plan["preview"]["retained_files"]["42"][0]["name"],
        "说明.pdf"
    );
    assert!(!plan.to_string().contains("demo-uploaded"));
    let done = confirm(&c, &plan);
    assert_eq!(done["state"], "recorded");
    assert_eq!(done["submission_recorded"], true);
    assert_eq!(done["verified"], false);
    assert_eq!(done["verification"], "recorded");
    assert!(done["answers_matched"].is_null());
    let reviewed = get(&c, "work_review", json!({"course":"11:21","work_id":"81"}));
    let saved = reviewed["questions"][1]["my_answer"].as_str().unwrap();
    assert_eq!(saved.matches("说明.pdf").count(), 1);
    assert!(saved.contains("补充了观察记录"));
    assert_eq!(w.writes.load(SeqCst), 2);
}

fn paper(raw: &str) -> Form {
    let html = format!(
        r#"<form id='form1' action='/mooc-ans/work/addStudentWorkNewWeb'>
        <input id='enc_work' type='hidden' value='temporary'><input id='totalQuestionNum' type='hidden' value='1'>
        <input id='workAnswerId' type='hidden' value='9'>{raw}</form>"#
    );
    Form::parse(
        Url::parse("https://mooc1.chaoxing.com/mooc2/work/dowork?workId=81").unwrap(),
        &html,
        "作业".into(),
        "81".into(),
        false,
        true,
    )
    .unwrap()
}
#[test]
fn only_recognized_static_attachments_can_be_carried_forward() {
    for saved in [
        "<p><img src=\"https://fake.chaoxing.com/star3/image\" alt=\"image.jpg\"></p>",
        "<p><a href=\"https://mooc1.chaoxing.com/work/delete\" target=\"_blank\" rel=\"noopener\">说明.pdf</a></p>",
        "<p><a href=\"javascript:alert(1)\" target=\"_blank\" rel=\"noopener\">说明.pdf</a></p>",
        "<p><img src=\"https://image.chaoxing.com/star3/x\" alt=\"evil.svg\" onerror=\"bad()\"></p>",
        "<p><a href=\"https://d0.cldisk.com/download/demo\" target=\"_blank\" rel=\"noopener\">../换名.pdf</a></p>",
    ] {
        let fragment = format!(
            "<div class='questionLi' data='42'><h3 class='mark_name'>简答</h3><input type='hidden' name='answertype42' value='4'><textarea id='answer42'>{}</textarea></div>",
            escape(saved)
        );
        let form = paper(&fragment);
        assert_eq!(form.show()["writable"], false);
        assert!(!form.show().to_string().contains("https://"));
    }
}
#[test]
fn chapter_compound_children_keep_parent_order_and_never_submit_display_keys() {
    let form = paper(
        r#"<div class="singleQuesId" data="610">
      <div class="TiMu" data="15"><div class="Zy_TItle">先读这一句材料。</div>
       <div class="readComprehensionQues" data="610">
        <div class="readCompreHensionItem"><input name="readCompreHension-childId" type="hidden" value="item-c">
        <input name="readCompreHension-childType" type="hidden" value="0"><div class="clear"><div class="clearfix">选出明亮的场景。</div></div>
          <ul itemid="item-c" qtype="0"><li><label><span data="C">A</span></label><a class="after">晴空</a></li><li><label><span data="A">B</span></label><a class="after">深夜</a></li></ul>
        </div>
        <div class="readCompreHensionItem"><input name="readCompreHension-childId" type="hidden" value="words">
          <input name="readCompreHension-childType" type="hidden" value="2"><div class="clear"><div class="clearfix">补充形容词</div></div>
          <input type="hidden" id="blankNum610words" value="2"><ul itemid="words" qtype="2"></ul>
        </div>
       </div>
       <input name="answertype610" type="hidden" value="15"><input name="answer610" type="hidden" value="">
      </div>
    </div>"#,
    );
    let answers = serde_json::from_value(json!({"610.1":"A","610.2":["明亮","鲜艳"]})).unwrap();
    assert_eq!(form.show()["writable"], true, "{}", form.show());
    let selected = form.validate(&answers, &Fields::new(), false).unwrap();
    let (_, fields) = build(&form, &selected, &Fields::new(), false).unwrap();
    assert_eq!(fields["answerwqbid"], "610,");
    assert_eq!(fields["answertype610"], "15");
    let values: Value = serde_json::from_str(&fields["answer610"]).unwrap();
    assert_eq!(values[0]["item-c"]["answer"], "C");
    assert_eq!(
        values[0]["words"]["answer"][1],
        json!({"name":"2","content":"鲜艳"})
    );
    assert!(fields.keys().all(|k| !k.contains("610.")));
}
#[test]
fn matching_requires_one_choice_per_left_item_in_the_published_template() {
    let form = paper(
        r#"<div class="questionLi" data="620"><h3 class="mark_name">配对颜色</h3>
      <input type="hidden" name="answertype620" value="11">
      <input type="hidden" name="answer620" value='[{"name":1,"content":""},{"name":2,"content":""}]'>
      <div class="line_wid_half fl"><div class="lineCt"><span data="1">1</span>暖色</div><div class="lineCt"><span data="2">2</span>冷色</div></div>
      <div class="line_wid_half fr"><div class="lineCt"><span data="A">A</span>蓝</div><div class="lineCt"><span data="B">B</span>橙</div></div>
      </div>"#,
    );
    assert_eq!(form.show()["writable"], true, "{}", form.show());
    let files = Fields::new();
    let selected = serde_json::from_value(json!({"620":["B","A"]})).unwrap();
    let (_, fields) = build(
        &form,
        &form.validate(&selected, &files, false).unwrap(),
        &files,
        false,
    )
    .unwrap();
    let data: Value = serde_json::from_str(&fields["answer620"]).unwrap();
    assert_eq!(data[0]["content"], "B");
    let repeated = serde_json::from_value(json!({"620":["A","A"]})).unwrap();
    assert!(form.validate(&repeated, &files, false).is_err());
}
