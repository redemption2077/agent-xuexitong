//! Personal student course management. Protocol evidence and limitations in docs/ENROLLMENT.md.
//! Re-read a fixed target before the one permitted write and independently read it back.
mod directory;
mod invite;
mod square;
pub(crate) use square::{CourseKind, Provider, first_page};
#[cfg(test)]
mod tests;
mod trailer;

use crate::{auth::Client, common::*, journal::Preview, net::Response};
use directory::{ARCHIVE, Directory, ROOT, flag};
use invite::Invitation;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const API: &str = "https://mooc1-api.chaoxing.com";

fn short(value: &str, limit: usize) -> String {
    clean(
        &value.split_whitespace().collect::<Vec<_>>().join(" "),
        limit,
    )
}

fn course_key(raw: &str) -> Result<&str> {
    require(
        raw.split_once(':')
            .is_some_and(|(a, b)| is_id(a) && a != "0" && is_id(b) && b != "0"),
        "INVALID_INPUT",
        "请提供 course_library 返回的完整课程与班级编号。",
    )?;
    Ok(raw)
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Change {
    Join {
        code: String,
    },
    Leave {
        course: String,
        acknowledge_loss: bool,
    },
    Pin {
        course: String,
        pinned: bool,
    },
    Move {
        course: String,
        folder_id: String,
    },
    Folder {
        folder_id: String,
        name: String,
    },
    Archive {
        course: String,
        archived: bool,
    },
}

impl Change {
    fn kind(&self) -> &'static str {
        match self {
            Self::Join { .. } => "course_join",
            Self::Leave { .. } => "course_leave",
            Self::Pin { .. } => "course_pin",
            Self::Move { .. } => "course_move",
            Self::Folder { folder_id, .. } if folder_id.is_empty() => "course_folder_create",
            Self::Folder { .. } => "course_folder_rename",
            Self::Archive { .. } => "course_archive",
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Join { code } => invite::check_code(code),
            Self::Folder { folder_id, name } => {
                require(
                    folder_id.is_empty() || (is_id(folder_id) && folder_id != "0"),
                    "INVALID_INPUT",
                    "未分类目录不能改名。",
                )?;
                require(
                    !name.is_empty()
                        && name.trim() == name
                        && name == &clean(name, 32)
                        && !name.chars().any(|c| c.is_control() || "/\\<>".contains(c)),
                    "INVALID_INPUT",
                    "文件夹名称须为 1 到 32 个字符的单行文字，不含路径或敏感链接。",
                )
            }
            Self::Leave {
                course,
                acknowledge_loss,
            } => {
                course_key(course)?;
                require(
                    *acknowledge_loss,
                    "ACKNOWLEDGEMENT_REQUIRED",
                    "退课可能删除学习记录和成绩，请先核对并明确确认此风险。",
                )
            }
            Self::Move { course, folder_id } => {
                course_key(course)?;
                require(
                    folder_id == ROOT || (is_id(folder_id) && folder_id != "0"),
                    "INVALID_INPUT",
                    "请提供目标文件夹编号。",
                )
            }
            Self::Pin { course, .. } | Self::Archive { course, .. } => {
                course_key(course).map(|_| ())
            }
        }
    }
}

struct Review {
    key: String,
    title: String,
    display: Value,
    revision: String,
    target: Value,
    invite: Option<Invitation>,
    before: Directory,
}
impl Review {
    fn seal(&self, action: &Change) -> Result<String> {
        fingerprint(&(
            action,
            &self.target,
            &self.title,
            &self.revision,
            &self.display,
        ))
    }
}

impl Client<'_> {
    fn enrollment_review(&self, change: &Change) -> Result<Review> {
        use Change::*;
        change.validate()?;
        let local = matches!(change, Archive { .. });
        let dir = if local {
            self.directory()?
        } else {
            self.student_directory()?
        };
        if !local {
            dir.writable()?;
        }
        let mut invite = None;
        let (key, title, display, revision, target) = match change {
            Join { code } => {
                let course = self.read_invitation(code)?;
                require(
                    dir.find(&course.key).is_none(),
                    "ALREADY_ENROLLED",
                    "此账号已在该班级，无需重复加入。",
                )?;
                let mut data = course.view(self)?;
                let title = format!("加入课程 · {} [{}]", course.name, course.key);
                let revision = string(&data["revision"]);
                data["message"] = json!("将使用本人收到的邀请码加入此班级，可能同时加入班级群。");
                let key = course.key.clone();
                invite = Some(course);
                (
                    key.clone(),
                    title,
                    data,
                    revision,
                    json!(["enrollment", key]),
                )
            }
            Folder { folder_id, name } => {
                let rename = !folder_id.is_empty();
                let old = if rename { dir.folder(folder_id)? } else { "" };
                require(
                    !dir.folders
                        .values()
                        .any(|v| v.to_lowercase() == name.to_lowercase()),
                    "DUPLICATE_NAME",
                    "已有同名课程文件夹。",
                )?;
                let title = if rename {
                    format!("重命名课程文件夹 · {old} → {name} [{folder_id}]")
                } else {
                    format!("新建课程文件夹 · {name}")
                };
                let target = if rename {
                    json!(["course_folder", folder_id])
                } else {
                    json!(["course_folder_new", name.to_lowercase()])
                };
                let revision = fingerprint(&(&self.scope, folder_id, old))?;
                (
                    String::new(),
                    title,
                    json!({"folder_id":folder_id,"previous_name":old,"name":name,"scope":"platform",
                    "message":"修改学习通个人课程文件夹，文件夹内课程的班级与学习记录不变。"}),
                    revision,
                    target,
                )
            }
            Leave { course, .. }
            | Pin { course, .. }
            | Move { course, .. }
            | Archive { course, .. } => {
                let registration = dir.get(course)?;
                let view = self.row_view(&dir, registration, &self.archive()?)?;
                let mut data = json!({"name":registration.course.name,"key":course,
                    "class_name":registration.class_name,"teacher":registration.course.teacher,"school":view["school"],
                    "scope":if local {"local"}else{"platform"}});
                let (action, target) = match change {
                    Leave { .. } => {
                        require(
                            registration.can_leave(),
                            "LEAVE_UNAVAILABLE",
                            "平台未明确允许此学生退课，或当前课程已结束。",
                        )?;
                        self.check_web_membership(registration, true)?;
                        data["acknowledged_loss"] = json!(true);
                        data["in_selected_term"] = json!(self.selection()?.contains(course));
                        data["message"] = json!(
                            "退课可能删除本班的学习记录和成绩，重新加入未必能恢复。若曾单独选择本学期范围，退课后请重新核对。"
                        );
                        (
                            "退出课程（学习记录和成绩可能被删除）".into(),
                            json!(["enrollment", course]),
                        )
                    }
                    Pin { pinned, .. } => {
                        require(
                            registration.can_pin(),
                            "PIN_UNAVAILABLE",
                            "平台未提供可修改的置顶状态。",
                        )?;
                        require(
                            registration.pinned != Some(*pinned),
                            "NO_CHANGE",
                            "该课程已是目标置顶状态。",
                        )?;
                        data["pinned"] = json!(pinned);
                        let label = if *pinned {
                            "置顶课程"
                        } else {
                            "取消课程置顶"
                        };
                        data["message"] = json!(format!("将在学习通个人课程列表中{label}。"));
                        (label.into(), json!(["course_pin", course]))
                    }
                    Move { folder_id, .. } => {
                        let old = registration.folder_id.as_deref().ok_or_else(unknown)?;
                        let source = dir.folder(old)?;
                        let destination = dir.folder(folder_id)?;
                        require(folder_id != old, "NO_CHANGE", "课程已在该文件夹。")?;
                        data["from"] = json!({"id":old,"name":source});
                        data["to"] = json!({"id":folder_id,"name":destination});
                        data["message"] =
                            json!("仅移动本人学习通中的课程分类，保留班级和学习记录。");
                        (
                            format!("移动课程 · {source} → {destination} [{folder_id}]"),
                            json!(["course_move", course]),
                        )
                    }
                    Archive { archived, .. } => {
                        require(
                            view["archived"] != *archived,
                            "NO_CHANGE",
                            "已是目标归档状态。",
                        )?;
                        data["archived"] = json!(archived);
                        data["message"] = json!(
                            "只更改本机「我的课程」展示，不会退课、结课或改变待办、成绩与选课范围。"
                        );
                        (
                            if *archived {
                                "本机归档课程"
                            } else {
                                "从本机归档恢复"
                            }
                            .into(),
                            json!(["course_archive", course]),
                        )
                    }
                    _ => return Err(bad()),
                };
                (
                    course.clone(),
                    format!("{action} · {} [{course}]", registration.course.name),
                    data,
                    string(&view["revision"]),
                    target,
                )
            }
        };
        self.check_course_account()?;
        Ok(Review {
            key,
            title,
            display,
            revision,
            target,
            invite,
            before: dir,
        })
    }

    fn check_course_account(&self) -> Result<()> {
        require(
            self.http
                .cookies()
                .iter()
                .all(|cookie| match cookie.name.as_str() {
                    "_uid" => cookie.value == self.who.uid,
                    "fid" => cookie.value == self.who.fid,
                    _ => true,
                }),
            "ACCOUNT_CHANGED",
            "课程接口中的账号或学校发生变化，已停止。",
        )
    }

    pub(crate) fn prepare_enrollment(&self, change: Change, revision: &str) -> Result {
        require(
            !matches!(change, Change::Leave { .. }) || !revision.is_empty(),
            "REVISION_REQUIRED",
            "退课前请先查看 course_info 并提供对应的 revision。",
        )?;
        let review = self.enrollment_review(&change)?;
        require(
            revision.is_empty() || revision == review.revision,
            "STALE",
            "课程或登录状态已变化，请刷新后重新核对。",
        )?;
        let seal = review.seal(&change)?;
        Preview {
            client: self,
            kind: change.kind(),
            target: review.target,
            label: review.title,
            payload: json!({"change":change,"seal":seal}),
            display: review.display,
            ttl: 300,
        }
        .save()
    }

    fn send_enrollment(&self, change: &Change, review: &Review) -> Result<Response> {
        use Change::*;
        let endpoint = |tail: &str| format!("{API}/mycourse/{tail}");
        let row = || review.before.get(&review.key).map(|entry| &entry.course);
        match change {
            Join { code } => review.invite.as_ref().ok_or_else(bad)?.send(self, code),
            Leave { .. } => {
                let c = row()?;
                // type 1 is the student's class relationship. Never act on a bare course.
                self.http
                    .get(endpoint("leftSlip"))
                    .query(&[
                        ("courseId", c.id.as_str()),
                        ("classId", &c.class),
                        ("catalogId", "0"),
                        ("type", "1"),
                        ("cpi", &c.cpi),
                    ])
                    .single()
                    .send()
            }
            Pin { pinned, .. } => {
                let c = row()?;
                self.http
                    .get(endpoint("moveTop"))
                    .query(&[
                        ("courseId", c.id.as_str()),
                        ("classId", &c.class),
                        ("top", if *pinned { "1" } else { "0" }),
                        ("cpi", &c.cpi),
                    ])
                    .single()
                    .send()
            }
            Move { folder_id, .. } => {
                let c = row()?;
                let rows =
                    json!([{"courseId":c.id,"classId":c.class,"type":1,"cpi":c.cpi}]).to_string();
                self.http
                    .post(endpoint("batchMove"))
                    .form(&[("catalogId", folder_id), ("myCourseIds", &rows)])
                    .single()
                    .send()
            }
            Folder { folder_id, name } if folder_id.is_empty() => self
                .http
                .post(endpoint("createCataLog"))
                .form(&[("name", name)])
                .single()
                .send(),
            Folder { folder_id, name } => self
                .http
                .post(endpoint("cataLogReName"))
                .form(&[("name", name), ("cfid", folder_id)])
                .single()
                .send(),
            Archive { .. } => Err(bad()),
        }
    }

    fn enrollment_readback(
        &self,
        change: &Change,
        review: &Review,
        accepted: bool,
    ) -> Result<bool> {
        use Change::*;
        let after = self.student_directory()?;
        after.writable()?;
        self.check_course_account()?;
        let same = || {
            let old = review.before.find(&review.key)?;
            after
                .find(&review.key)
                .filter(|v| v.course.cpi == old.course.cpi && v.course.name == old.course.name)
        };
        Ok(match change {
            Join { .. } => after
                .find(&review.key)
                .is_some_and(|v| v.course.name == review.display["name"]),
            Leave { .. } => {
                // Absence alone can mean a truncated feed. Demand a positive receipt and
                // check both student views, including the same folder, without retrying.
                if !accepted || after.find(&review.key).is_some() {
                    return Ok(false);
                }
                let old = review.before.get(&review.key)?;
                self.check_web_membership(old, false)?;
                self.check_course_account()?;
                review
                    .before
                    .rows
                    .iter()
                    .all(|r| r.course.key == review.key || after.find(&r.course.key).is_some())
            }
            Pin { pinned, .. } => same().is_some_and(|r| r.pinned == Some(*pinned)),
            Move { folder_id, .. } => {
                same().is_some_and(|r| r.folder_id.as_ref() == Some(folder_id))
                    && after.folders.get(folder_id) == review.before.folders.get(folder_id)
            }
            Folder { folder_id, name } if folder_id.is_empty() => {
                let mut hits = after.folders.iter().filter(|(_, n)| *n == name);
                hits.next()
                    .is_some_and(|(id, _)| !review.before.folders.contains_key(id))
                    && hits.next().is_none()
            }
            Folder { folder_id, name } => after.folders.get(folder_id) == Some(name),
            Archive { .. } => return Err(bad()),
        })
    }

    pub(crate) fn commit_enrollment(&self, kind: &str, body: &Value) -> Result {
        let change: Change = serde_json::from_value(body["change"].clone()).map_err(|_| bad())?;
        require(kind == change.kind(), "STALE", "操作类型变化。")?;
        let fresh = self.enrollment_review(&change)?;
        require(
            body["seal"] == fresh.seal(&change)?,
            "STALE",
            "课程、班级、权限或目标文件夹已变化，请重新预览。",
        )?;
        if let Change::Archive { course, archived } = &change {
            let mut archive = self.archive()?;
            if *archived {
                archive.keys.insert(course.clone());
            } else {
                archive.keys.remove(course);
            }
            self.begin_write()?;
            self.app.paths.put(ARCHIVE, &archive)?;
            require(
                self.archive()?.keys.contains(course) == *archived,
                "UNCERTAIN",
                "本机归档状态未核实。",
            )?;
            return Ok(
                json!({"state":"verified","verified":true,"scope":"local","key":course,"archived":archived,
                "message":"已复核本机个人归档。平台课程、班级和待办未改变。"}),
            );
        }
        self.begin_write()?;
        let receipt = self.send_enrollment(&change, &fresh);
        let result = match receipt {
            Ok(resp) if resp.status == 200 => resp.json().ok().and_then(|v| ack(&v)),
            Err(e) if e.fatal() => return Err(e),
            _ => None,
        };
        let verified = self
            .enrollment_readback(&change, &fresh, result == Some(true))
            .unwrap_or(false);
        let verified = verified && result != Some(false);
        let (state, message) = if verified {
            ("verified", "已在学习通个人课程清单中复核目标状态。")
        } else if result == Some(false) {
            (
                "rejected",
                "平台拒绝了操作。请核对班级权限、邀请有效期或限制。",
            )
        } else {
            ("uncertain", "未核实课程变更，请在学习通确认，勿重复执行。")
        };
        Ok(
            json!({"state":state,"verified":verified,"scope":"platform","message":message,
            "key":fresh.key,"response":match result{Some(true)=>"accepted",Some(false)=>"rejected",None=>"unknown"}}),
        )
    }
}

fn ack(value: &Value) -> Option<bool> {
    let fields = ["result", "status", "succ", "success"];
    let mut found = None;
    for key in fields {
        if let Some(v) = value.get(key).and_then(flag) {
            if found.is_some_and(|old| old != v) {
                return None;
            }
            found = Some(v);
        }
    }
    found
}
