//! Project only supported fields, ignoring all additional service data during decoding.
//! The account center's puid and the profile service's internal uid are different keys.
use super::*;
use crate::net::Response;
use serde::Deserialize;
use serde::de::DeserializeOwned;

pub(super) const HOST: &str = "https://learn.chaoxing.com/apis/user";
#[derive(Deserialize)]
#[serde(untagged)]
enum Scalar {
    Text(String),
    Number(u64),
    Bool(bool),
}
impl Scalar {
    fn value(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Number(v) => v.to_string(),
            Self::Bool(v) => v.to_string(),
        }
    }
    fn flag(&self) -> Option<bool> {
        match self.value().as_str() {
            "1" | "true" => Some(true),
            "0" | "false" => Some(false),
            _ => None,
        }
    }
}
#[derive(Deserialize)]
struct Payload<T> {
    result: Scalar,
    msg: T,
}
fn read_msg<T: DeserializeOwned>(reply: Response) -> Result<T> {
    require(
        reply.status == 200,
        "PROFILE_UNAVAILABLE",
        "平台未提供本人资料。",
    )?;
    let payload = serde_json::from_slice::<Payload<T>>(&reply.bytes).map_err(|_| unavailable())?;
    require(
        payload.result.flag() == Some(true),
        "PROFILE_UNAVAILABLE",
        "当前会话未取得这项本人资料。",
    )?;
    Ok(payload.msg)
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelfFields {
    uid: Scalar,
    puid: Scalar,
    nick: Option<String>,
    dept: Option<String>,
    hidden_name: Option<Scalar>,
    hidden_dept: Option<Scalar>,
    hidden_school_name: Option<Scalar>,
}
pub(super) struct Record {
    pub service_id: String,
    pub nick: Option<String>,
    pub bio: Option<String>,
    pub visibility: Value,
}
impl Record {
    pub fn bio_revision(&self, c: &Client<'_>) -> Result<String> {
        fingerprint(&(&c.scope, &self.service_id, &self.bio, &self.visibility))
    }
    fn parse(fields: SelfFields, who: &Identity) -> Result<Self> {
        let service_id = fields.uid.value();
        require(
            fields.puid.value() == who.uid && is_id(&service_id) && service_id != "0",
            "ACCOUNT_UNVERIFIED",
            "本人资料服务与当前登录身份不一致。",
        )?;
        let mask = |f: Option<Scalar>| f.and_then(|v| v.flag());
        Ok(Self {
            service_id,
            nick: fields.nick.and_then(|s| safe_text(&s, 60)),
            bio: fields.dept.and_then(|s| safe_text(&s, 180)),
            visibility: json!({"name_hidden":mask(fields.hidden_name),"bio_hidden":mask(fields.hidden_dept),"school_hidden":mask(fields.hidden_school_name)}),
        })
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Setting {
    code: Scalar,
    type_name: String,
    status: Scalar,
}

#[derive(Deserialize)]
struct Receipt {
    result: Scalar,
}
pub(super) fn receipt(reply: Result<Response>) -> Result<Option<bool>> {
    match reply {
        Ok(r) if r.status == 200 => Ok(serde_json::from_slice::<Receipt>(&r.bytes)
            .ok()
            .and_then(|v| v.result.flag())),
        Err(e) if e.fatal() => Err(e),
        _ => Ok(None),
    }
}
impl Client<'_> {
    pub(super) fn guard_profile_owner(&self) -> Result<()> {
        require(
            self.http.cookie("_uid").as_deref() == Some(&self.who.uid)
                && self
                    .http
                    .cookies()
                    .iter()
                    .all(|c| c.name != "fid" || c.value == self.who.fid),
            "ACCOUNT_UNVERIFIED",
            "当前账号或机构已变化，无法核对本人资料。",
        )
    }
    pub(super) fn own_record(&self) -> Result<Record> {
        self.guard_profile_owner()?;
        let response = self.http.self_profile(&self.who.uid)?;
        self.guard_profile_owner()?;
        Record::parse(read_msg(response)?, &self.who)
    }
    pub(super) fn privacy_items(&self, record: &Record) -> Result<Vec<Value>> {
        let response = self
            .http
            .get(format!("{HOST}/getUserRights"))
            .query(&[
                ("uid", record.service_id.as_str()),
                ("puid", ""),
                ("rights", "4,32"),
            ])
            .single()
            .limit(256 * 1024)
            .send()?;
        self.guard_profile_owner()?;
        let settings: Vec<Setting> = read_msg(response)?;
        let mut rows = Vec::<Value>::new();
        for setting in settings {
            let code = setting.code.value();
            if !matches!(code.as_str(), "4" | "32") {
                continue;
            }
            let Some(label) = safe_text(&setting.type_name, 72).filter(|s| !s.is_empty()) else {
                continue;
            };
            let Some(enabled) = setting.status.flag() else {
                continue;
            };
            require(
                !rows.iter().any(|v| v["code"] == code),
                "PROFILE_UNAVAILABLE",
                "平台隐私项存在重复编号，未提供修改。",
            )?;
            let rev = fingerprint(&(&self.scope, &record.service_id, &label, &code, enabled))?;
            rows.push(json!({"code":code,"label":label,"enabled":enabled,"revision":rev}));
        }
        require(
            !rows.is_empty(),
            "PRIVACY_UNAVAILABLE",
            "未取得可独立核对的本人隐私项。",
        )?;
        Ok(rows)
    }
    pub(crate) fn profile_privacy(&self) -> Result {
        let own = self.own_record()?;
        Ok(
            json!({"items":self.privacy_items(&own)?,"scope":"platform","account_id":self.app.account_id()}),
        )
    }
}
