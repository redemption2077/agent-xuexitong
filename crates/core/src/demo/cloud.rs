//! Account-local simulated drive. Receives the same request forms and multipart bodies as production.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Lab(Mutex<Disk>);
struct Disk {
    next: u64,
    files: BTreeMap<String, Value>,
    contents: HashMap<String, Vec<u8>>,
}
impl Default for Disk {
    fn default() -> Self {
        let mut files = Self {
            next: 91,
            files: BTreeMap::new(),
            contents: HashMap::new(),
        };
        files.add("5", "练习.txt", Some(b"hello".to_vec()));
        let mut photo = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            32,
            24,
            image::Rgb([125, 172, 229]),
        ))
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .expect("encode demo photo");
        files.add("5", "现场.jpg", Some(photo.into_inner()));
        files.files.get_mut("92").unwrap()["objectId"] = json!("class-photo");
        files.add("5", "课程笔记", None);
        files.add("93", "色彩练习.txt", Some("蓝色与橙色".as_bytes().to_vec()));
        files.add("93", "复习提纲", None);
        files.add("5", "往期资料", None);
        files
    }
}
impl Disk {
    fn add(&mut self, parent: &str, name: &str, data: Option<Vec<u8>>) -> Value {
        let id = self.next.to_string();
        self.next += 1;
        let row = json!({"id":id,"name":name,"isfile":data.is_some(),"parentId":parent,
            "filesize":data.as_ref().map(Vec::len),"encryptedId":format!("opaque-{id}"),
            "objectId":data.as_ref().map(digest),"topsort":0,"isshare":false,
            "modifyDate":now()*1000});
        if let Some(bytes) = data {
            self.contents.insert(id.clone(), bytes);
        }
        self.files.insert(id, row.clone());
        row
    }
}

fn part(req: &mut Request) -> Result<(String, Vec<u8>)> {
    let boundary = req
        .headers()
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.split_once("boundary="))
        .map(|(_, b)| b.to_owned())
        .ok_or_else(bad)?;
    let body = req.body_mut().as_mut().ok_or_else(bad)?.buffer()?;
    let pos = body
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let header = std::str::from_utf8(&body[..pos]).map_err(|_| bad())?;
    require(
        header.contains("name=\"file\""),
        "BAD_FORM",
        "演示云盘缺少文件。",
    )?;
    let file = header
        .split_once("filename=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(s, _)| s.to_owned())
        .ok_or_else(bad)?;
    let bytes = body[pos + 4..]
        .strip_suffix(format!("\r\n--{boundary}--\r\n").as_bytes())
        .ok_or_else(bad)?;
    Ok((file, bytes.to_vec()))
}

impl Lab {
    pub(super) fn exchange(&self, app: &Campus, mut req: Request) -> Result<Stream> {
        let uid = app.uid.to_string();
        let url = req.url().clone();
        let path = url.path();
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        let q = |key: &str| query.get(key).map(String::as_str).unwrap_or("");
        let authorized = req
            .headers()
            .get("cookie")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split("; ").any(|pair| pair == format!("_uid={uid}")));
        let form: HashMap<_, _> =
            url::form_urlencoded::parse(req.body().and_then(|b| b.as_bytes()).unwrap_or_default())
                .into_owned()
                .collect();
        let f = |key: &str| form.get(key).map(String::as_str).unwrap_or("");
        let mut disk = self.0.lock().map_err(|_| bad())?;
        let success = |v: Value| Ok(stream(v.to_string()));
        let check = |v: bool| require(v, "BAD_FORM", "演示云盘未收到预期的格式。");
        match path {
            "/pcuserpan/index" => {
                check(
                    authorized
                        && req.method() == "GET"
                        && req
                            .headers()
                            .get("Referer")
                            .is_some_and(|h| h == "https://i.chaoxing.com/"),
                )?;
                return Ok(stream(format!(
                    r#"const visitPrefix = ""; const encstr = "offline-list"; const _token = "offline-upload"; const rootdir = "5"; const currentPuid = "{uid}";"#
                )));
            }
            "/pcuserpan/getCapacityInfo" => {
                check(authorized && req.method() == "GET")?;
                let used = disk.contents.values().map(Vec::len).sum::<usize>();
                return success(
                    json!({"result":true,"data":{"usedTotalFileSizeFormatStr":format!("{used} B"),"maxCapacityFormatStr":"1 GB"}}),
                );
            }
            "/opt/listres" | "/recycle" => {
                let bin = path == "/recycle";
                if bin {
                    check(req.method() == "POST" && authorized)?;
                } else {
                    check(
                        req.method() == "GET"
                            && q("puid") == uid
                            && q("shareid") == "0"
                            && q("enc") == "offline-list",
                    )?;
                }
                let page = if bin { f("page") } else { q("page") };
                let rows = disk
                    .files
                    .values()
                    .filter(|r| {
                        if bin {
                            !r["deleteDate"].is_null()
                        } else {
                            r["deleteDate"].is_null() && r["parentId"] == q("parentId")
                        }
                    })
                    .map(|r| {
                        let mut v = r.clone();
                        v["puid"] = json!(uid);
                        v
                    })
                    .collect::<Vec<_>>();
                let count = rows.len();
                let mut rows = rows
                    .into_iter()
                    .skip(page.parse::<usize>().unwrap_or(1).saturating_sub(1) * 100)
                    .take(100)
                    .collect::<Vec<_>>();
                rows.sort_by_key(|v| std::cmp::Reverse(truth(&v["topsort"])));
                return success(if bin {
                    json!({"success":true,"data":rows,"totalCount":count})
                } else {
                    json!({"list":rows,"totalCount":count})
                });
            }
            "/download/downloadFileV2" => {
                let id = q("fleid");
                let row = disk.files.get(id).ok_or_else(bad)?;
                check(
                    q("puid") == uid
                        && row["parentId"] == q("currentFolderId")
                        && row["encryptedId"] == q("encryptedId")
                        && row["deleteDate"].is_null(),
                )?;
                let bytes = disk.contents.get(id).ok_or_else(bad)?;
                let mut reply = stream(bytes.clone());
                reply
                    .headers
                    .insert("content-length", HeaderValue::from(bytes.len() as u64));
                reply.headers.insert(
                    "content-type",
                    HeaderValue::from_static("application/octet-stream"),
                );
                return Ok(reply);
            }
            _ => check(authorized)?,
        }
        match path {
            "/pcuserpan/checkUserCertifyAndUnit" => {
                return success(json!({"result":true,"newCode":200001}));
            }
            "/opt/getLimitFlow" => return success(json!({"uploadFlag":true,"filesize":52428800})),
            "/pcuserpanUpload/generateUploadUrl" => {
                check(
                    q("puid") == uid
                        && q("fid") == "102"
                        && q("_token") == "offline-upload"
                        && q("folderUpload") == "false",
                )?;
                return success(
                    json!({"result":true,"uploadUrl":format!("/v2/pcuserpanUpload/uploadUserFile?puid={uid}&fid=102&fldid={}&signature=offline-only",q("fldid"))}),
                );
            }
            _ => {}
        }
        check(req.method() == "POST")?;
        app.writes.fetch_add(1, SeqCst);
        if app.unconfirmed.load(SeqCst) {
            return success(json!({"success":true}));
        }
        let id = match path {
            "/opt/rename" => f("resid"),
            "/opt/setupTop" | "/opt/cancalTop" => q("fileinfoId"),
            _ => f("resids"),
        };
        let payload = match path {
            "/opt/newRootfolder" => {
                check(f("newfileid") == "0" && f("selectDlid") == "onlyme" && f("puid") == uid)?;
                disk.add(f("parentId"), f("name"), None)
            }
            "/v2/pcuserpanUpload/uploadUserFile" => {
                check(q("signature") == "offline-only" && q("puid") == uid)?;
                let (file, bytes) = part(&mut req)?;
                let row = disk.add(q("fldid"), &file, Some(bytes));
                json!({"name":file,"size":row["filesize"],"objectId":row["objectId"],"residstr":row["id"]})
            }
            "/recycle/delres" => {
                check(
                    disk.files
                        .get(id)
                        .is_some_and(|e| !e["deleteDate"].is_null()),
                )?;
                disk.files.remove(id);
                disk.contents.remove(id);
                Value::Null
            }
            _ => {
                let row = disk.files.get_mut(id).ok_or_else(bad)?;
                if path == "/recycle/recover" {
                    check(!row["deleteDate"].is_null() && f("t") == "0")?;
                    row["deleteDate"] = Value::Null;
                } else {
                    check(row["deleteDate"].is_null())?;
                    match path {
                        "/opt/rename" => {
                            check(row["encryptedId"] == f("encryptedId") && f("puid") == uid)?;
                            row["name"] = json!(f("name"));
                        }
                        "/opt/moveres" => {
                            let dest = f("folderid")
                                .strip_suffix(&format!("_{uid}"))
                                .ok_or_else(bad)?;
                            row["parentId"] = json!(dest);
                        }
                        "/opt/delres" => {
                            check(
                                f("puids") == uid
                                    && f("resourcetype") == "0"
                                    && row["encryptedId"] == f("encryptedids"),
                            )?;
                            row["deleteDate"] = json!(now() * 1000);
                        }
                        "/opt/setupTop" | "/opt/cancalTop" => {
                            check(row["parentId"] == q("parentId"))?;
                            row["topsort"] = json!(i32::from(path == "/opt/setupTop"));
                        }
                        "/share/create" => {
                            check(f("type") == "SHARE_NORMAL" && f("vt") == "VT_ONE_DAY")?;
                            row["isshare"] = json!(true);
                        }
                        _ => return Err(unknown()),
                    }
                }
                if path == "/share/create" {
                    let begin = now() * 1000;
                    json!({"name":row["name"],"type":"SHARE_NORMAL","begin":begin,"end":begin+86_400_000,
                        "weburl":format!("https://pan-yz.cldisk.com/share/info/offline-demo-{id}")})
                } else {
                    row.clone()
                }
            }
        };
        if app.timeout.load(SeqCst) {
            return Err(err("NETWORK", "模拟云盘超时。"));
        }
        success(json!({"result":true,"data":payload}))
    }
}
