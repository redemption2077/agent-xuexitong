//! Synthetic directory shared by both student feeds. Per-account state stays inside Campus.
use super::*;
use std::collections::BTreeMap;

struct Entry {
    course: u32,
    class: u32,
    name: &'static str,
    teacher: &'static str,
    folder: i64,
    pin: bool,
    allowed: bool,
}

pub(crate) struct Lab {
    rows: Vec<Entry>,
    folders: BTreeMap<i64, String>,
    pub deny: bool,
    pub partial: bool,
    pub changed_invite: bool,
    pub disallow: bool,
}
impl Default for Lab {
    fn default() -> Self {
        let rows = [
            "色彩与构成",
            "现代文学选读",
            "高等数学",
            "计算机基础",
            "设计史",
            "大学英语",
        ]
        .into_iter()
        .zip(["林老师", "沈老师", "陈老师", "胡老师", "李老师", "张老师"])
        .enumerate()
        .map(|(idx, (name, teacher))| Entry {
            course: 11 + idx as u32,
            class: 21 + idx as u32,
            name,
            teacher,
            folder: if idx == 5 { 7 } else { -1 },
            pin: false,
            allowed: idx != 2,
        })
        .collect();
        Self {
            rows,
            folders: BTreeMap::from([(7, "语言课程".into())]),
            deny: false,
            partial: false,
            changed_invite: false,
            disallow: false,
        }
    }
}
impl Lab {
    fn channels(&self) -> String {
        let mut rows=self.folders.iter().map(|(id,name)|
            json!({"cataid":"100000017","catalogId":id,"content":{"cfid":id,"folderName":name}})).collect::<Vec<_>>();
        for row in &self.rows {
            rows.push(json!({"cfid":row.folder,"topsign":i32::from(row.pin),"cpi":300,"key":row.class,"cataid":"100000002",
                "content":{"id":row.class,"name":format!("教学班 {}",row.class),"roletype":3,"isFiled":0,
                "state":0,"cpi":300,"isretire":i32::from(row.allowed&&!self.disallow),"studentcount":32,
                "beginDate":"2026-09-01","endDate":"2027-01-20",
                "course":{"data":[{"id":row.course,"name":row.name,"teacherfactor":row.teacher,
                    "schools":"示例学院","coursestate":0}]}}}));
        }
        json!({"result":1,"channelList":rows,"hasMore":self.partial}).to_string()
    }

    fn web(&self, folder: &str) -> String {
        let result=self.rows.iter().filter(|r|folder.is_empty() || (folder=="0" && r.folder==-1) || folder==r.folder.to_string())
            .map(|r|format!(r#"<li class="course learnCourse" courseId="{0}" clazzId="{1}">
                <a href="/visit/stucoursemiddle?courseid={0}&clazzid={1}&cpi=300"><span class="course-name" title="{2}"></span><p class="line2 color3" title="{3}"></p></a>
                <ul>{4}</ul></li>"#,r.course,r.class,r.name,r.teacher,
                if r.allowed && !self.disallow {r#"<li class="quit-course quitCourseBtn">退课</li>"#}else{""})).collect::<String>();
        if result.is_empty() {
            "<p>暂无课程</p>".into()
        } else {
            result
        }
    }

    pub(super) fn exchange(&mut self, wire: &Campus, req: &Request) -> Result<Stream> {
        let path = req.url().path();
        let mut p = req
            .url()
            .query_pairs()
            .into_owned()
            .collect::<BTreeMap<_, _>>();
        if let Some(raw) = req.body().and_then(|b| b.as_bytes()) {
            p.extend(url::form_urlencoded::parse(raw).into_owned());
        }
        let param = |name: &str| p.get(name).map_or("", String::as_str);
        let api = req.url().host_str() == Some("mooc1-api.chaoxing.com");
        let get = req.method() == "GET";
        let post = req.method() == "POST";
        let id = if self.changed_invite { 18 } else { 17 };
        let class = if self.changed_invite { 28 } else { 27 };
        match path {
            "/mooc2-ans/visit/courselistdata" => {
                return Ok(stream(self.web(param("courseFolderId"))));
            }
            "/mooc2-ans/mycourse/stu-job-info" if get => {
                let class = param("clazzPersonStr")
                    .strip_suffix("_300")
                    .ok_or_else(bad)?;
                require(
                    self.rows.iter().any(|r| r.class.to_string() == class),
                    "BAD_FORM",
                    "进度请求班级不匹配。",
                )?;
                return Ok(stream(
                    json!({"status":true,"jobArray":[{"clazzId":class,
                    "jobFinishCount":if class=="27"{0}else{6},"jobCount":10}]})
                    .to_string(),
                ));
            }
            "/mycourse/backclazzdata"
                if get && api && param("view") == "json" && param("rss") == "1" =>
            {
                return Ok(stream(self.channels()));
            }
            "/addcourse/pcqrcodemiddleview" if get => {
                if param("inviteCode") != "24681357" {
                    return Ok(stream("<p>邀请码无效</p>"));
                }
                return Ok(stream(format!(
                    r#"<div class="course-name">摄影基础</div><p class="teacher">郝老师</p><p class="class-name">教学班 {class}</p>
                    <input id="courseId" value="{id}"><input id="clazzId" value="{class}">
                    <input id="inviteCode" value="24681357"><input id="addclzenc" value="demo-enrollment-opaque">
                    <input id="addclztimeStamp" value="{}">"#,
                    now() * 1000
                )));
            }
            _ => {}
        }
        let class_matches = |row: &Entry| {
            row.course.to_string() == param("courseId") && row.class.to_string() == param("classId")
        };
        let update = !self.deny && !wire.unconfirmed.load(SeqCst);
        let mut accepted = !self.deny;
        wire.writes.fetch_add(1, SeqCst);
        match path {
            "/mooc-ans/teachingClassPhoneManage/phone/participateCls" if get => {
                require(
                    req.url().host_str() == Some("mooc1.chaoxing.com")
                        && param("courseId") == id.to_string()
                        && param("classId") == class.to_string()
                        && param("inviteCode") == "24681357"
                        && param("enc") == "demo-enrollment-opaque"
                        && is_id(param("timeStamp")),
                    "BAD_FORM",
                    "入班凭据不匹配。",
                )?;
                if self.rows.iter().any(class_matches) {
                    accepted = false;
                } else if update {
                    self.rows.push(Entry {
                        course: id,
                        class,
                        name: "摄影基础",
                        teacher: "郝老师",
                        folder: -1,
                        pin: false,
                        allowed: true,
                    });
                }
            }
            "/mycourse/moveTop" if get && api => {
                let row = self
                    .rows
                    .iter_mut()
                    .find(|r| class_matches(r))
                    .ok_or_else(bad)?;
                require(
                    param("cpi") == "300" && matches!(param("top"), "0" | "1"),
                    "BAD_FORM",
                    "置顶参数错误。",
                )?;
                if update {
                    row.pin = param("top") == "1";
                }
            }
            "/mycourse/leftSlip" if get && api => {
                require(
                    param("type") == "1" && param("catalogId") == "0" && param("cpi") == "300",
                    "BAD_FORM",
                    "不能退出其他身份的课程。",
                )?;
                let i = self.rows.iter().position(class_matches).ok_or_else(bad)?;
                if !self.rows[i].allowed || self.disallow {
                    accepted = false;
                } else if update {
                    self.rows.remove(i);
                }
            }
            "/mycourse/batchMove" if post && api => {
                let target = param("catalogId").parse::<i64>().map_err(|_| bad())?;
                let rows: Vec<Value> =
                    serde_json::from_str(param("myCourseIds")).map_err(|_| bad())?;
                require(
                    rows.len() == 1
                        && rows[0]["type"] == 1
                        && rows[0]["cpi"] == "300"
                        && (target == -1 || self.folders.contains_key(&target)),
                    "BAD_FORM",
                    "移动参数无效。",
                )?;
                let entry = self
                    .rows
                    .iter_mut()
                    .find(|r| {
                        int(&rows[0]["courseId"]) == Some(i64::from(r.course))
                            && int(&rows[0]["classId"]) == Some(i64::from(r.class))
                    })
                    .ok_or_else(bad)?;
                if update {
                    entry.folder = target;
                }
            }
            "/mycourse/createCataLog" if post && api => {
                let next = self.folders.keys().next_back().copied().unwrap_or(0) + 1;
                if update {
                    self.folders.insert(next, param("name").into());
                }
            }
            "/mycourse/cataLogReName" if post && api => {
                let id = param("cfid").parse().map_err(|_| bad())?;
                let target = self.folders.get_mut(&id).ok_or_else(bad)?;
                if update {
                    *target = param("name").into();
                }
            }
            _ => return Err(bad()),
        }
        if wire.timeout.load(SeqCst) {
            return Err(err("NETWORK", "模拟课程请求超时。"));
        }
        Ok(stream(json!({"result":u8::from(accepted)}).to_string()))
    }
}

pub(super) const PUBLIC_DEMO: &str = r#"<input id="courseId" value="61001"><input id="courseName" value="建筑里的几何">
<input id="orgCourseId" value="61001"><input id="courseEnc" value="demo-token"><input id="jinkeType" value="0"><input id="t" value="0">
<input id="beginDate" value="2026-09-01"><input id="endDate" value="2027-01-20">
<div class="front_page_top_video"><div id="reader"><script>
videojs('html5player',{sources:[{src:'https://s2.cldisk.com/sv-w7/video/ab/cd/ef/0123456789abcdef0123456789abcdef/sd.mp4',type:'video/mp4'}]})
</script></div></div>
<div class="front_page_content_title">建筑里的几何</div>
<div class="front_page_top_content_state">进行中</div>
<div class="front_page_content_icon_item_content teacher">顾老师 / 示例学院</div>
<div class="width_3"><span class="num_22">24</span></div><div class="front_page_bottom_class_title">第2次开课</div>
<select class="term-select"><option value="61002">第1期</option><option selected value="61001">第2期</option></select>"#;
