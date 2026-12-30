//! A school directory result and a followed person are distinct. Never search
//! by telephone, switch institutions or accept an arbitrary platform person ID.
use super::*;
use crate::journal::{Preview, readback};
const HOST: &str = "https://contactsyd.chaoxing.com";
const ORG: &str = "https://structureyd.chaoxing.com/apis/_roster/searchRosterUser";
const HOME: &str = "https://contactsyd.chaoxing.com/pc/contacts/home";

fn status(v: &Value) -> Option<bool> {
    match string(v).as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}
impl Client<'_> {
    pub(crate) fn chat_contacts(&self, directory: bool, query: &str, page: usize) -> Result {
        let term = query.trim();
        require(
            term == clean(term, 80)
                && !term.chars().any(char::is_control)
                && page < 100
                && (!directory
                    || (!term.is_empty()
                        && page == 0
                        && is_id(&self.who.fid)
                        && self.who.fid != "0")),
            "INVALID_INPUT",
            "查询本单位通讯录需输入关键词。仅联系人列表支持翻页。",
        )?;
        let plan = if directory {
            self.http
                .get(ORG)
                .query(&[
                    ("crossOrigin", "true"),
                    ("kw", term),
                    ("fid", self.who.fid.as_str()),
                    ("pinyinSearch", "1"),
                    ("searchMode", "3"),
                    ("pageSize", "100"),
                ])
                .header("Referer", "https://fe.chaoxing.com/")
        } else {
            self.http
                .get(format!("{HOST}/pc/contacts/getFollowers"))
                .query(&[
                    ("isfollower", "1"),
                    ("pageSize", "100"),
                    ("page", &page.to_string()),
                ])
                .header("Referer", HOME)
                .header("X-Requested-With", "XMLHttpRequest")
        };
        let raw = plan.single().send()?;
        require(
            raw.status == 200,
            "DIRECTORY_UNAVAILABLE",
            "通讯录不可用，未更换单位或访问范围。",
        )?;
        let value = raw.json()?;
        require(
            truth(&value["result"]),
            "DIRECTORY_UNAVAILABLE",
            "平台没有开放该通讯录查询。",
        )?;
        let rows = [
            &value["data"]["list"],
            &value["msg"]["list"],
            &value["data"],
            &value["msg"],
        ]
        .into_iter()
        .find_map(Value::as_array)
        .ok_or_else(unknown)?;
        let mut items = vec![];
        let mut seen = BTreeSet::new();
        let mut peers = BTreeSet::new();
        let mut skipped = 0;
        for row in rows.iter().take(100) {
            let person = string(&row["puid"]);
            let im = string(&row["uid"]);
            let name = string(&row["name"]);
            if person == self.who.uid {
                continue;
            }
            if !is_id(&person)
                || person == "0"
                || !valid_id(&im)
                || im == "0"
                || name.trim().is_empty()
                || name != clean(&name, 100)
                || name.chars().any(char::is_control)
                || (directory && !row["fid"].is_null() && string(&row["fid"]) != self.who.fid)
            {
                skipped += 1;
                continue;
            }
            require(
                seen.insert(person.clone()) && peers.insert(im.clone()),
                "IM_CONFLICT",
                "通讯录返回重复联系人，请重新核对。",
            )?;
            if !directory
                && !name.to_lowercase().contains(&term.to_lowercase())
                && !im.contains(term)
            {
                continue;
            }
            let follows = status(&row["isFollowedByMe"]);
            let back = status(&row["isMyFollower"]);
            let key = fingerprint(&(
                &self.scope,
                &self.who.fid,
                &person,
                &im,
                &name,
                follows,
                back,
                directory,
                term,
                page,
            ))?;
            items.push(
                json!({"name":name,"im_id":im,"followed":follows,"follows_me":back,
                "mutual":follows.zip(back).map(|(a,b)|a&&b),"contact_ref":key,"_person":person}),
            );
        }
        Ok(
            json!({"items":items,"page":page,"directory":directory,"skipped":skipped,
            "next_page":(!directory&&rows.len()>=100&&page<99).then_some(page+1),
            "complete":rows.len()<100&&skipped==0&&page==0,
            "scope":if directory{"本单位当前可见的查询结果"}else{"本页通讯录联系人"}}),
        )
    }
    pub(super) fn chat_contact(&self, b: &Value) -> Result {
        let page = b["page"].as_u64().ok_or_else(bad)? as usize;
        let results = self.chat_contacts(b["directory"] == true, &string(&b["query"]), page)?;
        let row = results["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .find(|r| r["contact_ref"] == b["contact_ref"])
            .ok_or_else(|| err("STALE", "联系人、所属单位或关注状态已变化。请重新查询。"))?;
        Ok(row.clone())
    }

    pub(crate) fn prepare_chat_follow(&self, q: crate::catalog::PrepareChatFollow) -> Result {
        let mut payload = json!({"page":q.page,"query":q.query,"directory":q.directory,"contact_ref":q.contact_ref,"followed":q.followed});
        let person = self.chat_contact(&payload)?;
        require(
            person["followed"] == !q.followed,
            "FOLLOW_STATE",
            "当前关注状态不明确或已符合要求。",
        )?;
        let name = string(&person["name"]);
        let uid = string(&person["im_id"]);
        let verb = if q.followed {
            "关注联系人"
        } else {
            "取消关注"
        };
        payload["name"] = person["name"].clone();
        payload["im_id"] = person["im_id"].clone();
        Preview{client:self,kind:"chat_follow",target:json!(["follow",uid]),
            label:format!("{verb} · {name} [{uid}]"),ttl:90,payload,
            display:json!({"person":name,"im_id":uid,"followed":q.followed,"notice":if q.followed{
                "本次仅关注该用户，对方可能收到通知。双方都关注后才表示互相关注。"
            }else{"将取消本人对这位联系人的关注，可能影响互相关注关系。"},"demo":self.app.is_demo()})
        }.save()
    }
    pub(crate) fn commit_chat_follow(&self, b: &Value) -> Result {
        let person = self.chat_contact(b)?;
        let followed = b["followed"].as_bool().ok_or_else(bad)?;
        require(
            person["followed"] == !followed
                && person["name"] == b["name"]
                && person["im_id"] == b["im_id"],
            "STALE",
            "联系人身份或关注状态已变化。",
        )?;
        let target = string(&person["_person"]);
        let verb = if followed {
            "addUserFollow"
        } else {
            "delUserFollow"
        };
        // The contact site uses a mutating GET. Never follow or retry a redirect.
        self.begin_write()?;
        let attempt = self
            .http
            .get(format!("{HOST}/pc/user/{verb}"))
            .query(&[("followedPuid", &target)])
            .header("Referer", HOME)
            .header("X-Requested-With", "XMLHttpRequest")
            .single()
            .send();
        if let Err(e) = attempt
            && e.fatal()
        {
            return Err(e);
        }
        self.pause(700);
        let updated = self.chat_contacts(
            b["directory"] == true,
            &string(&b["query"]),
            b["page"].as_u64().ok_or_else(bad)? as usize,
        )?;
        let actor = updated["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .find(|r| {
                r["_person"] == target
                    && r["im_id"] == person["im_id"]
                    && r["name"] == person["name"]
            });
        let mut result = readback(
            "uncertain",
            actor.is_some_and(|r| r["followed"] == followed),
        );
        if result["verified"] == true {
            result["message"] = json!(if followed {
                "已从同一联系人记录核实关注。"
            } else {
                "已从同一联系人记录核实取消关注。"
            });
            result["mutual"] = actor.unwrap()["mutual"].clone();
        }
        Ok(result)
    }
}
