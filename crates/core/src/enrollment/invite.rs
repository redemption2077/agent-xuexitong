//! Use the student invitation landing page only. The transient enrollment fields
//! are fetched again on confirmation and never stored in the preview or returned.
use super::*;
use crate::{dom, net::MOOC};
use scraper::Html;

pub(super) struct Invitation {
    pub key: String,
    pub name: String,
    pub teacher: String,
    pub class_name: String,
    course_id: String,
    class_id: String,
    grant: String,
    timestamp: String,
}

fn field(doc: &Html, names: &[&str]) -> Result<String> {
    let inputs = dom::sel("input[id],input[name]");
    let mut values = doc
        .select(&inputs)
        .filter(|e| {
            names.iter().any(|name| {
                [dom::attr(*e, "id"), dom::attr(*e, "name")]
                    .iter()
                    .any(|v| v.eq_ignore_ascii_case(name))
            })
        })
        .map(|e| dom::attr(e, "value").trim().to_owned());
    let value = values.next().ok_or_else(unknown)?;
    require(
        !value.is_empty() && values.next().is_none(),
        "INVITATION_UNVERIFIED",
        "入班确认页的编号缺失或重复。",
    )?;
    Ok(value)
}

pub(super) fn check_code(code: &str) -> Result<()> {
    require(
        (4..=24).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric()),
        "INVALID_INPUT",
        "请填写本人收到的 4 到 24 位字母或数字邀请码。",
    )
}

pub(super) fn parse(html: &str, code: &str) -> Result<Invitation> {
    let doc = Html::parse_document(html);
    let body = dom::text(doc.root_element());
    if [
        "邀请码无效",
        "邀请码错误",
        "邀请码已失效",
        "邀请码已过期",
        "未找到课程",
        "该班级禁止加入",
        "不允许加入",
        "禁止学生加入",
        "课程已关闭",
    ]
    .iter()
    .any(|s| body.contains(s))
    {
        return Err(err(
            "INVITATION_INVALID",
            "邀请码无效、已过期或班级不允许加入。",
        ));
    }
    if ["已加入该班级", "已经加入该课程", "已在该班级"]
        .iter()
        .any(|s| body.contains(s))
    {
        return Err(err(
            "ALREADY_ENROLLED",
            "此账号已加入该课程，请刷新课程清单。",
        ));
    }
    if ["验证码", "人脸识别", "身份验证", "二次验证"]
        .iter()
        .any(|s| body.contains(s))
    {
        return Err(err(
            "VERIFICATION",
            "需要本人在学习通完成验证，未加入课程。",
        ));
    }
    let course_id = field(&doc, &["courseId"])?;
    let class_id = field(&doc, &["clazzId", "classId"])?;
    let returned = field(&doc, &["inviteCode"])?;
    let grant = field(&doc, &["addclzenc"])?;
    let timestamp = field(&doc, &["addclztimeStamp"])?;
    let name = match dom::one(&doc, ".course-name").trim() {
        "" => dom::one(&doc, ".colorDeep"),
        name => name.to_owned(),
    };
    let name = short(&name, 128);
    require(
        is_id(&course_id)
            && course_id != "0"
            && is_id(&class_id)
            && class_id != "0"
            && returned == code
            && !name.is_empty()
            && is_id(&timestamp)
            && grant.len() <= 512
            && !grant.chars().any(|c| c.is_control() || c.is_whitespace()),
        "INVITATION_UNVERIFIED",
        "邀请码、课程或班级无法核对，未加入课程。",
    )?;
    let teacher = short(&dom::one(&doc, ".teacher,.teacher-name,.name"), 128);
    let class_name = short(&dom::one(&doc, ".class-name,.clazz-name"), 128);
    require(
        ![&name, &teacher, &class_name]
            .iter()
            .any(|text| text.contains(code) || text.contains(&grant)),
        "INVITATION_UNVERIFIED",
        "确认页含不可展示的登录信息，未加入课程。",
    )?;
    Ok(Invitation {
        key: format!("{course_id}:{class_id}"),
        name,
        teacher,
        class_name,
        course_id,
        class_id,
        grant,
        timestamp,
    })
}

fn landing(code: &str) -> String {
    format!("{MOOC}/addcourse/pcqrcodemiddleview?inviteCode={code}")
}

impl Invitation {
    pub fn view(&self, client: &Client<'_>) -> Result {
        let revision = fingerprint(&(
            &client.scope,
            &self.key,
            &self.name,
            &self.teacher,
            &self.class_name,
        ))?;
        Ok(
            json!({"key":self.key,"name":self.name,"teacher":self.teacher,"class_name":self.class_name,"revision":revision}),
        )
    }

    pub fn send(&self, client: &Client<'_>, code: &str) -> Result<crate::net::Response> {
        client
            .http
            .get(format!(
                "{MOOC}/mooc-ans/teachingClassPhoneManage/phone/participateCls"
            ))
            .query(&[
                ("courseId", self.course_id.as_str()),
                ("classId", &self.class_id),
                ("enc", &self.grant),
                ("timeStamp", &self.timestamp),
                ("inviteCode", code),
            ])
            .header("Referer", &landing(code))
            .single()
            .send()
    }
}

impl Client<'_> {
    pub(super) fn read_invitation(&self, code: &str) -> Result<Invitation> {
        check_code(code)?;
        let response = self
            .http
            .get(landing(code))
            .header("Referer", "https://i.chaoxing.com/")
            .single()
            .send()?;
        require(
            response.status == 200,
            "INVITATION_UNVERIFIED",
            "邀请码未返回学生入班确认页，未跟随跳转。",
        )?;
        parse(response.text()?, code)
    }
    pub(crate) fn course_invitation(&self, code: &str) -> Result {
        let invite = self.read_invitation(code)?;
        let mut data = invite.view(self)?;
        let students = self.student_directory()?;
        data["already_joined"] = json!(students.find(&invite.key).is_some());
        data["complete"] = json!(students.complete);
        Ok(data)
    }
}
