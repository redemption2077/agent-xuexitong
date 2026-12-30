//! Per-synthetic-student profile state. No real profile or avatar URLs are fetched.
use super::*;
use std::collections::BTreeMap;

pub(crate) struct Lab {
    pub bio: String,
    pub deny: bool,
    pub wrong_user: bool,
    pub missing: bool,
    pub avatar: Option<Vec<u8>>,
    pub switches: BTreeMap<String, bool>,
}
impl Default for Lab {
    fn default() -> Self {
        Self {
            bio: "收集校园里的色彩和建筑。".into(),
            deny: false,
            wrong_user: false,
            missing: false,
            avatar: None,
            switches: BTreeMap::from([("4".into(), true), ("32".into(), false)]),
        }
    }
}
pub(super) fn page(app: &Campus) -> String {
    let extra = if app.uid == 201 {
        r#"<li data-fid="104">示例开放学院<span class="role">学员</span></li>"#
    } else {
        ""
    };
    format!(
        r#"<div id="uid">{}</div><span id="messageName">{}</span>
        <ul id="messageFid"><li data-fid="102">示例学院<span class="role">本科生</span><span class="xuehao">IGNORED-DEMO-FIELD</span></li>{extra}</ul>
        <table aria-label="登录记录"><thead><tr><th>设备类型</th><th>登录日期</th></tr></thead>
        <tbody><tr><td>iPad</td><td>2026-09-12</td></tr><tr><td>浏览器</td><td>2026-09-10</td></tr></tbody></table>"#,
        if app.wrong_id.load(SeqCst) {
            999
        } else {
            app.uid
        },
        app.name
    )
}
fn image(uid: u32) -> Result<Vec<u8>> {
    let mut img = image::RgbImage::new(100, 100);
    let purple = uid != 101;
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let x = x as i32;
        let y = y as i32;
        let color = if (x - 65).pow(2) + (y - 35).pow(2) < 14 * 14 {
            [255, 229, 152]
        } else if y > 69 + (x - 78).abs() / 3 {
            if purple { [86, 65, 118] } else { [12, 93, 102] }
        } else if y > 51 + (x - 30).abs() / 2 {
            if purple {
                [140, 106, 164]
            } else {
                [45, 138, 130]
            }
        } else if purple {
            [245, 206, 213]
        } else {
            [180, 224, 240]
        };
        *pixel = image::Rgb(color);
    }
    let mut output = Cursor::new(vec![]);
    img.write_to(&mut output, image::ImageFormat::Png)
        .map_err(|_| bad())?;
    Ok(output.into_inner())
}

fn uploaded(request: &mut Request, uid: &str) -> Result<Vec<u8>> {
    let boundary = request
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once("boundary="))
        .map(|(_, b)| b.to_owned())
        .ok_or_else(bad)?;
    let body = request.body_mut().as_mut().ok_or_else(bad)?.buffer()?;
    let start = body
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let header = std::str::from_utf8(&body[..start]).map_err(|_| bad())?;
    require(
        header.contains("name=\"file\"") && header.contains("filename=\"avatar.png\""),
        "BAD_FORM",
        "头像表单不匹配。",
    )?;
    let tail = format!(
        "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"uid\"\r\n\r\n{uid}\r\n--{boundary}--\r\n"
    );
    let raw = body[start + 4..]
        .strip_suffix(tail.as_bytes())
        .ok_or_else(bad)?;
    require(
        raw.starts_with(b"\x89PNG\r\n\x1a\n"),
        "BAD_FORM",
        "头像格式不匹配。",
    )?;
    Ok(raw.to_vec())
}
impl Lab {
    pub(super) fn exchange(&mut self, app: &Campus, mut req: Request) -> Result<Stream> {
        let uid = (10_000 + app.uid).to_string();
        let host = req.url().host_str().ok_or_else(bad)?.to_owned();
        let path = req.url().path().to_owned();
        if host == "photo.chaoxing.com" {
            require(
                req.method() == "GET"
                    && path == format!("/p/{}_100", app.uid)
                    && ["cookie", "referer", "authorization"]
                        .iter()
                        .all(|key| !req.headers().contains_key(*key)),
                "BAD_FORM",
                "演示头像仅允许匿名读取本人。",
            )?;
            return Ok(stream(match &self.avatar {
                Some(bytes) => bytes.clone(),
                None => image(app.uid)?,
            }));
        }
        let mut params = req
            .url()
            .query_pairs()
            .into_owned()
            .collect::<BTreeMap<_, _>>();
        if let Some(body) = req.body().and_then(|v| v.as_bytes()) {
            params.extend(url::form_urlencoded::parse(body).into_owned());
        }
        let field = |key: &str| params.get(key).map_or("", String::as_str);
        if self.missing {
            return Err(err("NETWORK", "模拟资料服务不可用。"));
        }
        if path == "/apis/user/getUser" {
            require(
                host == "useryd.chaoxing.com"
                    && field("puid") == app.uid.to_string()
                    && field("myPuid") == field("puid"),
                "BAD_FORM",
                "模拟资料身份不匹配。",
            )?;
            return Ok(stream(
                json!({"result":1,"msg":{"uid":uid,"puid":if self.wrong_user{999}else{app.uid},
                "nick":if app.uid==101{"蓝调手记"}else{"秋日来信"},"dept":self.bio,"hiddenDept":0,
                "hiddenName":0,"hiddenSchoolName":1,"unrequested":"NOT-RETURNED"}})
                .to_string(),
            ));
        }
        let get = req.method() == "GET";
        let post = req.method() == "POST";
        require(
            host == "learn.chaoxing.com"
                && (field("uid") == uid || path == "/apis/user/uploadhead"),
            "BAD_FORM",
            "缺少本人资料校验。",
        )?;
        if path == "/apis/user/getUserRights" && get {
            require(field("rights") == "4,32", "BAD_FORM", "不支持的隐私项。")?;
            let flags=self.switches.iter().map(|(code,set)|
                json!({"code":code,"status":u8::from(*set),"typeName":if code=="4"{"允许通过搜索找到我"}else{"展示我的关注列表"}})).collect::<Vec<_>>();
            return Ok(stream(json!({"result":1,"msg":flags}).to_string()));
        }
        let write = !self.deny && !app.unconfirmed.load(SeqCst);
        match path.as_str() {
            "/apis/user/updateUser" if post => {
                require(
                    params.len() == 2 && !field("dept").is_empty(),
                    "BAD_FORM",
                    "只可更新个人简介。",
                )?;
                if write {
                    self.bio = field("dept").into();
                }
            }
            "/apis/user/updateUserRights" if get => {
                let setting = self.switches.get_mut(field("code")).ok_or_else(bad)?;
                if write {
                    *setting = !*setting;
                }
            }
            "/apis/user/uploadhead" if post => {
                let image = uploaded(&mut req, &uid)?;
                if write {
                    self.avatar = Some(image);
                }
            }
            _ => return Err(bad()),
        }
        app.writes.fetch_add(1, SeqCst);
        if app.timeout.load(SeqCst) {
            return Err(err("NETWORK", "模拟资料请求超时。"));
        }
        Ok(stream(json!({"result":u8::from(!self.deny)}).to_string()))
    }
}
