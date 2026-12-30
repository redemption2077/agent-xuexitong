//! Self-service profile projection and single-use changes. Private credential fields,
//! contact details and other account identifiers are never accepted as tool inputs.
mod avatar;
mod overview;
mod service;
#[cfg(test)]
mod tests;

use crate::{auth::Client, common::*, journal::Preview};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use service::{HOST, Record};
use std::sync::LazyLock;

fn unavailable() -> Problem {
    err(
        "PROFILE_UNAVAILABLE",
        "暂时无法核对本人资料，请在官方账号管理页查看。",
    )
}

pub(crate) fn safe_text(raw: &str, limit: usize) -> Option<String> {
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)https?://|cookie|token|bearer\s+|password|authorization|access.key|验证码|口令|密码|密钥|证件号|身份证|手机号|[a-z0-9_\-]{22,}").unwrap()
    });
    let text = raw.trim();
    (text == clean(text, limit)
        && !text.chars().any(char::is_control)
        && !text.contains(['<', '>', '@'])
        && !SECRET.is_match(text)
        && text.chars().filter(|c| c.is_numeric()).count() < 5)
        .then(|| text.to_owned())
}
fn identity(who: &Identity, include_ids: bool) -> Value {
    let mut result = json!({"verified":true,"name":safe_text(&who.name,60).unwrap_or_default(),"school":safe_text(&who.school,100).unwrap_or_default()});
    if include_ids {
        // Only the two pre-existing platform identifiers, never the service's internal uid.
        for (key, value) in [("uid", &who.uid), ("fid", &who.fid)] {
            if is_id(value) && !matches!(value.len(), 11 | 15 | 18) {
                result[key] = json!(value);
            }
        }
    }
    result
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Change {
    Bio {
        bio: String,
        revision: String,
    },
    Privacy {
        code: String,
        enabled: bool,
        revision: String,
    },
    Avatar {
        file: String,
    },
    Window,
}
impl Change {
    fn kind(&self) -> &'static str {
        match self {
            Change::Bio { .. } => "profile_bio",
            Change::Privacy { .. } => "profile_privacy",
            Change::Avatar { .. } => "profile_avatar",
            Change::Window => "profile_window",
        }
    }
}

struct Review {
    title: String,
    display: Value,
    seal: String,
    owner: Option<Record>,
    photo: Option<avatar::Portrait>,
}

impl Client<'_> {
    fn profile_preflight(&self) -> Result<()> {
        #[cfg(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        ))]
        if self.app.is_demo() {
            return self.app.check_windows(false);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            crate::browser::chromium()?;
            self.app.check_windows(false)
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            crate::native::preflight()
        }
        #[cfg(not(any(
            target_os = "macos",
            target_os = "linux",
            target_os = "ios",
            target_os = "android"
        )))]
        {
            Err(err("UNSUPPORTED", "当前平台尚未提供官方账号窗口。"))
        }
    }

    fn profile_review(&self, change: &Change) -> Result<Review> {
        let mut owner = None;
        let mut picture = None;
        let mut binding = String::new();
        self.guard_profile_owner()?;
        let (title, display) = match change {
            Change::Bio { bio, revision } => {
                require(
                    !bio.is_empty() && safe_text(bio, 120).as_deref() == Some(bio.as_str()),
                    "INVALID_INPUT",
                    "请输入 1 至 120 个字符的单行简介，勿填写联系方式、证件、登录信息或链接。",
                )?;
                let record = self.own_record()?;
                let before = record.bio.as_ref().ok_or_else(unavailable)?;
                require(*before != *bio, "NO_CHANGE", "个人简介没有变化。")?;
                require(
                    record.bio_revision(self)? == *revision,
                    "STALE",
                    "原简介、隐私设置或登录身份已变化，请刷新资料。",
                )?;
                let view = json!({"before":before,"after":bio,"message":"将更新平台的个人简介，内容可能对其他人可见。本机别名不变。"});
                owner = Some(record);
                ("更新学习通个人简介".to_owned(), view)
            }
            Change::Privacy {
                code,
                enabled,
                revision,
            } => {
                require(
                    matches!(code.as_str(), "4" | "32"),
                    "INVALID_INPUT",
                    "只能选择平台当前提供的本人隐私项。",
                )?;
                let record = self.own_record()?;
                let row = self
                    .privacy_items(&record)?
                    .into_iter()
                    .find(|v| v["code"] == *code)
                    .ok_or_else(|| err("PRIVACY_UNAVAILABLE", "平台未返回指定隐私项。"))?;
                require(
                    row["revision"] == *revision,
                    "STALE",
                    "隐私项、当前状态或登录身份已变化，请刷新后再核对。",
                )?;
                require(
                    row["enabled"] != *enabled,
                    "NO_CHANGE",
                    "隐私开关已是目标状态。",
                )?;
                let title = format!(
                    "{}平台隐私项 · {}",
                    if *enabled { "打开" } else { "关闭" },
                    string(&row["label"])
                );
                owner = Some(record);
                (
                    title,
                    json!({"label":row["label"],"before":row["enabled"],"after":enabled,
                   "message":"将切换一次平台隐私开关。请核对原文及目标状态，操作期间勿在其他设备切换。"}),
                )
            }
            Change::Avatar { file } => {
                let next = self.staged_portrait(file)?;
                let record = self.own_record()?;
                let prior = self.current_portrait()?;
                require(
                    next.fingerprint() != prior.fingerprint(),
                    "NO_CHANGE",
                    "头像与当前图片一致。",
                )?;
                binding = fingerprint(&(&next.original, prior.fingerprint()))?;
                let mut view = next.sample()?;
                view["message"] = json!(
                    "将居中裁剪为正方形，移除原图元数据并上传 PNG。头像可能公开展示。暂存原文件保留在本人待交目录。"
                );
                owner = Some(record);
                picture = Some(next);
                ("更换学习通头像".to_owned(), view)
            }
            Change::Window => {
                self.profile_preflight()?;
                let message = if self.app.is_demo() {
                    "仅模拟打开本人账号窗口，不会访问真实网站或修改资料。"
                } else {
                    "将打开当前登录人的官方账号管理页，窗口最多保留 15 分钟。资料、机构绑定和安全验证须本人操作，请及时保存。"
                };
                (
                    "打开本人官方账号管理页".to_owned(),
                    json!({"message":message,"manual":true,"max_minutes":15}),
                )
            }
        };
        self.guard_profile_owner()?;
        let seal = fingerprint(&(
            &self.scope,
            change,
            &binding,
            owner.as_ref().map(|v| &v.service_id),
            &title,
            &display,
        ))?;
        Ok(Review {
            title,
            display,
            seal,
            owner,
            photo: picture,
        })
    }

    pub(crate) fn prepare_profile(&self, change: Change) -> Result {
        let review = self.profile_review(&change)?;
        let kind = change.kind();
        let target = match &change {
            Change::Privacy { code, .. } => json!([kind, code]),
            _ => json!([kind]),
        };
        Preview {
            client: self,
            kind,
            target,
            label: review.title,
            payload: json!({"change":change,"seal":review.seal}),
            display: review.display,
            ttl: 300,
        }
        .save()
    }

    pub(crate) fn commit_profile(&self, kind: &str, body: &Value) -> Result {
        let change: Change = serde_json::from_value(body["change"].clone()).map_err(|_| bad())?;
        require(change.kind() == kind, "STALE", "资料操作类型不匹配。")?;
        let fresh = self.profile_review(&change)?;
        require(
            body["seal"] == fresh.seal,
            "STALE",
            "本人资料或待上传图片已发生变化，请重新预览。",
        )?;
        if matches!(change, Change::Window) {
            #[cfg(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "ios",
                target_os = "android"
            ))]
            return self.open_window("profile", &json!({"deadline":now()+900}));
            #[cfg(not(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "ios",
                target_os = "android"
            )))]
            return Err(err("UNSUPPORTED", "当前平台尚未提供账号窗口。"));
        }
        let owner = fresh.owner.ok_or_else(unavailable)?;
        let request = match &change {
            Change::Bio { bio, .. } => self
                .http
                .post(format!("{HOST}/updateUser"))
                .form(&[("uid", &owner.service_id), ("dept", bio)]),
            Change::Privacy { code, .. } => self
                .http
                .get(format!("{HOST}/updateUserRights"))
                .query(&[("uid", &owner.service_id), ("code", code)]),
            Change::Avatar { .. } => self.http.post(format!("{HOST}/uploadhead")).multipart(
                fresh
                    .photo
                    .ok_or_else(unavailable)?
                    .form(&owner.service_id)?,
            ),
            Change::Window => return Err(bad()),
        };
        self.begin_write()?;
        let receipt = service::receipt(request.limit(256 * 1024).single().send())?;
        self.guard_profile_owner()?;
        let result = (|| -> Result<bool> {
            let after = self.own_record()?;
            require(
                after.service_id == owner.service_id,
                "ACCOUNT_CHANGED",
                "本人资料身份已变化。",
            )?;
            Ok(match &change {
                Change::Bio { bio, .. } => after.bio.as_ref() == Some(bio),
                Change::Privacy { code, enabled, .. } => {
                    self.privacy_items(&after)?.iter().any(|row| {
                        row["code"] == *code
                            && row["enabled"] == *enabled
                            && row["label"] == fresh.display["label"]
                    })
                }
                Change::Avatar { .. } => {
                    self.current_portrait()?.fingerprint() == fresh.display["sha256"]
                }
                Change::Window => false,
            })
        })();
        let (state, message) = match (receipt, result) {
            (Some(false), _) => (
                "rejected",
                "平台未接受本次修改。请检查权限或在官方账号页核对。",
            ),
            (_, Ok(true)) => ("verified", "已回查本人资料并核实目标内容。"),
            _ => (
                "uncertain",
                "修改未能核实。请查看官方账号页，勿重复操作，尤其不要重复切换隐私开关。",
            ),
        };
        Ok(json!({"state":state,"verified":state=="verified","message":message}))
    }
}
