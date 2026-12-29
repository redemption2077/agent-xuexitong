use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;

#[test]
fn pick_requires_identity_and_a_complete_list_for_negative_results() {
    let pick = |detail: Value| pick_result(json!({"status_code":1}), &detail, "101");
    let open = pick(json!({"status":1,"userListChoose":[]}));
    assert_eq!(open["state"], "waiting");
    let ended = pick(json!({"status":2,"userListChoose":[{"userId":202}]}));
    assert_eq!(ended["state"], "not_picked");
    assert_eq!(ended["selected_count"], 1);
    for detail in [
        json!({"status":2}),
        json!({"status":2,"userListChoose":[{"name":"同名","id":101}]}),
        json!({"status":2,"userListChoose":[{"userId":101,"uid":202}]}),
        json!({"status":2,"userListChoose":[{"userId":0}]}),
        json!({"status":2,"count":2,"userListChoose":[{"uid":202}]}),
    ] {
        let out = pick(detail);
        assert_eq!(out["state"], "unknown");
        assert!(out["picked"].is_null());
    }
    let out =
        pick(json!({"status":2,"count":3,"userListChoose":[{"name":"不应展示"},{"uid":"101"}]}));
    assert_eq!(out["state"], "picked");
    assert!(out["selected_count"].is_null());
    assert!(!out.to_string().contains("不应展示"));
}

#[test]
fn applicant_list_is_not_a_winner_list() {
    let state = |detail: Value| buzz_state(&detail, "101", None);
    assert_eq!(state(json!({"attendList":[]})), (Some(false), None));
    assert_eq!(
        state(json!({"attendList":[{"uid":101,"answerTime":"12:00"}]})),
        (Some(true), None)
    );
    assert_eq!(state(json!({"attendList":[{"name":"同名"}]})), (None, None));
    assert_eq!(
        state(json!({"userList":[{"uid":101}],"isChoose":true})),
        (None, None)
    );
    assert_eq!(
        state(json!({"isAnswer":true,"userListChoose":[{"puid":"101"}]})),
        (Some(true), Some(true))
    );
    assert_eq!(
        state(json!({"isAnswer":false,"attendList":[{"uid":101}]})),
        (None, None)
    );
    assert_eq!(
        state(json!({"isAnswer":true,"isChoose":true,"userListChoose":[]})),
        (Some(true), None)
    );
}

#[test]
fn nested_status_and_capacity_are_rechecked_without_freezing_other_applicants() {
    let app = Core::demo().unwrap();
    let client = Client::connect(&app, true).unwrap();
    let course = client.course("11:21").unwrap();
    let row = client.typed_activity(&course, "65", 4, true).unwrap();
    let view = |d: &Value, write| client.buzz_detail(&course, &row, d, write);
    let mut detail = json!({"attendList":[],"pptActive":{"id":"65","status":1,
        "configJson":"{\"allowAnswerStuNum\":2}","content":"<b>问题</b>"}});
    let first = view(&detail, true).unwrap();
    assert_eq!(first["participant_limit"], 2);
    assert_eq!(first["question"], "问题");
    detail["attendList"] = json!([{"userId":202,"name":"其他同学"}]);
    let next = view(&detail, true).unwrap();
    assert_eq!(next["revision"], first["revision"]);
    assert_eq!(next["participant_count"], 1);
    assert!(!next.to_string().contains("其他同学"));
    detail["attendList"] = json!([{"userId":202},{"userId":303}]);
    assert_eq!(view(&detail, false).unwrap()["open"], false);
    assert_eq!(view(&detail, true).unwrap_err().code, "CLOSED");
    detail["pptActive"]["configJson"] = json!({"allowAnswerStuNum":0});
    assert_eq!(view(&detail, true).unwrap()["open"], true);
    detail["pptActive"]["status"] = json!(2);
    assert_eq!(view(&detail, false).unwrap()["open"], false);
    assert_eq!(view(&detail, true).unwrap_err().code, "CLOSED");
    detail["pptActive"]["id"] = json!("66");
    assert_eq!(view(&detail, false).unwrap_err().code, "ACTIVITY_CHANGED");
}

#[test]
fn changed_or_closed_buzz_preview_never_sends_a_request() {
    for close in [true, false] {
        let (app, campus) = Core::simulated().unwrap();
        let preview = app.call("prepare_buzz", json!({"course":"11:21","activity_id":"65"}));
        assert_eq!(preview["ok"], true);
        campus.classroom.close.store(close, SeqCst);
        campus.change.store(!close, SeqCst);
        let result = app.call(
            "confirm",
            json!({"ticket":preview["data"]["ticket"],"target":preview["data"]["target"]}),
        );
        assert_eq!(result["error"]["code"], "STALE");
        assert_eq!(campus.writes.load(SeqCst), 0);
    }
}

#[test]
fn a_single_buzz_post_needs_independent_personal_evidence() {
    use crate::{
        demo::Campus,
        net::{Stream, Wire},
    };
    use std::{collections::BTreeMap, io::Cursor, sync::Arc};
    struct BuzzWire(Arc<Campus>, Value);
    impl Wire for BuzzWire {
        fn exchange(&self, req: reqwest::blocking::Request) -> Result<Stream> {
            let query = || {
                req.url()
                    .query_pairs()
                    .into_owned()
                    .collect::<BTreeMap<_, _>>()
            };
            match req.url().path() {
                "/v2/apis/answer/getAnswerAttendInfo" => {
                    assert_eq!(req.method(), "GET");
                    assert_eq!(
                        json!(query()),
                        json!({"courseId":"11","classId":"21","activeId":"65","role":"0"})
                    );
                    let rows = if self.0.writes.load(SeqCst) == 0 {
                        json!([])
                    } else {
                        self.1.clone()
                    };
                    let data = json!({"result":1, "data":{"attendList":rows,"pptActive":{"id":65,
                        "status":1,"configJson":"{\"allowAnswerStuNum\":1}"}}});
                    return Ok(Stream {
                        status: 200,
                        headers: Default::default(),
                        body: Box::new(Cursor::new(data.to_string().into_bytes())),
                    });
                }
                "/v2/apis/answer/stuAnswer" => {
                    assert_eq!(req.method(), "POST");
                    assert_eq!(
                        json!(query()),
                        json!({"courseId":"11","classId":"21","activeId":"65","enterAnswer":""})
                    );
                }
                _ => {}
            }
            self.0.exchange(req)
        }
    }
    for (applicants, verified) in [
        (json!([]), false),
        (json!([{"name":"同名","answerTime":"09:01"}]), false),
        (json!([{"uid":202}]), false),
        (json!([{"userId":"101"}]), true),
    ] {
        let (mut app, campus) = Core::simulated().unwrap();
        app.fixture = Some(Arc::new(BuzzWire(campus.clone(), applicants)));
        let preview = app.call("prepare_buzz", json!({"course":"11:21","activity_id":"65"}));
        assert_eq!(preview["ok"], true, "{preview}");
        let confirm =
            json!({"ticket":preview["data"]["ticket"],"target":preview["data"]["target"]});
        let result = app.call("confirm", confirm.clone());
        assert_eq!(result["data"]["response"], "accepted");
        assert_eq!(result["data"]["verified"], verified, "{result}");
        assert!(result["data"]["picked"].is_null());
        assert_eq!(app.call("confirm", confirm)["error"]["code"], "NOT_PENDING");
        assert_eq!(campus.writes.load(SeqCst), 1);
    }
}
