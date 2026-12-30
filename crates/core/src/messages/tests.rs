use super::*;
use crate::Core;
use prost::Message;
use std::sync::atomic::Ordering::SeqCst;
// A child may inherit a test's open account.lock descriptor until exec.
// Let independent mock profiles run in parallel, isolating only Chromium launches.
pub(super) static PROFILE_IO: std::sync::RwLock<()> = std::sync::RwLock::new(());
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn chromium() -> crate::browser::Browser {
    let _exclusive = PROFILE_IO.write().unwrap();
    crate::browser::Browser::launch(false).unwrap()
}
fn call(core: &Core, name: &str, args: Value) -> Value {
    let reply = core.call(name, args);
    assert_eq!(reply["ok"], true, "{name} {:?}", reply["error"]);
    for key in [
        "demo-chat-ticket",
        "demo-file-key",
        "chatfiles/",
        "\"hxToken\"",
        "\"secret\"",
    ] {
        assert!(!reply.to_string().contains(key));
    }
    reply["data"].clone()
}
fn confirm(core: &Core, p: &Value) -> Value {
    core.call(
        "confirm",
        json!({"ticket":p["ticket"],"target":p["target"]}),
    )
}
fn done(core: &Core, p: &Value) -> Value {
    let reply = confirm(core, p);
    assert_eq!(reply["data"]["state"], "verified", "{reply}");
    assert_eq!(confirm(core, p)["error"]["code"], "NOT_PENDING");
    reply["data"].clone()
}
#[test]
fn list_search_anchor_older_messages_and_no_implicit_reads() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let first = call(&core, "chats", json!({"unread":true,"limit":1}));
    assert_eq!(first["total"], 2);
    assert_eq!(first["next_offset"], 1);
    assert_eq!(first["items"][0]["name"], "赵一");
    let second = call(&core, "chats", json!({"unread":true,"limit":1,"offset":1}));
    assert_eq!(second["items"][0]["id"], "701");
    let page = call(&core, "messages", json!({"chat_id":"701","limit":2}));
    assert_eq!(page["items"][0]["kind"], "file");
    assert_eq!(page["items"][1]["kind"], "image");
    let older = call(
        &core,
        "messages",
        json!({"chat_id":"701","before":page["next_before"]}),
    );
    assert_eq!(older["items"][1]["cards"][0]["title"], "色彩的三要素");
    let surrounding = call(
        &core,
        "messages",
        json!({"chat_id":"701","anchor":older["items"][1]["id"],"radius":1}),
    );
    assert_eq!(surrounding["items"].as_array().unwrap().len(), 3);
    let matches = call(&core, "message_search", json!({"query":"海报"}));
    assert_eq!(matches["items"].as_array().unwrap().len(), 3);
    assert_eq!(matches["scanned"], 3);
    let file = call(
        &core,
        "messages",
        json!({"chat_id":"701","filter":"file","query":"配色"}),
    );
    assert_eq!(file["items"].as_array().unwrap().len(), 1);
    for id in ["", "/other", "999", "701?member=1"] {
        assert_eq!(core.call("messages", json!({"chat_id":id}))["ok"], false);
    }
    assert_eq!(call(&core, "chats", json!({"unread":true}))["total"], 2);
    assert_eq!(wire.writes.load(SeqCst), 0);
}
#[test]
fn image_and_download_are_bound_to_the_original_account_chat_and_message() {
    let _io = PROFILE_IO.read().unwrap();
    let core = Core::demo().unwrap();
    let page = call(&core, "messages", json!({"chat_id":"701"}));
    let media = |index: usize| json!({"chat_id":"701","message_id":page["items"][index]["id"],"ref":page["items"][index]["media"][0]["ref"]});
    let img = call(&core, "message_image", media(3));
    assert_eq!(img["width"], 420);
    assert!(
        STANDARD
            .decode(string(&img["base64"]))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    assert_eq!(core.call("message_image", media(2))["ok"], false);
    let file = call(&core, "message_download", media(2));
    let original = std::fs::read(string(&file["path"])).unwrap();
    assert_eq!(digest(&original), file["sha256"]);
    assert_ne!(
        call(&core, "message_download", media(2))["path"],
        file["path"]
    );
    for (k, v) in [
        ("account_id", "demo2"),
        ("chat_id", "702"),
        ("message_id", "1002"),
        ("ref", "https://a1-vip6.easemob.com"),
    ] {
        let mut data = media(3);
        data[k] = json!(v);
        assert_eq!(core.call("message_download", data)["ok"], false);
    }
}

#[test]
fn official_sent_read_and_recipient_read_are_distinct() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let p = call(&core, "prepare_chat_read", json!({"chat_id":"701"}));
    assert_eq!(wire.writes.load(SeqCst), 0);
    done(&core, &p);
    assert_eq!(call(&core, "chats", json!({"unread":true}))["total"], 1);
    assert_eq!(
        core.call("prepare_chat_read", json!({"chat_id":"701"}))["error"]["code"],
        "NO_UNREAD"
    );
    for id in ["701", "812"] {
        let message = "蓝色海报\n讨论时带上色卡。";
        let p = call(
            &core,
            "prepare_message",
            json!({"chat_id":id,"message":message}),
        );
        assert_eq!(p["preview"]["message"], message);
        assert_eq!(
            core.call(
                "confirm",
                json!({"account_id":"demo2","ticket":p["ticket"],"target":p["target"]})
            )["ok"],
            false
        );
        let result = done(&core, &p);
        assert!(result["recipient_read"].is_null());
        let verified = call(
            &core,
            "message_receipt",
            json!({"chat_id":id,"message_id":result["message_id"]}),
        );
        assert_eq!(verified["recorded"], true);
        assert_eq!(verified["mine"], true);
        assert!(verified["delivered"].is_null() && verified["recipient_read"].is_null());
        let other = call(
            &core,
            "messages",
            json!({"account_id":"demo2","chat_id":id,"query":"讨论时带上色卡"}),
        );
        assert_eq!(other["items"], json!([]));
    }
    assert_eq!(wire.writes.load(SeqCst), 3);
    assert!(
        !call(&core, "actions", json!({}))
            .to_string()
            .contains("讨论时带上色卡")
    );
}
#[test]
fn altered_files_renamed_conversations_and_unknown_sends_cannot_replay() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let source = core.paths.inbox().unwrap().join("notes.txt");
    crate::storage::store(
        &core.paths.inbox().unwrap(),
        "notes.txt",
        "原始内容".as_bytes(),
        1024,
        None,
    )
    .unwrap();
    let request = json!({"chat_id":"812","file":"notes.txt"});
    assert_eq!(
        core.call(
            "prepare_message_file",
            json!({"chat_id":"701","file":"../test.txt"})
        )["ok"],
        false
    );
    let pending = call(&core, "prepare_message_file", request.clone());
    std::fs::write(&source, "已修改").unwrap();
    assert_eq!(confirm(&core, &pending)["error"]["code"], "STALE");
    let changed = call(
        &core,
        "prepare_message",
        json!({"chat_id":"701","message":"核对测试"}),
    );
    wire.change.store(true, SeqCst);
    assert_eq!(confirm(&core, &changed)["error"]["code"], "STALE");
    wire.change.store(false, SeqCst);
    assert_eq!(wire.writes.load(SeqCst), 0);
    let pending = call(&core, "prepare_message_file", request);
    wire.timeout.store(true, SeqCst);
    let verified = done(&core, &pending);
    assert!(verified["message_id"].is_string());
    let req = json!({"chat_id":"701","message":"未知结果不能重发"});
    let pending = call(&core, "prepare_message", req.clone());
    wire.unconfirmed.store(true, SeqCst);
    assert_eq!(confirm(&core, &pending)["error"]["code"], "UNCERTAIN");
    assert_eq!(
        core.call("prepare_message", req)["error"]["code"],
        "CHECK_PREVIOUS"
    );
    assert_eq!(wire.writes.load(SeqCst), 2);
}

#[test]
fn group_management_requires_a_fresh_owner_and_never_invites() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let course = call(&core, "chat_group", json!({"chat_id":"701"}));
    assert_eq!(course["chat"]["can_rename"], false);
    assert_eq!(
        core.call(
            "prepare_chat_rename",
            json!({"chat_id":"701","name":"新组","revision":course["chat"]["revision"]})
        )["error"]["code"],
        "GROUP_PERMISSION"
    );
    let team = call(&core, "chat_group", json!({"chat_id":"702"}));
    assert_eq!(team["chat"]["can_rename"], true);
    let rename = json!({"chat_id":"702","name":"校园色彩小组","revision":team["chat"]["revision"]});
    let pending = call(&core, "prepare_chat_rename", rename.clone());
    wire.change.store(true, SeqCst);
    assert_eq!(confirm(&core, &pending)["error"]["code"], "STALE");
    wire.change.store(false, SeqCst);
    assert_eq!(wire.writes.load(SeqCst), 0);
    let pending = call(&core, "prepare_chat_rename", rename.clone());
    done(&core, &pending);
    assert_eq!(core.call("prepare_chat_rename", rename)["ok"], false);
    let created = call(&core, "prepare_chat_create", json!({"name":"建筑摄影"}));
    let result = done(&core, &created);
    let row = call(&core, "chat_group", json!({"chat_id":result["chat_id"]}));
    assert_eq!(row["chat"]["is_owner"], true);
    assert_eq!(row["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        core.call(
            "prepare_chat_rename",
            json!({"chat_id":"","name":"不能意外创建的群","revision":""})
        )["ok"],
        false
    );
    assert_eq!(wire.writes.load(SeqCst), 2);
}
#[test]
fn malformed_and_cross_session_proto_is_not_returned() {
    let base = codec::Envelope {
        id: 9,
        ts: 1700000000123,
        body: Some(codec::Body {
            sender: Some(codec::Peer {
                id: "45".into(),
                ..Default::default()
            }),
            parts: vec![codec::Part {
                text: "文字".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let chat = json!({"id":"76","group":false});
    let decode = |raw: &str| codec::decode(raw, "scope", "45", &chat);
    for raw in ["", "YQ==", "invalid", "/////w=="] {
        assert!(decode(raw).is_none());
    }
    let old = decode(&STANDARD.encode(base.encode_to_vec())).unwrap();
    assert_eq!(old.data["text"], "文字");
    assert!(!old.own_receipt);
    let mut conflict = base.clone();
    conflict.to = codec::Peer {
        id: "99".into(),
        ..Default::default()
    }
    .encode_to_vec();
    assert!(decode(&STANDARD.encode(conflict.encode_to_vec())).is_none());
    let mut conflict = base;
    conflict.from = codec::Peer {
        id: "123".into(),
        ..Default::default()
    }
    .encode_to_vec();
    assert!(decode(&STANDARD.encode(conflict.encode_to_vec())).is_none());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Private Chromium with synthetic DOM, injected local fetch fixture and no network"]
fn edit_in_isolation() {
    use crate::browser::Browser;
    let mut b = chromium();
    let page = r#"<main id="app">
        <div data-chat-id="77"><span>实验群</span></div>
        <textarea></textarea>
        <button type="button" onclick="window.sent.push(document.querySelector('textarea').value)">发送</button>
        <label>上传文件<input type="file" accept=".txt" /></label>
    </main>"#;
    let init = r#"html=>{
        document.body.innerHTML=html;
        window.sent=[];window.uploads=[];window.account='101';
        const conversation={currentConversationId:'',conversations:[{id:77,name:'实验群',isGroup:true,lastMessageId:555}]};
        window.c=conversation;
        document.querySelector('#app').__vue_app__={config:{globalProperties:{$pinia:{state:{value:{conversation}}}}}};
        document.querySelector('[data-chat-id]').onclick=()=>conversation.currentConversationId='77';
        document.querySelector('input').onchange=(e)=>window.uploads.push(e.target.files[0].name);
        return true;
    }"#;
    let driver = format!(
        "arg=>((location,fetch)=>({DRIVER})(arg))(new URL('{OFFICIAL}'),async ()=>({{ok:true,json:async()=>({{msg:{{uid:'6101',puid:window.account}}}})}}))"
    );
    let call = |b: &mut Browser, op: &str| {
        let mut input = json!({"op":op,"id":"77","name":"实验群","group":true,"uid":"101","me":"6101","deadline":now()+90});
        if op == "file" {
            input["file"] =
                json!({"name":"notes.txt","content":"YWJj","mime":"text/plain","bytes":3});
        }
        if matches!(op, "fill" | "send") {
            input["message"] = json!("\";window.fake=true;//\n复核原文。");
        }
        b.eval(&driver, input).unwrap()["result"].clone()
    };
    b.eval(init, json!(page)).unwrap();
    assert_eq!(call(&mut b, "inspect"), "ready");
    assert_eq!(call(&mut b, "select"), "selected");
    assert_eq!(call(&mut b, "fill"), "filled");
    assert_eq!(call(&mut b, "fill"), "blocked");
    assert_eq!(call(&mut b, "file"), "blocked");
    for change in [
        "()=>window.account='other'",
        "()=>document.querySelector('button').disabled=true",
        "()=>window.c.currentConversationId='12'",
        "()=>document.querySelector('textarea').value='更换内容'",
        "()=>window.c.conversations.push({id:'78',name:'实验群',isGroup:true})",
        "()=>window.c.conversations[0].isGroup=false",
        "()=>document.querySelector('button').insertAdjacentHTML('afterend','<button>发送</button>')",
    ] {
        b.eval(init, json!(page)).unwrap();
        assert_eq!(call(&mut b, "select"), "selected");
        assert_eq!(call(&mut b, "fill"), "filled");
        b.eval(change, Value::Null).unwrap();
        assert_ne!(call(&mut b, "send"), "requested");
        assert_eq!(b.eval("()=>window.sent.length", Value::Null).unwrap(), 0);
    }
    b.eval(init, json!(page)).unwrap();
    assert_eq!(call(&mut b, "select"), "selected");
    assert_eq!(call(&mut b, "fill"), "filled");
    assert_eq!(call(&mut b, "send"), "requested");
    assert_eq!(
        b.eval("()=>window.sent", Value::Null).unwrap(),
        json!(["\";window.fake=true;//\n复核原文。"])
    );
    assert_eq!(b.eval("()=>!!window.fake", Value::Null).unwrap(), false);
    b.eval(init, json!(page)).unwrap();
    assert_eq!(call(&mut b, "select"), "selected");
    assert_eq!(call(&mut b, "file"), "requested");
    assert_eq!(
        b.eval("()=>window.uploads", Value::Null).unwrap(),
        json!(["notes.txt"])
    );
    assert_eq!(b.eval("()=>window.sent.length", Value::Null).unwrap(), 0);
}

#[test]
fn roster_contacts_individual_follow_and_safety() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    assert_eq!(
        core.call("chat_contacts", json!({"directory":true}))["ok"],
        false
    );
    let args = json!({"directory":true,"query":"夏"});
    let initial = call(&core, "chat_contacts", args.clone());
    let row = &initial["items"][0];
    assert_eq!(row["name"], "夏禾");
    assert_eq!(row["followed"], false);
    assert_eq!(row["mutual"], false);
    assert!(row["_person"].is_null());
    let mut follow =
        json!({"contact_ref":row["contact_ref"],"directory":true,"query":"夏","followed":true});
    follow["account_id"] = json!("demo2");
    assert_eq!(
        core.call("prepare_chat_follow", follow.clone())["error"]["code"],
        "STALE"
    );
    follow["account_id"] = json!("primary");
    let preview = call(&core, "prepare_chat_follow", follow.clone());
    assert_eq!(wire.writes.load(SeqCst), 0);
    let result = done(&core, &preview);
    assert_eq!(result["mutual"], false);
    assert_eq!(
        core.call("prepare_chat_follow", follow.clone())["error"]["code"],
        "STALE"
    );
    let updated = call(&core, "chat_contacts", args);
    assert_eq!(updated["items"][0]["followed"], true);
    follow["contact_ref"] = updated["items"][0]["contact_ref"].clone();
    follow["followed"] = json!(false);
    done(&core, &call(&core, "prepare_chat_follow", follow));
    assert_eq!(wire.writes.load(SeqCst), 2);
}
#[test]
fn invitations_and_members_are_bound_to_an_owned_non_course_group() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let list = call(&core, "chat_contacts", json!({}));
    let person = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "姜宁")
        .unwrap();
    let invite = json!({"chat_id":"702","contact_ref":person["contact_ref"]});
    let mut wrong = invite.clone();
    wrong["chat_id"] = json!("701");
    assert_eq!(
        core.call("prepare_chat_invite", wrong)["error"]["code"],
        "GROUP_PERMISSION"
    );
    let p = call(&core, "prepare_chat_invite", invite.clone());
    wire.change.store(true, SeqCst);
    assert_eq!(confirm(&core, &p)["error"]["code"], "STALE");
    wire.change.store(false, SeqCst);
    assert_eq!(wire.writes.load(SeqCst), 0);
    done(&core, &call(&core, "prepare_chat_invite", invite.clone()));
    assert_eq!(
        core.call("prepare_chat_invite", invite.clone())["ok"],
        false
    );
    let members = call(&core, "chat_group", json!({"chat_id":"702","query":"姜"}));
    assert_eq!(members["items"][0]["name"], "姜宁");
    let leave = json!({"chat_id":"702","member_id":"813"});
    assert_eq!(
        core.call(
            "prepare_chat_remove",
            json!({"chat_id":"702","member_id":"6101"})
        )["error"]["code"],
        "GROUP_PERMISSION"
    );
    done(&core, &call(&core, "prepare_chat_remove", leave));
    let pending = call(&core, "prepare_chat_invite", invite);
    wire.unconfirmed.store(true, SeqCst);
    assert_eq!(confirm(&core, &pending)["error"]["code"], "UNCERTAIN");
    assert_eq!(wire.writes.load(SeqCst), 3);
}
#[test]
fn settings_bookmarks_quote_and_recall_use_independent_records() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let chat = json!({"chat_id":"812"});
    for (op, field) in [
        ("prepare_chat_pin", "pinned"),
        ("prepare_chat_mute", "muted"),
    ] {
        for enabled in [true, false] {
            let args = json!({"chat_id":"812","enabled":enabled});
            done(&core, &call(&core, op, args.clone()));
            assert_eq!(call(&core, "chat_settings", chat.clone())[field], enabled);
            assert_eq!(core.call(op, args)["error"]["code"], "UNCHANGED");
        }
    }
    let page = call(&core, "messages", chat.clone());
    let source = &page["items"][0];
    let incoming = json!({"chat_id":"812","message_id":source["id"]});
    assert_eq!(
        core.call("prepare_message_recall", incoming.clone())["error"]["code"],
        "UNSUPPORTED_MESSAGE"
    );
    let mut mark = incoming.clone();
    mark["enabled"] = json!(true);
    call(&core, "message_bookmark", mark.clone());
    let favorite = call(&core, "message_bookmarks", json!({}));
    assert_eq!(favorite["items"].as_array().unwrap().len(), 1);
    assert!(!favorite.to_string().contains("海报背景"));
    assert_eq!(
        call(&core, "message_bookmarks", json!({"account_id":"demo2"}))["items"],
        json!([])
    );
    mark["enabled"] = json!(false);
    call(&core, "message_bookmark", mark);
    assert_eq!(wire.writes.load(SeqCst), 4);
    let mut reply = incoming;
    reply["message"] = json!("这样对比度会更高。");
    let preview = call(&core, "prepare_message_reply", reply);
    assert_eq!(preview["preview"]["original"]["text"], source["text"]);
    let sent = done(&core, &preview);
    let after = call(&core, "messages", chat.clone());
    assert_eq!(after["items"][1]["reply_to"], source["id"]);
    let recall = json!({"chat_id":"812","message_id":sent["message_id"]});
    let preview = call(&core, "prepare_message_recall", recall.clone());
    done(&core, &preview);
    assert_eq!(
        core.call("message_receipt", recall)["error"]["code"],
        "NOT_FOUND"
    );
    assert_eq!(wire.writes.load(SeqCst), 6);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Synthetic local Chromium with no remote requests or real SDK account"]
fn social_controls_only_act_on_exact_visible_targets() {
    let mut browser = chromium();
    let stub = r#"label=>{
        document.body.innerHTML='<main id="app"><button data-chat-id="77">实验组</button><div data-message-id="555" data-sender-id="6101">原文</div><textarea></textarea><button>发送</button></main>';
        const chats={currentConversationId:'77',conversations:[{id:77,name:'实验组',isGroup:true}]};
        document.querySelector('#app').__vue_app__={config:{globalProperties:{$pinia:{state:{value:{conversation:chats}}}}}};
        window.changed=[];
        const sdk={user:'6101',isOpened:()=>true,inviteUsersToGroup:async ({groupId,users})=>{
             window.changed.push(groupId+":"+users[0]);return {data:[{user:users[0],result:true}]}
        },removeGroupMember:async ({groupId,username})=>{window.changed.push(groupId+":"+username)}};
        window.WebIM={conn:sdk};
        for(const node of document.querySelectorAll('[data-chat-id],[data-message-id]')){
          node.addEventListener('contextmenu',e=>{
            const menu=document.createElement('button');menu.role='menuitem';menu.innerText=label;
            menu.onclick=()=>{
                window.changed.push(label);menu.remove();
                if(label==='撤回')document.body.insertAdjacentHTML('beforeend','<div role="status">撤回成功</div>');
                if(label==='引用')document.body.insertAdjacentHTML('beforeend','<blockquote data-quote-id="555">原文</blockquote>');
            }
            document.body.append(menu)
          })
        }
        return true
    }"#;
    let driver = format!(
        "arg=>((location,fetch)=>({DRIVER})(arg))(new URL('{OFFICIAL}'),async()=>({{ok:true,json:async()=>({{msg:{{uid:'6101',puid:'101'}}}})}}))"
    );
    let original = json!({"id":"555","sender_id":"6101","text":"原文"});
    let step = |name: &str| {
        json!({"op":if name=="reply"{"quote"}else{"control"},"action":name,"id":"77","name":"实验组",
      "group":true,"uid":"101","me":"6101","deadline":now()+90,"original":original,
      "change":{"enabled":true,"member_id":"812","original":original}})
    };
    for (op, label) in [
        ("chat_pin", "置顶聊天"),
        ("chat_mute", "开启消息免打扰"),
        ("message_recall", "撤回"),
        ("reply", "引用"),
        ("chat_invite", "邀请成员"),
        ("chat_remove", "移除成员"),
    ] {
        browser.eval(stub, json!(label)).unwrap();
        let response = browser.eval(&driver, step(op)).unwrap();
        assert_eq!(
            response["result"],
            if op == "reply" { "quoted" } else { "requested" },
            "{op}: {response}"
        );
        assert_eq!(
            browser
                .eval("()=>window.changed.length", Value::Null)
                .unwrap(),
            1
        );
    }
    browser.eval(stub, json!("撤回")).unwrap();
    browser
        .eval("()=>window.WebIM.conn.user='909'", Value::Null)
        .unwrap();
    assert_eq!(
        browser.eval(&driver, step("chat_remove")).unwrap()["result"],
        "changed"
    );
    let mut other = step("message_recall");
    other["change"]["original"]["sender_id"] = json!("909");
    assert_eq!(browser.eval(&driver, other).unwrap()["result"], "changed");
    assert_eq!(
        browser
            .eval("()=>window.changed.length", Value::Null)
            .unwrap(),
        0
    );
}

#[test]
fn full_length_file_is_reassembled_before_one_send_and_read_back() {
    let _io = PROFILE_IO.read().unwrap();
    let (core, wire) = Core::simulated().unwrap();
    let content = vec![b'x'; 8 * 1024 * 1024];
    let file = crate::storage::store(
        &core.paths.inbox().unwrap(),
        "long.txt",
        content.as_slice(),
        8 * MIB,
        None,
    )
    .unwrap();
    let input = json!({"chat_id":"812","file":"long.txt"});
    let preview = call(&core, "prepare_message_file", input.clone());
    assert_eq!(preview["preview"]["file"]["sha256"], file["sha256"]);
    assert_eq!(wire.writes.load(SeqCst), 0);
    let sent = done(&core, &preview);
    assert_eq!(wire.writes.load(SeqCst), 1);
    let data = call(&core, "messages", json!({"chat_id":"812"}));
    let record = data["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == sent["message_id"])
        .unwrap();
    assert_eq!(record["media"][0]["bytes"], content.len());
    let path = string(&file["path"]);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(8 * MIB + 1)
        .unwrap();
    assert_eq!(core.call("prepare_message_file", input)["ok"], false);
    assert_eq!(wire.writes.load(SeqCst), 1);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
#[ignore = "Synthetic input and bounded local file chunks in isolated Chromium"]
fn file_input_observes_one_change_only_after_ordered_segments() {
    let mut b = chromium();
    let fixture = r#"()=>{
        document.body.innerHTML='<main id="app"><div data-chat-id="77">实验组</div><textarea></textarea><label>发送文件<input type="file"></label></main>';
        window.parts=[];
        const chats={currentConversationId:'77',conversations:[{id:77,name:'实验组',isGroup:true}]};
        document.querySelector('#app').__vue_app__={config:{globalProperties:{$pinia:{state:{value:{conversation:chats}}}}}};
        document.querySelector('input').onchange=(e)=>window.parts.push(e.target.files[0].size);
        return true;
    }"#;
    b.eval(fixture, Value::Null).unwrap();
    let driver = format!(
        "arg=>((location,fetch)=>({DRIVER})(arg))(new URL('{OFFICIAL}'),async()=>({{ok:true,json:async()=>({{msg:{{uid:'6101',puid:'101'}}}})}}))"
    );
    let bytes = vec![b'a'; 550_000];
    let base = json!({"op":"file","id":"77","name":"实验组","group":true,"uid":"101","me":"6101","deadline":now()+90,
        "transfer":"local-stage","file":{"name":"demo.txt","mime":"text/plain","bytes":bytes.len(),"sha256":digest(&bytes)}});
    let blocks = bytes
        .chunks(256 * 1024)
        .enumerate()
        .map(|(index, block)| {
            let mut input = base.clone();
            input["op"] = json!("part");
            input["offset"] = json!(index * 256 * 1024);
            input["content"] = json!(STANDARD.encode(block));
            assert!(input.to_string().len() < 360_000);
            input
        })
        .collect::<Vec<_>>();
    assert_eq!(
        b.eval(&driver, blocks[1].clone()).unwrap()["result"],
        "changed"
    );
    assert_eq!(
        b.eval(&driver, blocks[0].clone()).unwrap()["result"],
        "staged"
    );
    assert_eq!(
        b.eval(&driver, blocks[0].clone()).unwrap()["result"],
        "changed"
    );
    assert_eq!(b.eval(&driver, base.clone()).unwrap()["result"], "changed");
    assert_eq!(b.eval("()=>window.parts.length", Value::Null).unwrap(), 0);
    b.eval(fixture, Value::Null).unwrap();
    for block in blocks {
        assert_eq!(b.eval(&driver, block).unwrap()["result"], "staged");
    }
    assert_eq!(
        b.eval(&driver, base.clone()).unwrap()["result"],
        "requested"
    );
    assert_ne!(b.eval(&driver, base).unwrap()["result"], "requested");
    assert_eq!(
        b.eval("()=>window.parts", Value::Null).unwrap(),
        json!([bytes.len()])
    );
    assert_eq!(
        b.eval(
            "async()=> (await document.querySelector('input').files[0].text()).replaceAll('a','')",
            Value::Null
        )
        .unwrap(),
        ""
    );
}

#[test]
fn media_kinds_are_searchable_and_unknown_hosts_never_gain_download_refs() {
    let parts = [
        (1, "色卡.png"),
        (2, "片段.mp4"),
        (4, "语音.amr"),
        (5, "大纲.pdf"),
    ]
    .into_iter()
    .map(|(kind, name)| codec::Part {
        kind,
        name: name.into(),
        address: format!("https://a3-vip6.easemob.com/cx-dev/cxstudy/chatfiles/d{kind}"),
        secret: "sensitive-key".to_owned(),
        size: 55,
        ..Default::default()
    })
    .chain(std::iter::once(codec::Part {
        kind: 5,
        address: "https://untrusted.invalid/download/file".into(),
        ..Default::default()
    }))
    .collect();
    let envelope = codec::Envelope {
        id: 80,
        ts: 1700000000000,
        body: Some(codec::Body {
            sender: Some(codec::Peer {
                id: "11".into(),
                ..Default::default()
            }),
            receiver: Some(codec::Peer {
                id: "12".into(),
                ..Default::default()
            }),
            parts,
            ..Default::default()
        }),
        ..Default::default()
    };
    let msg = codec::decode(
        &STANDARD.encode(envelope.encode_to_vec()),
        "scope",
        "12",
        &json!({"group":false,"id":"11"}),
    )
    .unwrap();
    for kind in ["image", "video", "audio", "file"] {
        assert!(codec::matches(&msg.data, "", kind));
    }
    assert!(codec::matches(&msg.data, "语音", "audio"));
    assert_eq!(msg.assets.len(), 4);
    assert_eq!(msg.data["media"][4]["downloadable"], false);
    assert!(msg.data["media"][4]["ref"].is_null());
    assert!(!msg.data.to_string().contains("sensitive-key"));
    assert!(!msg.data.to_string().contains("https:"));
}

#[test]
fn shared_lessons_are_bound_to_the_original_message_and_never_disclose_urls() {
    fn parse(attachment: Value, scope: &str, group: &str, id: u64) -> Value {
        let envelope = codec::Envelope {
            id,
            ts: 1700000000000,
            body: Some(codec::Body {
                sender: Some(codec::Peer {
                    id: "11".into(),
                    ..Default::default()
                }),
                receiver: Some(codec::Peer {
                    id: group.into(),
                    ..Default::default()
                }),
                extras: vec![codec::Extra {
                    name: "attachment".into(),
                    value: attachment.to_string().into_bytes(),
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let data = codec::decode(
            &STANDARD.encode(envelope.encode_to_vec()),
            scope,
            "31",
            &json!({"id":group,"group":true}),
        )
        .unwrap()
        .data;
        public(data)["cards"].clone()
    }
    let micro = json!({"att_micro_course":{"title":"学习卡片","url":"https://appswh.chaoxing.com/screen/vclass/view/demo-1"}});
    let entries = json!([micro,micro,{"att_web":{"title":"同步课堂","url":"https://x.chaoxing.com/ABCD"}},
        {"att_web":{"title":"直播间","url":"https://zhibo.chaoxing.com/88"}},
        {"att_web":{"url":"https://zhibo.chaoxing.com.evil.invalid/88"}},
        {"att_web":{"url":"https://zhibo.chaoxing.com/88"},"att_micro_course":{"url":"https://x.chaoxing.com/ABCD"}},
        {"att_web":{"url":"https://x.chaoxing.com/ABCD?extra=1"}},
        {"att_topic":{"content":"站内帖子","url":"https://x.chaoxing.com/ABCD"}}]);
    let cards = parse(entries.clone(), "session", "41", 8);
    assert_eq!(cards[0]["lesson_type"], "速课");
    assert_ne!(cards[0]["lesson_ref"], cards[1]["lesson_ref"]);
    assert_eq!(cards[2]["lesson_type"], "同步课堂");
    assert_eq!(cards[3]["lesson_type"], "直播间");
    assert!(
        cards
            .as_array()
            .unwrap()
            .iter()
            .skip(4)
            .all(|r| r["lesson_ref"].is_null())
    );
    assert!(
        !cards.to_string().contains("chaoxing.com") && !cards.to_string().contains("_lesson_entry")
    );
    for (scope, chat, id) in [
        ("other", "41", 8),
        ("session", "42", 8),
        ("session", "41", 9),
    ] {
        assert_ne!(
            cards[0]["lesson_ref"],
            parse(entries.clone(), scope, chat, id)[0]["lesson_ref"]
        );
    }
    let mut changed = entries.clone();
    changed[0]["att_micro_course"]["title"] = json!("改名后");
    assert_ne!(
        cards[0]["lesson_ref"],
        parse(changed, "session", "41", 8)[0]["lesson_ref"]
    );
}
