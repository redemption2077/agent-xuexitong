//! Student self-service only. No other student's identifiers or names are
//! needed, and no invitations or roster changes are made on their behalf.
use super::*;
fn name(value: &str) -> Result<()> {
    plain_input(value, 60)?;
    require(
        value == value.trim() && !value.contains('\n'),
        "BAD_GROUP",
        "请输入不含换行和首尾空格的准确小组名。",
    )
}
fn available_group(row: &Value) -> Option<Value> {
    let key = same_id(row, &["groupId", "id"])?;
    let title = first(row, &["groupName", "name"]);
    name(&title).ok()?;
    let count = int(&row["memberCount"])
        .or_else(|| int(&row["stuNum"]))
        .filter(|n| *n >= 0);
    let capacity = int(&row["maxCount"])
        .or_else(|| int(&row["memberLimit"]))
        .filter(|n| *n > 0);
    let available = flag(&row["canJoin"]) != Some(false)
        && !truth(&row["isFull"])
        && !truth(&row["isdelete"])
        && !matches!((count,capacity),(Some(n),Some(m)) if n>=m);
    Some(json!({"name":title,"members":count,"capacity":capacity,"available":available,"_key":key}))
}
pub(super) fn inspect(data: &mut Value, row: &Value, a: &Value, d: &Value, active: bool) {
    let unassigned = data["grouped"] == true
        && d.get("taskGroupInfo").is_some_and(|v| !populated(v))
        && [a, d].iter().all(|v| {
            !populated(&v["taskGroupInfo"])
                && !populated(&v["pptUserAttend"])
                && !truth(&v["hasGroup"])
                && !truth(&v["joined"])
                && !populated(&v["draft"])
                && (v["groupId"].is_null() || int(&v["groupId"]) == Some(0))
                && (v["commitLogCount"].is_null() || int(&v["commitLogCount"]) == Some(0))
        });
    let enabled = active && unassigned && data["can_open"] == true && check_open(row).is_ok();
    data["unassigned"] = json!(unassigned);
    if enabled {
        let list = [d, a].iter().find_map(|v| {
            v["taskGroupList"]
                .as_array()
                .or_else(|| v["groupList"].as_array())
        });
        let candidates: Vec<_> = list
            .into_iter()
            .flatten()
            .take(200)
            .filter_map(available_group)
            .collect();
        data["group_choices"] = json!(candidates);
        data["can_join"] = json!(
            [a, d]
                .iter()
                .all(|v| flag(&v["canJoinGroup"]) != Some(false))
        );
        data["can_create"] = json!(
            [a, d]
                .iter()
                .any(|v| flag(&v["canCreateGroup"]) == Some(true))
                && [a, d]
                    .iter()
                    .all(|v| flag(&v["canCreateGroup"]) != Some(false))
        );
    }
}
pub(super) fn target(data: &Value, op: &str, title: &str) -> Result {
    name(title)?;
    require(
        data["unassigned"] == true
            && ((op == "join" && data["can_join"] == true)
                || (op == "create" && data["can_create"] == true)),
        "GROUP_PERMISSION",
        "未核实组队权限，或已经属于其他小组。请在官方任务页核对。",
    )?;
    let list = data["group_choices"].as_array().ok_or_else(unknown)?;
    let mut found = list.iter().filter(|v| v["name"] == title);
    let choice = found.next();
    require(
        found.next().is_none(),
        "AMBIGUOUS",
        "存在同名小组，无法唯一定位。",
    )?;
    if op == "create" {
        require(
            choice.is_none(),
            "GROUP_EXISTS",
            "该组名已存在，请使用不同名称。",
        )?;
    } else if !list.is_empty() {
        require(
            choice.is_some_and(|v| v["available"] == true),
            "GROUP_FULL",
            "未找到可加入的唯一小组，可能已经满员。",
        )?;
    }
    Ok(json!({"name":title,"id":choice.map(|v|&v["_key"])}))
}
pub(super) fn receipt(snapshot: &Snapshot, b: &Value) -> bool {
    let team = &b["team"];
    let data = &snapshot.data;
    data["course"] == b["course"]
        && data["activity"] == b["activity"]
        && data["title"] == b["title"]
        && data["grouped"] == true
        && !snapshot.group_id.is_empty()
        && data["group_name"] == team["name"]
        && (team["id"].is_null() || snapshot.group_id == team["id"])
        && (b["op"] != "create" || data["is_leader"] == true)
}
