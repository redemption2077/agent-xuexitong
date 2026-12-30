//! Treat only an explicitly identified, unsubmitted personal text draft as
//! editable. A group draft, an ordinary answer or opaque rich text is protected.
use super::*;

fn personal(v: &Value, uid: &str) -> Option<String> {
    let own = &v["pptUserAttend"];
    let draft = first(own, &["draft", "draftContent"]);
    if same_id(own, &["uid", "puid", "userId"]).as_deref() != Some(uid)
        || int(&own["status"]) != Some(0)
        || submitted(own, &["status"], "submittime") != Some(false)
        || truth(&own["isdelete"])
        || plain_input(&draft, 3000).is_err()
        || ["draft", "draftContent"]
            .iter()
            .any(|k| populated(&own[*k]) && own[*k] != draft)
    {
        return None;
    }
    Some(draft)
}
pub(super) fn own(uid: &str, a: &Value, d: &Value) -> Option<String> {
    let draft = personal(d, uid)?;
    if populated(&a["pptUserAttend"]) && personal(a, uid).as_deref() != Some(&draft) {
        return None;
    }
    Some(draft)
}
pub(super) fn without(v: &Value) -> Value {
    let mut copy = v.clone();
    if let Some(record) = copy["pptUserAttend"].as_object_mut() {
        record.remove("draft");
        record.remove("draftContent");
    }
    copy
}
pub(super) fn receipt(snapshot: &Snapshot, b: &Value) -> bool {
    let d = &snapshot.data;
    d["course"] == b["course"]
        && d["activity"] == b["activity"]
        && d["title"] == b["title"]
        && d["grouped"] == b["grouped"]
        && snapshot.group_id == b["group_id"]
        && d["is_leader"] == b["is_leader"]
        && d["group_name"] == b["group_name"]
        && d["participated"] == false
        && d["my_submission"] == false
        && d["can_edit"] == true
        && d["my_draft"] == b["text"]
        && !string(&b["text"]).is_empty()
}
