use super::*;
use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use reqwest::blocking::Request;
use std::{
    collections::BTreeMap,
    io::Cursor,
    sync::{Arc, atomic::Ordering::SeqCst},
};

// Substitute only the student detail response. All other requests stay on the demo wire.
struct ScoreWire {
    campus: Arc<Campus>,
    before: Value,
    after: Value,
}
impl Wire for ScoreWire {
    fn exchange(&self, request: Request) -> Result<Stream> {
        match request.url().path() {
            "/v2/apis/score/getStuScoreDetail" => {
                assert_eq!(request.method(), "GET");
                let query: BTreeMap<_, _> = request.url().query_pairs().into_owned().collect();
                assert_eq!(
                    (
                        query["classId"].as_str(),
                        query["courseId"].as_str(),
                        query["activeId"].as_str()
                    ),
                    ("21", "11", "64")
                );
                let data = if self.campus.writes.load(SeqCst) == 0 {
                    &self.before
                } else {
                    &self.after
                };
                return Ok(Stream {
                    status: 200,
                    headers: Default::default(),
                    body: Box::new(Cursor::new(
                        json!({"result":1,"data":data}).to_string().into_bytes(),
                    )),
                });
            }
            "/v2/apis/score/stuSubmitAnswer" => {
                assert_eq!(request.method(), "POST");
                let body = request.body().unwrap().as_bytes().unwrap();
                let fields: BTreeMap<_, _> =
                    url::form_urlencoded::parse(body).into_owned().collect();
                assert_eq!(
                    json!(fields),
                    json!({"classId":"21","courseId":"11","activeId":"64",
                    "score":"50","scoreList":"[30,20]","content":"用色 & 构图"})
                );
            }
            _ => {}
        }
        self.campus.exchange(request)
    }
}

fn fixture(before: Value, after: Value) -> (Core, Arc<Campus>) {
    let (mut app, campus) = Core::simulated().unwrap();
    app.fixture = Some(Arc::new(ScoreWire {
        campus: campus.clone(),
        before,
        after,
    }));
    (app, campus)
}

fn input() -> Value {
    json!({"course":"11:21","activity_id":"64","scores":[30,20],"comment":"用色 & 构图"})
}
fn submit(echo: Value) -> Value {
    let (app, campus) = fixture(json!({"pptUserAttend":null}), json!({"pptUserAttend":echo}));
    let plan = app.call("prepare_rating", input());
    assert_eq!(plan["ok"], true, "{plan}");
    assert_eq!(campus.writes.load(SeqCst), 0);
    let args = json!({"ticket":plan["data"]["ticket"],"target":plan["data"]["target"]});
    let response = app.call("confirm", args.clone());
    assert_eq!(app.call("confirm", args)["error"]["code"], "NOT_PENDING");
    assert_eq!(campus.writes.load(SeqCst), 1);
    assert!(!response.to_string().contains("用色 & 构图"));
    response
}

#[test]
fn empty_detail_keeps_rubric_readable_but_cannot_authorize_a_write() {
    let (app, campus) = fixture(Value::Null, Value::Null);
    let read = app.call("rating", json!({"course":"11:21","activity_id":"64"}));
    assert_eq!(read["data"]["rubric"]["split"], true, "{read}");
    assert!(read["data"]["participated"].is_null());
    assert_eq!(
        app.call("prepare_rating", input())["error"]["code"],
        "ALREADY_OR_UNKNOWN"
    );
    assert_eq!(campus.writes.load(SeqCst), 0);
}

#[test]
fn exact_score_parts_and_comment_are_checked_and_not_logged() {
    let result = submit(json!({"status":1,"uid":"101","activeId":64,"score":"50.0",
        "scoreList":"[30.0,\"20\"]","content":"用色 & 构图"}));
    assert_eq!(result["data"]["state"], "verified", "{result}");
    for field in ["score_matched", "parts_matched", "comment_matched"] {
        assert_eq!(result["data"][field], true);
    }
    let partial = submit(json!({"status":1,"uid":101,"score":50.0}));
    assert_eq!(partial["data"]["state"], "verified");
    assert!(partial["data"]["parts_matched"].is_null());
    assert!(partial["data"]["comment_matched"].is_null());
    assert!(string(&partial["data"]["message"]).contains("未回显分项"));
}

#[test]
fn wrong_same_total_or_unusable_personal_echo_is_uncertain() {
    for echo in [
        json!({"uid":101,"status":1}),
        json!({"uid":101,"status":1,"score":"未提供"}),
        json!({"uid":101,"status":1,"score":50.1}),
        json!({"uid":101,"status":1,"score":49}),
        json!({"uid":101,"status":1,"score":50,"scoreList":[20,30]}),
        json!({"uid":101,"status":1,"score":50,"scoreList":"[30]"}),
        json!({"uid":101,"status":1,"score":50,"content":"不同的评语"}),
        json!({"uid":202,"status":1,"score":50}),
        json!({"uid":101,"status":1,"score":50,"activeId":"63"}),
    ] {
        let result = submit(echo);
        assert_eq!(result["error"]["code"], "UNCERTAIN", "{result}");
        assert_eq!(result["data"]["verified"], false);
    }
}

#[test]
fn ordered_rubric_and_mandatory_comment_are_validated() {
    let active =
        json!({"normList":[{"score":"20","content":"构图"},{"score":30,"content":"色彩"}]});
    let encoded = json!({"normList":active["normList"].to_string()});
    let values = rubric(&active, &encoded).unwrap();
    assert_eq!(values["maximum"], 50);
    let data = json!({"rubric":values,"comment_required":true});
    assert_eq!(validate(&data, &[0, 30], "很好").unwrap(), 30);
    assert!(validate(&data, &[0, 30], "").is_err());
    assert!(validate(&data, &[30, 0], "很好").is_err());
    assert!(rubric(&active, &json!({"normList":[]})).is_err());
    assert!(rubric(&json!({"normList":"not json"}), &json!({})).is_err());
    let whole = rubric(&json!({"normList":[]}), &Value::Null).unwrap();
    assert_eq!(whole["split"], false);
    assert_eq!(whole["maximum"], 100);
}

#[test]
fn explicit_rejection_never_verifies_a_matching_total() {
    let before = json!({"rubric":{"split":false},"description":"节奏","anonymous":true});
    let after = json!({"rubric":{"split":false},"description":"节奏","anonymous":true,"recorded_score":4,"participated":true});
    let result = rating_result("rejected", &before, &after, &json!({"score":4}), &[4], "");
    assert_eq!(result["state"], "uncertain");
    assert_eq!(result["verified"], false);
}

#[test]
fn readback_exposes_only_consistent_parts_and_respects_denied_permission() {
    let (app, _) = fixture(
        json!({"pptUserAttend":{"status":1,"uid":101,"score":50,"scoreList":[30,20],"content":"不回显的评语"}}),
        Value::Null,
    );
    let data = app.call("rating", json!({"course":"11:21","activity_id":"64"}));
    assert_eq!(data["data"]["recorded_parts"], json!([30, 20]));
    assert!(!data.to_string().contains("不回显的评语"));
    let (app, wire) = fixture(
        json!({"pptUserAttend":null,"hasAnswerPermission":false}),
        Value::Null,
    );
    assert_eq!(
        app.call("prepare_rating", input())["error"]["code"],
        "NO_PERMISSION"
    );
    assert_eq!(wire.writes.load(SeqCst), 0);
}
