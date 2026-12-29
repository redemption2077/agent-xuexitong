use super::*;

#[test]
fn scoped_form_and_message_encoding() {
    assert_eq!(encode_content("A & 好"), "A%20%26%20%E5%A5%BD");
    assert_ne!(nonce().unwrap(), nonce().unwrap());
}

use crate::{
    Core,
    demo::Campus,
    net::{Stream, Wire},
};
use reqwest::blocking::Request;
use std::{
    io::Cursor,
    sync::{Arc, atomic::Ordering::SeqCst},
};

// Every request goes to this interceptor or to the synthetic campus. No test can fall through
// to the platform. These fixtures contain invented course identifiers, messages and form values.
struct Intercept<F>(Arc<Campus>, F);
impl<F: Fn(&Request, &Campus) -> Option<Stream> + Send + Sync> Wire for Intercept<F> {
    fn exchange(&self, request: Request) -> Result<Stream> {
        match self.1(&request, &self.0) {
            Some(r) => Ok(r),
            None => self.0.exchange(request),
        }
    }
}
fn lab(
    f: impl Fn(&Request, &Campus) -> Option<Stream> + Send + Sync + 'static,
) -> (Core, Arc<Campus>) {
    let (mut core, campus) = Core::simulated().unwrap();
    core.fixture = Some(Arc::new(Intercept(campus.clone(), f)));
    (core, campus)
}
fn page(raw: impl ToString) -> Stream {
    Stream {
        status: 200,
        body: Box::new(Cursor::new(raw.to_string().into_bytes())),
        headers: Default::default(),
    }
}
fn answer(body: Value) -> Option<Stream> {
    Some(page(body))
}
fn ok(value: Value) -> Value {
    assert_eq!(value["ok"], true, "{value}");
    value["data"].clone()
}
fn fields() -> Value {
    json!({"course":"11:21","activity_id":"66"})
}
fn read(c: &Core, include: bool) -> Value {
    let mut q = fields();
    q["include_class"] = json!(include);
    ok(c.call("discussion", q))
}
fn prepare(c: &Core, data: &Value, parent: &str, message: &str) -> Value {
    let mut q = fields();
    q["revision"] = data["revision"].clone();
    q["reply_id"] = json!(parent);
    q["message"] = json!(message);
    c.call("prepare_discussion", q)
}
fn confirm(c: &Core, p: &Value) -> Value {
    c.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}
fn topic() -> Value {
    json!({"id":41,"uuid":"sunset","bbsid":"school","topicType":10,"activeId":66,
        "title":"主题","text_content":"讨论 <b>正文</b>","rtf_content":"<p></p>","myReplysCount":0,
        "replywordnum":2,"lock_reply":0})
}
fn editor() -> Value {
    json!({"user":{"puid":101},"topic":{"id":41,"uuid":"sunset","bbsid":"school","topicType":10,
        "quoteInfo":json!({"deadline":1,"replySetting":{"allowViewReply":1,"replyWordNum":4}}).to_string()},
        "activityInfo":{"activeId":66,"activeStatus":"1"},"course":{"classId":21,"courseId":11},
        "circle":{"bbsid":"school"},"urlToken":"demo-runtime-only"})
}
fn html(data: Value) -> Option<Stream> {
    Some(page(format!(
        "<head><script>window.obj = {data};</script></head>"
    )))
}
fn pinned() -> Value {
    json!({"id":77,"topic_id":41,"bbsid":"school","parent_id":-1,"createrPuid":303,
        "content":"置顶发言","creater_name":"不可输出","uuid":"hidden-public-post"})
}
fn arg(req: &Request, key: &str) -> String {
    req.url()
        .query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}
const V3: &str = "https://groupweb.chaoxing.com/course/topic/v3/bbs/school/sunset/replysList?courseId=11&classId=21&cpi=&knowledgeEnc=private";
const TEXT: &str = "天空明亮 & 海水深蓝。";

#[test]
fn both_official_paths_resolve_their_own_editor_and_post_only_once() {
    for mode in ["legacy", "v3", "legacy_removed", "legacy_redirect"] {
        let (c, w) = lab(move |req, w| {
            let count = w.writes.load(SeqCst);
            let mut t = topic();
            t["myReplysCount"] = json!(count);
            match req.url().path() {
                "/v2/apis/discuss/getTopicDiscussInfo" => {
                    assert_eq!(arg(req, "activeId"), "66");
                    answer(
                        json!({"result":1,"data":if mode=="v3"{json!({"topicV3Url":V3})}else{json!({"uuid":"sunset"})}}),
                    )
                }
                "/course/topicDiscuss/sunset/getTopic" => {
                    assert_ne!(mode, "v3");
                    if mode == "legacy_removed" {
                        return Some(Stream {
                            status: 404,
                            ..page("")
                        });
                    }
                    answer(json!({"result":1,"data":t}))
                }
                "/course/topic/sunset/getTopic" => {
                    assert!(matches!(mode, "v3" | "legacy_removed"));
                    answer(json!({"status":true,"datas":t}))
                }
                "/course/topicDiscuss/info" => {
                    assert_ne!(mode, "v3");
                    assert_eq!(arg(req, "uuid"), "sunset");
                    if mode == "legacy_redirect" {
                        let mut response = page("");
                        response.status = 302;
                        response.headers.insert("Location", V3.parse().unwrap());
                        return Some(response);
                    }
                    html(editor())
                }
                "/course/topic/v3/bbs/school/sunset/replysList" => {
                    assert!(matches!(mode, "v3" | "legacy_redirect"));
                    assert_eq!(arg(req, "courseId"), "11");
                    assert_eq!(arg(req, "classId"), "21");
                    assert_eq!(arg(req, "cpi"), "300");
                    assert!(arg(req, "knowledgeEnc").is_empty());
                    html(editor())
                }
                "/pc/invitation/getTopReplyList" | "/pc/invitation/getReplyList" => {
                    assert_eq!(arg(req, "tag"), "classId21");
                    assert_eq!(arg(req, "uuid"), "sunset");
                    assert_eq!(arg(req, "bbsid"), "school");
                    None
                }
                "/pc/invitation/sunset/addReplys" => {
                    assert_eq!(req.headers()["Origin"], GROUP);
                    assert!(
                        req.headers()["Referer"]
                            .to_str()
                            .unwrap()
                            .starts_with(GROUP)
                    );
                    let params =
                        url::form_urlencoded::parse(req.body().unwrap().as_bytes().unwrap())
                            .into_owned()
                            .collect::<std::collections::BTreeMap<_, _>>();
                    assert_eq!(params["topic_content"], encode_content(TEXT));
                    assert_eq!(params["replyId"], "-1");
                    assert_eq!(params["courseId"], "11");
                    assert_eq!(params["anonymous"], "");
                    None
                }
                _ => None,
            }
        });
        let data = read(&c, false);
        assert_eq!(data["content"], "讨论 正文");
        assert_eq!(data["minimum"], 4);
        assert_eq!(data["writable"], true);
        assert_eq!(prepare(&c, &data, "", "两个")["error"]["code"], "TOO_SHORT");
        let p = ok(prepare(&c, &data, "", TEXT));
        assert!(!p.to_string().contains("demo-runtime"));
        assert_eq!(w.writes.load(SeqCst), 0);
        assert_eq!(ok(confirm(&c, &p))["state"], "verified");
        assert_eq!(confirm(&c, &p)["error"]["code"], "NOT_PENDING");
        assert_eq!(read(&c, false)["replies"][0]["content"], TEXT);
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}

#[test]
fn pinned_children_and_repeated_cursors_are_bounded_and_private() {
    let (c, w) = lab(|req, _| match req.url().path() {
        "/pc/invitation/getTopReplyList" => answer(json!({"status":true,"datas":[pinned()]})),
        "/pc/invitation/getReplyList" => {
            let mut row = pinned();
            if !arg(req, "lastValue").is_empty() {
                assert_eq!(arg(req, "lastValue"), "18");
                assert_eq!(arg(req, "lastAuxValue"), "31");
                row["second_data"] = json!([
                    {"id":80,"createrPuid":101,"parent_id":77,"root_id":77,"content":"我的回应"},
                    {"id":81,"createrPuid":606,"parent_id":80,"root_id":77,"content":"楼中楼"},
                    {"id":82,"createrPuid":101,"parent_id":77,"isdelete":1,"content":"已删除"}]);
            }
            answer(
                json!({"status":true,"datas":[row],"poff":{"lastPage":0,"lastValue":18,"lastAuxValue":31}}),
            )
        }
        _ => None,
    });
    let own = read(&c, false);
    assert_eq!(own["replies"].as_array().unwrap().len(), 1);
    assert_eq!(own["replies"][0]["parent_id"], "77");
    assert_eq!(own["replies"][0]["content"], "我的回应");
    assert_eq!(own["replies_complete"], false);
    assert!(!own.to_string().contains("置顶发言"));
    let public = read(&c, true);
    assert_eq!(public["replies"].as_array().unwrap().len(), 3);
    assert_eq!(public["replies"][2]["parent_id"], "80");
    for secret in [
        "不可输出",
        "hidden-public-post",
        "已删除",
        "createrPuid",
        "demo-runtime",
    ] {
        assert!(!public.to_string().contains(secret));
    }
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn hidden_prepublication_and_expired_topics_cannot_be_targeted() {
    for (allow, deadline, active, writable) in
        [(0, 1, 1, true), (1, 10, 1, false), (1, 1, 2, false)]
    {
        let (c, w) = lab(move |req, _| match req.url().path() {
            "/course/topicDiscuss/info" => {
                let mut e = editor();
                e["topic"]["quoteInfo"] =
                    json!({"deadline":deadline,"replySetting":{"allowViewReply":allow}});
                e["activityInfo"]["activeStatus"] = json!(active.to_string());
                html(e)
            }
            _ => None,
        });
        let view = read(&c, true);
        assert_eq!(view["writable"], writable);
        if allow == 0 {
            assert_eq!(view["class_visible"], false);
            assert_eq!(view["replies"], json!([]));
            assert_eq!(prepare(&c, &view, "7", TEXT)["error"]["code"], "HIDDEN");
            let p = ok(prepare(&c, &view, "", TEXT));
            assert_eq!(ok(confirm(&c, &p))["verified"], true);
            assert_eq!(read(&c, true)["class_visible"], true);
        } else {
            assert_eq!(prepare(&c, &view, "", TEXT)["ok"], false);
            assert_eq!(w.writes.load(SeqCst), 0);
        }
    }
}

#[test]
fn mismatched_anchors_are_never_reused_for_different_activities() {
    let c = Course {
        key: "11:21".into(),
        name: "课程".into(),
        teacher: "教师".into(),
        id: "11".into(),
        class: "21".into(),
        cpi: "300".into(),
    };
    for bad in [
        json!({"topicV3Url":V3,"uuid":"elsewhere"}),
        json!({"topicV3Url":V3,"bbsid":"other"}),
        json!({"uuid":"sunset","topicUUID":"somewhere-else"}),
        json!({"uuid":"sunset","classid":22}),
        json!({"uuid":"sunset","activeId":67}),
        json!({"uuid":"sunset","course_id":12}),
        json!({"topicV3Url":V3.replace("groupweb.chaoxing.com","mooc1.chaoxing.com")}),
        json!({"topicV3Url":V3.replace("classId=21","classId=22")}),
        json!({"topicV3Url":V3.replace("replysList","another")}),
        json!({"topicV3Url":V3.replace("cpi=","cpi=301")}),
        json!({"topicV3Url":format!("{V3}&clazzId=22")}),
        json!({"topicV3Url":format!("{V3}&CLASSID=21")}),
        json!({"uuid":"../invalid"}),
    ] {
        assert!(Route::resolve(&c, "66", &bad).is_err(), "{bad}");
    }
    let d = json!({"topicV3Url":V3});
    let route = Route::resolve(&c, "66", &d).unwrap();
    for hint in ["99", "wrong_topic"] {
        assert!(Target::bind(&route, &c, &json!({"id":"66","_topic":hint}), &d, &topic()).is_err());
    }
}
#[test]
fn explicit_denial_never_uses_an_alternate_reader() {
    let (c, w) = lab(|req, _| match req.url().path() {
        "/course/topic/sunset/getTopic" => answer(json!({"status":false,"datas":topic()})),
        "/course/topicDiscuss/sunset/getTopic" | "/course/topicDiscuss/info" => {
            panic!("unexpected fallback")
        }
        _ => None,
    });
    assert_eq!(c.call("discussion", fields())["error"]["code"], "NO_TOPIC");
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn unbound_editor_does_not_enable_writes_or_leak_fields() {
    let (c, w) = lab(|req, _| match req.url().path() {
        "/course/topicDiscuss/info" => Some(page("<script>window.obj={urlToken:'fake'}</script>")),
        "/course/topic/sunset/getTopic" => {
            let mut t = topic();
            t["text_content"] = json!(
                r#"<p>内容</p><script>urlToken='secret'</script> urlToken:private puid=888 https://example.invalid/abc?token=hidden"#
            );
            answer(json!({"status":true,"datas":t}))
        }
        _ => None,
    });
    let d = read(&c, true);
    assert_eq!(d["writable"], false);
    assert_eq!(d["class_visible"], false);
    assert_eq!(d["replies"], json!([]));
    for secret in ["secret", "private", "888", "hidden", "fake"] {
        assert!(!d.to_string().contains(secret));
    }
    assert_eq!(prepare(&c, &d, "", TEXT)["ok"], false);
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn author_changed_even_when_reply_looks_identical_is_stale() {
    let (c, w) = lab(|req, w| match req.url().path() {
        "/course/topic/sunset/getTopic" => answer(json!({"status":true,"datas":topic()})),
        "/course/topicDiscuss/info" => html(editor()),
        "/pc/invitation/getTopReplyList" => {
            let mut r = pinned();
            if w.change.load(SeqCst) {
                r["createrPuid"] = json!(404);
            }
            answer(json!({"status":true,"datas":[r]}))
        }
        _ => None,
    });
    let d = read(&c, true);
    let p = ok(prepare(&c, &d, "77", TEXT));
    assert_eq!(p["preview"]["reply_to"]["content"], "置顶发言");
    assert!(!p.to_string().contains("不可输出"));
    w.change.store(true, SeqCst);
    assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
    assert_eq!(w.writes.load(SeqCst), 0);
}
#[test]
fn wrong_class_user_topic_or_credible_looking_duplicates_are_rejected() {
    for fault in [
        "class",
        "uid",
        "space",
        "topic",
        "chapter",
        "activity",
        "tag",
        "reply",
        "child",
        "duplicate",
        "author",
        "conflict",
    ] {
        let (c, w) = lab(move |req, _| match req.url().path() {
            "/course/topicDiscuss/info" => {
                let mut e = editor();
                match fault {
                    "class" => e["course"]["classId"] = json!(22),
                    "uid" => e["user"]["puid"] = json!(201),
                    "space" => e["circle"]["bbsid"] = json!("another"),
                    "topic" => e["topic"]["id"] = json!(44),
                    "chapter" => e["topic"]["topicType"] = json!(20),
                    "activity" => e["activityInfo"]["activeId"] = json!(45),
                    _ => {}
                }
                html(e)
            }
            "/pc/invitation/getTopReplyList" => {
                let mut r = pinned();
                match fault {
                    "tag" => r["tag"] = json!("classId22"),
                    "reply" => r["classid"] = json!(22),
                    "child" => {
                        r["second_data"] =
                            json!([{"id":80,"createrPuid":101,"parent_id":78,"content":"bad"}])
                    }
                    "duplicate" => r["id"] = json!(7),
                    "author" => r["creatorPuid"] = json!(101),
                    "conflict" => r["topicId"] = json!(1000),
                    _ => {}
                }
                answer(json!({"status":true,"datas":[r]}))
            }
            _ => None,
        });
        let v = c.call("discussion", fields());
        assert_eq!(v["ok"], false, "{fault} {v}");
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}
#[test]
fn one_accounts_ticket_cannot_be_executed_or_read_back_by_another() {
    let c = Core::demo().unwrap();
    let primary = read(&c, false);
    let p = ok(prepare(&c, &primary, "", TEXT));
    let wrong = c.call(
        "confirm",
        json!({"account_id":"demo2","ticket":p["ticket"],"target":p["target"]}),
    );
    assert_eq!(wrong["ok"], false);
    let mut q = fields();
    q["account_id"] = json!("demo2");
    let other = ok(c.call("discussion", q.clone()));
    assert_eq!(other["replies"], json!([]));
    assert_ne!(primary["revision"], other["revision"]);
    let mut input = q.clone();
    input["message"] = json!(TEXT);
    input["revision"] = primary["revision"].clone();
    assert_eq!(
        c.call("prepare_discussion", input)["error"]["code"],
        "STALE"
    );
    assert_eq!(ok(confirm(&c, &p))["verified"], true);
    assert_eq!(read(&c, false)["replies"][0]["content"], TEXT);
    assert_eq!(ok(c.call("discussion", q))["replies"], json!([]));
    let history = ok(c.call("actions", json!({}))).to_string();
    assert!(!history.contains(TEXT) && !history.contains("demo-runtime-only"));
}

#[test]
fn acknowledgement_is_not_readback_and_only_a_new_exact_reply_counts() {
    for fault in [
        "moderated",
        "wrong-parent",
        "wrong-author",
        "attached",
        "whitespace",
        "other-uuid",
        "prior-id",
        "receipt-id",
        "receipt-uid",
        "implicit-parent",
        "valid",
    ] {
        let (c, w) = lab(move |req, w| match req.url().path() {
            "/pc/invitation/sunset/addReplys" => {
                w.writes.fetch_add(1, SeqCst);
                match fault {
                    "receipt-id" => answer(json!({"status":true,"datas":{"reply":{"id":81}}})),
                    "receipt-uid" => {
                        answer(json!({"status":true,"datas":{"reply":{"id":80,"createrPuid":909}}}))
                    }
                    "moderated" => answer(json!({"status":true,"msg":"待审核","datas":null})),
                    _ => answer(json!({"status":true})),
                }
            }
            "/pc/invitation/getReplyList" => {
                let mut row = pinned();
                row["id"] = json!(7);
                let mut own =
                    json!({"id":80,"createrPuid":101,"content":TEXT,"parent_id":7,"root_id":7});
                if w.writes.load(SeqCst) == 0 {
                    if fault == "prior-id" {
                        own["content"] = json!("旧发言");
                        row["second_data"] = json!([own]);
                    }
                } else if fault != "moderated" {
                    match fault {
                        "wrong-parent" => own["parent_id"] = json!(8),
                        "wrong-author" => own["createrPuid"] = json!(202),
                        "attached" => own["attachment"] = json!([{"name":"图片"}]),
                        "whitespace" => own["content"] = json!(TEXT.replace(" & ", "   & ")),
                        "other-uuid" => own["uuid"] = json!("old-response"),
                        "implicit-parent" => own["parent_id"] = Value::Null,
                        "valid" => own["content"] = json!(TEXT.replace('&', "&amp;")),
                        _ => {}
                    }
                    row["second_data"] = json!([own]);
                }
                answer(json!({"status":true,"datas":[row],"poff":{"lastPage":1}}))
            }
            _ => None,
        });
        let p = ok(prepare(&c, &read(&c, true), "7", TEXT));
        let result = confirm(&c, &p);
        if fault == "valid" {
            assert_eq!(result["data"]["state"], "verified", "{result}");
        } else {
            assert_eq!(result["error"]["code"], "UNCERTAIN", "{fault}: {result}");
        }
        assert_eq!(confirm(&c, &p)["error"]["code"], "NOT_PENDING");
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}
#[test]
fn changed_attachment_or_hidden_tail_prevents_stale_posts() {
    for field in ["content", "attachment"] {
        let (c, w) = lab(move |req, w| match req.url().path() {
            "/course/topic/sunset/getTopic" => {
                let mut t = topic();
                let marker = if w.change.load(SeqCst) {
                    "after"
                } else {
                    "before"
                };
                t[field] = json!(format!("{}{marker}", "内容".repeat(2600)));
                answer(json!({"status":true,"datas":t}))
            }
            _ => None,
        });
        let d = read(&c, false);
        let p = ok(prepare(&c, &d, "", TEXT));
        w.change.store(true, SeqCst);
        assert_eq!(confirm(&c, &p)["error"]["code"], "STALE");
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}
#[test]
fn missing_token_keeps_restrictions_and_unconfirmed_counts_do_not_unlock_peers() {
    for mode in ["missing-token", "unconfirmed-count"] {
        let (c, w) = lab(move |req, _| match req.url().path() {
            "/course/topic/sunset/getTopic" => {
                let mut t = topic();
                t["allowViewReply"] = json!(1);
                t["myReplysCount"] = json!(i32::from(mode == "unconfirmed-count"));
                answer(json!({"status":true,"datas":t}))
            }
            "/course/topicDiscuss/info" => {
                let mut e = editor();
                e["topic"]["quoteInfo"] = json!({"replySetting":{"allowViewReply":0}});
                if mode == "missing-token" {
                    e["urlToken"] = Value::Null;
                }
                html(e)
            }
            _ => None,
        });
        let d = read(&c, true);
        assert_eq!(d["class_visible"], false);
        assert_eq!(d["writable"], false);
        assert_eq!(d["replies"], json!([]));
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}
#[test]
fn timeout_uses_only_the_record_and_never_reposts() {
    for missing in [true, false] {
        let (c, w) = Core::simulated().unwrap();
        let d = read(&c, false);
        for raw in ["urlToken:secret", "&#60;script&#62;", "&lt;img src=x&gt;"] {
            assert_eq!(prepare(&c, &d, "", raw)["error"]["code"], "INVALID_TEXT");
        }
        let p = ok(prepare(&c, &d, "", TEXT));
        w.timeout.store(true, SeqCst);
        w.unconfirmed.store(missing, SeqCst);
        let result = confirm(&c, &p);
        assert_eq!(
            result["data"]["state"],
            if missing { "uncertain" } else { "verified" }
        );
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}
