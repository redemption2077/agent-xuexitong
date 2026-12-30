use super::*;
use crate::Core;
use std::sync::atomic::Ordering::SeqCst;
const COURSE: &str = "11:21";
fn good(c: &Core, name: &str, params: Value) -> Value {
    let result = c.call(name, params);
    assert_eq!(result["ok"], true, "{name} {result}");
    let raw = result.to_string();
    for hidden in [
        "demo-forum-",
        "forum-11",
        "forum-color",
        "forum-pencil",
        "forum-paper",
        "其他班不可见",
        "其他班的私人正文",
        "不应显示的姓名",
        "课堂专属",
        "create_puid",
        "createrPuid",
        "urlToken",
        "cpi=",
    ] {
        assert!(!raw.contains(hidden), "{name} includes private field");
    }
    result["data"].clone()
}
fn listing(c: &Core) -> Value {
    good(c, "course_forum", json!({"course":COURSE}))
}
fn base(t: &Value) -> Value {
    json!({"course":COURSE,"topic_key":t["topic_key"],"folder":t["folder"]})
}
fn args(t: &Value) -> Value {
    let mut v = base(t);
    v["revision"] = t["revision"].clone();
    v
}
fn ticket(p: &Value) -> Value {
    json!({"ticket":p["ticket"],"target":p["target"]})
}
fn commit(c: &Core, p: &Value, state: &str) -> Value {
    assert_eq!(p["state"], "preview");
    let result = good(c, "confirm", ticket(p));
    assert_eq!(result["state"], state, "{result}");
    assert_eq!(c.call("confirm", ticket(p))["error"]["code"], "NOT_PENDING");
    result
}
fn read(c: &Core, t: &Value, include: bool) -> Value {
    let mut input = args(t);
    input["include_class"] = json!(include);
    let p = good(c, "prepare_forum_open", input);
    commit(c, &p, "opened")["topic"].clone()
}
fn reply(topic: &Value, parent: &str, message: &str) -> Value {
    let mut q = base(topic);
    q["reply_revision"] = topic["reply_revision"].clone();
    q["reply_id"] = json!(parent);
    q["message"] = json!(message);
    q
}

#[test]
fn pinned_paged_topics_search_and_verified_folders() {
    let (c, w) = Core::simulated().unwrap();
    let all = listing(&c);
    assert_eq!(all["items"][0]["pinned"], true);
    assert_eq!(all["items"][0]["scope"], "全课");
    assert_eq!(all["count"], 3);
    assert_eq!(all["omitted"], 2);
    assert_eq!(all["complete"], true);
    assert_eq!(all["can_post"], true);
    let filtered = good(&c, "course_forum", json!({"course":COURSE,"query":"阴影"}));
    assert_eq!(filtered["count"], 1);
    let page = good(&c, "course_forum", json!({"course":COURSE,"limit":1}));
    assert_eq!(page["next_offset"], 1);
    let nested = good(
        &c,
        "course_forum",
        json!({"course":COURSE,"folder":all["folders"][0]["folder"]}),
    );
    assert_eq!(nested["can_post"], false);
    let t = &nested["items"][0];
    assert_eq!(t["title"], "水彩纸怎么选？");
    assert_eq!(read(&c, t, false)["content"], "大家平时用什么纹理的纸？");
    let mut bad = base(t);
    bad["folder"] = json!("");
    assert_eq!(
        c.call("forum_topic", bad)["error"]["code"],
        "FORUM_TOPIC_MISSING"
    );
    assert_eq!(
        c.call(
            "course_forum",
            json!({"course":COURSE,"folder":"../invalid"})
        )["ok"],
        false
    );
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn summary_does_not_mark_read_and_only_confirmed_view_exposes_authorized_peers() {
    let (c, w) = Core::simulated().unwrap();
    let t = listing(&c)["items"][0].clone();
    let summary = || good(&c, "forum_topic", base(&t));
    assert_eq!(summary()["read"], false);
    assert!(summary()["replies"].is_null());
    let p = good(&c, "prepare_forum_open", args(&t));
    assert_eq!(summary()["read"], false);
    good(&c, "cancel", json!({"ticket":p["ticket"]}));
    assert_eq!(summary()["read"], false);
    let mut fake = reply(&t, "", "我同意这条建议。");
    fake["reply_revision"] = json!("forged");
    assert_eq!(
        c.call("prepare_forum_reply", fake)["error"]["code"],
        "STALE"
    );
    assert_eq!(summary()["read"], false);
    let first = read(&c, &t, false);
    assert_eq!(first["replies"], json!([]));
    assert_eq!(
        c.call(
            "prepare_forum_reply",
            reply(&first, "551", "不能猜测未显示的回复编号。")
        )["error"]["code"],
        "STALE"
    );
    assert_eq!(summary()["read"], true);
    let open = read(&c, &t, true);
    assert_eq!(open["replies"][0]["id"], "551");
    assert_eq!(open["replies"][0]["mine"], false);
    assert_eq!(open["writable"], true);
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn reply_to_root_and_peer_require_exact_text_target_and_one_readback() {
    let (c, w) = Core::simulated().unwrap();
    let t = listing(&c)["items"][0].clone();
    let viewed = read(&c, &t, true);
    for (id, text) in [
        ("999", "错误的回复目标。"),
        ("", "少"),
        ("", "<b>建议</b>"),
        ("", "urlToken=private"),
        ("", "enC=private"),
    ] {
        assert_eq!(
            c.call("prepare_forum_reply", reply(&viewed, id, text))["ok"],
            false
        );
    }
    for parent in ["", "551"] {
        let msg = "我会试试蓝绿色 & 赭石的搭配。";
        let input = reply(&viewed, parent, msg);
        let p = good(&c, "prepare_forum_reply", input.clone());
        assert_eq!(p["preview"]["message"], msg);
        if !parent.is_empty() {
            assert_eq!(p["preview"]["reply_to"]["id"], parent);
        }
        commit(&c, &p, "verified");
        assert_eq!(
            c.call("prepare_forum_reply", input)["error"]["code"],
            "DUPLICATE"
        );
    }
    assert_eq!(read(&c, &t, false)["replies"].as_array().unwrap().len(), 2);
    assert_eq!(w.writes.load(SeqCst), 2);
}

#[test]
fn post_like_unlike_and_delete_only_own_topic() {
    let (c, w) = Core::simulated().unwrap();
    let board = listing(&c);
    let t = &board["items"][0];
    assert_eq!(
        c.call("prepare_forum_delete", args(t))["error"]["code"],
        "FORUM_DELETE_DENIED"
    );
    let title = "水面为什么偏蓝？";
    let input = json!({"course":COURSE,"revision":board["revision"],"title":title,"message":"我想比较水面反光 & 折射。\n大家有什么建议？"});
    let p = good(&c, "prepare_forum_post", input.clone());
    assert_eq!(w.writes.load(SeqCst), 0);
    let result = commit(&c, &p, "verified");
    let mine = good(
        &c,
        "course_forum",
        json!({"course":COURSE,"mine":true,"query":title}),
    );
    let own = &mine["items"][0];
    assert_eq!(own["topic_key"], result["topic_key"]);
    assert_eq!(own["scope"], "本班");
    assert_eq!(
        c.call("prepare_forum_post", input)["error"]["code"],
        "DUPLICATE"
    );
    for desired in [true, false] {
        let mut v = args(t);
        v["liked"] = json!(desired);
        let p = good(&c, "prepare_forum_like", v);
        commit(&c, &p, "verified");
        assert_eq!(good(&c, "forum_topic", base(t))["liked"], desired);
    }
    let del = good(&c, "prepare_forum_delete", args(own));
    assert_eq!(del["preview"]["topic"]["mine"], true);
    commit(&c, &del, "verified");
    assert_eq!(
        c.call("forum_topic", base(own))["error"]["code"],
        "FORUM_TOPIC_MISSING"
    );
    assert_eq!(w.writes.load(SeqCst), 4);
}

#[test]
fn tracked_topics_are_local_private_and_bound_to_the_current_profile() {
    let (c, w) = Core::simulated().unwrap();
    let t = listing(&c)["items"][0].clone();
    let mut q = args(&t);
    q["following"] = json!(true);
    assert_eq!(good(&c, "forum_follow", q)["local_only"], true);
    assert_eq!(
        good(
            &c,
            "course_forum",
            json!({"course":COURSE,"following":true})
        )["count"],
        1
    );
    assert_eq!(
        good(
            &c,
            "course_forum",
            json!({"course":COURSE,"following":true,"account_id":"demo2"})
        )["count"],
        0
    );
    let mut other = base(&t);
    other["account_id"] = json!("demo2");
    assert_eq!(c.call("forum_topic", other)["ok"], false);
    let path = c.paths.root().join(FOLLOWS);
    let bytes = std::fs::read_to_string(&path).unwrap();
    assert!(!bytes.contains("主色") && !bytes.contains("forum-"));
    good(&c, "logout", json!({}));
    assert!(!path.exists());
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn stale_restricted_or_incomplete_lists_cannot_authorize_deletion() {
    let (c, w) = Core::simulated().unwrap();
    let rows = listing(&c);
    let own = rows["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["mine"] == true)
        .unwrap();
    let p = good(&c, "prepare_forum_delete", args(own));
    w.change.store(true, SeqCst);
    assert_eq!(c.call("confirm", ticket(&p))["error"]["code"], "STALE");
    assert_eq!(listing(&c)["can_post"], false);
    w.change.store(false, SeqCst);
    w.classroom.partial.store(true, SeqCst);
    assert_eq!(listing(&c)["complete"], false);
    assert_eq!(c.call("prepare_forum_delete", args(own))["ok"], false);
    w.classroom.close.store(true, SeqCst);
    let board = listing(&c);
    assert_eq!(board["can_post"], false);
    assert_eq!(read(&c, &board["items"][0], true)["writable"], false);
    assert_eq!(w.writes.load(SeqCst), 0);
}

#[test]
fn timeout_or_wrong_author_does_not_cause_a_second_post() {
    for (persist, other) in [(true, false), (false, false), (true, true)] {
        let (c, w) = Core::simulated().unwrap();
        let v = json!({"course":COURSE,"revision":listing(&c)["revision"],"title":"远景的色彩","message":"观察远山的颜色变化。"});
        let p = good(&c, "prepare_forum_post", v.clone());
        w.timeout.store(true, SeqCst);
        w.unconfirmed.store(!persist, SeqCst);
        w.classroom.other_user.store(other, SeqCst);
        if persist && !other {
            commit(&c, &p, "verified");
        } else {
            assert_eq!(c.call("confirm", ticket(&p))["error"]["code"], "UNCERTAIN");
            assert_eq!(
                c.call("prepare_forum_post", v)["error"]["code"],
                "CHECK_PREVIOUS"
            );
        }
        assert_eq!(w.writes.load(SeqCst), 1);
    }
}

#[test]
fn omitted_class_consent_hidden_replies_and_input_limits_survive_a_fresh_reader() {
    use crate::{
        demo::Campus,
        net::{Stream, Wire},
    };
    use std::{
        io::{Cursor, Read},
        sync::Arc,
    };
    struct Restrictions(Arc<Campus>, &'static str);
    impl Wire for Restrictions {
        fn exchange(&self, request: reqwest::blocking::Request) -> Result<Stream> {
            let detail = request.url().path() == "/course/topic/forum-color/getTopic";
            let board = request.url().path() == "/course/topic/topicList";
            let mut response = self.0.exchange(request)?;
            if board && self.1 == "manager" {
                let mut text = String::new();
                response.body.read_to_string(&mut text)?;
                response.body = Box::new(Cursor::new(
                    text.replace("\"isManager\":0", "\"isManager\":5")
                        .into_bytes(),
                ));
            }
            if detail {
                let mut raw: Value = serde_json::from_reader(response.body).map_err(|_| bad())?;
                let body = &mut raw["datas"];
                match self.1 {
                    "first" => {
                        body["allowViewReply"] = json!(0);
                        body["myReplysCount"] = json!(1);
                    }
                    "locked" => {
                        body["lock_reply"] = json!(1);
                    }
                    "limit" => {
                        body["replyWordsMax"] = json!(7);
                    }
                    "expired" => {
                        body["quoteInfo"] = json!({"deadline":(now()-60)*1000});
                    }
                    "wrong" => {
                        body["tags"] = json!("classId99");
                    }
                    _ => {}
                }
                response.body = Box::new(Cursor::new(raw.to_string().into_bytes()));
            }
            Ok(response)
        }
    }
    for mode in ["first", "locked", "limit", "expired", "wrong", "manager"] {
        let (mut c, w) = Core::simulated().unwrap();
        c.fixture = Some(Arc::new(Restrictions(w.clone(), mode)));
        if mode == "manager" {
            assert_eq!(
                c.call("course_forum", json!({"course":COURSE}))["error"]["code"],
                "FORUM_CHANGED"
            );
            continue;
        }
        let t = listing(&c)["items"][0].clone();
        if mode == "wrong" {
            let p = good(&c, "prepare_forum_open", args(&t));
            assert_eq!(c.call("confirm", ticket(&p))["error"]["code"], "UNCERTAIN");
            continue;
        }
        let opened = read(&c, &t, true);
        match mode {
            "first" => {
                assert_eq!(opened["class_visible"], false);
                assert_eq!(opened["replies"], json!([]));
            }
            "limit" => {
                assert_eq!(opened["maximum"], 7);
                assert!(
                    !c.call(
                        "prepare_forum_reply",
                        reply(&opened, "", "这里的内容已经超过七个字。")
                    )["ok"]
                        .as_bool()
                        .unwrap()
                );
            }
            _ => assert_eq!(opened["writable"], false),
        }
        assert_eq!(w.writes.load(SeqCst), 0);
    }
}

#[test]
fn expired_approval_and_missing_readback_never_grant_success() {
    let (c, w) = Core::simulated().unwrap();
    let client = Client::connect(&c, true).unwrap();
    assert_eq!(
        client
            .commit_forum("forum_delete", &json!({"deadline":now()-1}))
            .unwrap_err()
            .code,
        "EXPIRED"
    );
    assert!(!client.started.get());
    let items = listing(&c);
    let own = items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["mine"] == true)
        .unwrap();
    let plan = good(&c, "prepare_forum_delete", args(own));
    w.unconfirmed.store(true, SeqCst);
    let result = c.call("confirm", ticket(&plan));
    assert_eq!(result["error"]["code"], "UNCERTAIN");
    assert_eq!(w.writes.load(SeqCst), 1);
    assert_eq!(
        c.call("prepare_forum_delete", args(own))["error"]["code"],
        "CHECK_PREVIOUS"
    );
}
