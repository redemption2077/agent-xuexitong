//! One preview, one write, an independent readback. Signed parameters are obtained at
//! execution time and never enter the preview, journal, logs or public tool results.
use super::*;
use crate::{journal::Preview, net};
use reqwest::blocking::multipart;
use serde::Deserialize;
use url::Url;

const PREVIEW_SECONDS: i64 = 180;

#[derive(Deserialize, Serialize)]
pub(crate) enum Change {
    Mkdir(String),
    Upload(String),
    Rename(String),
    Move(String),
    Trash,
    Restore,
    Purge(String),
    Pin(bool),
    Share(String),
}
use Change::*;

impl Change {
    fn kind(&self) -> &'static str {
        match self {
            Mkdir(_) => "drive_mkdir",
            Upload(_) => "drive_upload",
            Rename(_) => "drive_rename",
            Move(_) => "drive_move",
            Trash => "drive_trash",
            Restore => "drive_restore",
            Purge(_) => "drive_purge",
            Pin(_) => "drive_pin",
            Share(_) => "drive_share",
        }
    }
    fn verb(&self) -> &'static str {
        match self {
            Mkdir(_) => "新建文件夹",
            Upload(_) => "上传到云盘",
            Rename(_) => "重命名",
            Move(_) => "移动",
            Trash => "移到回收站",
            Restore => "还原",
            Purge(_) => "永久删除",
            Pin(true) => "置顶",
            Pin(false) => "取消置顶",
            Share(_) => "公开分享一天",
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    change: Change,
    folder: String,
    file_id: String,
    revision: String,
}

struct Checked {
    row: Option<Entry>,
    from: Location,
    to: Option<Location>,
    bytes: Option<Vec<u8>>,
    display: Value,
    label: String,
    target: Value,
}
impl Checked {
    fn row(&self) -> Result<&Entry> {
        self.row.as_ref().ok_or_else(bad)
    }
    fn destination(&self) -> Result<&Location> {
        self.to.as_ref().ok_or_else(bad)
    }
    fn stamp(&self) -> Result<String> {
        fingerprint(&(
            &self.display,
            &self.from,
            &self.to,
            &self.target,
            &self.label,
        ))
    }
}

fn valid_name(name: &str) -> Result<()> {
    require(
        storage::filename(name)? == name && clean(name, 200) == name && !name.trim().is_empty(),
        "BAD_NAME",
        "请输入可完整显示的单个文件名，不能含路径、保留字符或首尾空格。",
    )
}
fn editable(loc: &Location) -> Result<()> {
    require(
        !loc.locked,
        "CLOUD_RESTRICTED",
        "共享或受限目录不能在这里修改。",
    )
}
fn ensure_same_name(actual: &str, provided: &str) -> Result<()> {
    require(
        actual == provided,
        "NAME_MISMATCH",
        "请输入完整文件名及扩展名核对操作。",
    )
}
fn uploaded_id(data: &Value) -> String {
    first(&data["data"], &["residstr", "id", "fileId", "resid"])
}
fn confirmed(data: &Value) -> bool {
    !rejected(data) && (truth(&data["success"]) || truth(&data["result"]))
}
fn reply_id_ok(data: &Value, id: &str) -> bool {
    let returned = uploaded_id(data);
    returned.is_empty() || returned == id
}

impl Space<'_> {
    // For destructive folder operations bind the preview to the complete visible subtree.
    fn subtree(&self, root: Location) -> Result<(usize, String)> {
        let mut todo = VecDeque::from([root]);
        let mut seen = HashSet::new();
        let mut versions = vec![];
        while let Some(loc) = todo.pop_front() {
            require(
                seen.len() < MAX_WALK && seen.insert(loc.id().to_owned()),
                "FOLDER_LIMIT",
                "文件夹太大或目录重复，无法安全核对全部内容。",
            )?;
            let listing = self.list(Some(loc.id()))?;
            listing.full()?;
            for row in listing.rows {
                require(
                    !row.locked,
                    "CLOUD_RESTRICTED",
                    "目录中含有受限或共享内容，未修改整个文件夹。",
                )?;
                require(
                    versions.len() < 2000,
                    "FOLDER_LIMIT",
                    "子项目过多，请先分批整理。",
                )?;
                versions.push(row.version(self, false)?);
                if !row.file {
                    todo.push_back(loc.child(&row)?);
                }
            }
        }
        versions.sort_unstable();
        Ok((versions.len(), fingerprint(&versions)?))
    }

    fn checked(&self, c: &Client<'_>, intent: &Intent) -> Result<Checked> {
        let change = &intent.change;
        let recycle = matches!(change, Restore | Purge(_));
        let create = matches!(change, Mkdir(_) | Upload(_));
        let from = if recycle {
            Location {
                ids: vec![self.root.clone()],
                names: vec!["回收站".into()],
                locked: false,
            }
        } else {
            self.locate(&intent.folder)?
        };
        editable(&from)?;
        let listing = self.list((!recycle).then(|| from.id()))?;
        listing.full()?;
        let mut display = json!({"source":from.label(),"folder_id":from.id()});
        let mut to = None;
        let mut bytes = None;
        let (name, row, target) = if create {
            let name = match change {
                Mkdir(s) | Upload(s) => s,
                _ => return Err(bad()),
            };
            valid_name(name)?;
            listing.vacant(name)?;
            (
                name.clone(),
                None,
                json!(["drive", self.root, from.id(), name.to_lowercase()]),
            )
        } else {
            check_id(&intent.file_id)?;
            let entry = listing.item(&intent.file_id)?;
            valid_name(&entry.name)?;
            require(
                !entry.locked,
                "CLOUD_RESTRICTED",
                "平台未允许修改此项目或它是共享目录。",
            )?;
            if entry.version(self, recycle)? != intent.revision {
                return Err(changed());
            }
            display["kind"] = json!(if entry.file { "文件" } else { "文件夹" });
            display["file_id"] = json!(entry.id);
            if let Some(n) = entry.size {
                display["bytes"] = json!(n);
            }
            if !entry.file && matches!(change, Move(_) | Trash) {
                let (count, stamp) = self.subtree(from.child(entry)?)?;
                display["descendants"] = json!(count);
                display["contents_sha256"] = json!(stamp);
            }
            (
                entry.name.clone(),
                Some(entry.clone()),
                json!(["drive", self.root, entry.id]),
            )
        };
        let item = || row.as_ref().ok_or_else(bad);
        let mut message = match change {
            Mkdir(_) => format!("在「{}」新建仅自己可用的文件夹「{name}」。", from.label()),
            Upload(file) => {
                require(
                    storage::allowed_attachment(file),
                    "BAD_FILE",
                    "仅能上传当前账号的待交文件。",
                )?;
                let contents = storage::read_private(&c.app.paths.inbox()?.join(file), MAX_UPLOAD)?;
                require(!contents.is_empty(), "BAD_FILE", "不能上传空文件。")?;
                self.upload_permission(contents.len() as u64)?;
                display["bytes"] = json!(contents.len());
                display["sha256"] = json!(digest(&contents));
                let text = format!(
                    "将待交文件「{file}」（{}）上传到「{}」。保留主机副本，不提交作业。",
                    readable_size(contents.len() as u64),
                    from.label()
                );
                bytes = Some(contents);
                text
            }
            Rename(new_name) => {
                valid_name(new_name)?;
                listing.vacant(new_name)?;
                require(
                    !item()?.encrypted.is_empty(),
                    "UNKNOWN_PAGE",
                    "平台未提供重命名所需的文件信息。",
                )?;
                display["new_name"] = json!(new_name);
                format!("在「{}」把「{name}」重命名为「{new_name}」。", from.label())
            }
            Move(dest) => {
                let target = self.locate(dest)?;
                editable(&target)?;
                require(
                    from.id() != target.id() && !target.ids.contains(&item()?.id),
                    "INVALID_DESTINATION",
                    "目标须为其他目录，不能移入自身或子目录。",
                )?;
                self.list(Some(target.id()))?.vacant(&name)?;
                let text = format!(
                    "把「{name}」从「{}」移动到「{}」。",
                    from.label(),
                    target.label()
                );
                to = Some(target);
                text
            }
            Trash => {
                require(
                    !item()?.encrypted.is_empty(),
                    "UNKNOWN_PAGE",
                    "平台未提供移入回收站所需的文件信息。",
                )?;
                let bin = self.list(None)?;
                bin.full()?;
                if bin.rows.iter().any(|e| e.id == intent.file_id) {
                    return Err(changed());
                }
                format!(
                    "把「{}」里的「{name}」移到回收站。保留期限由平台决定。",
                    from.label()
                )
            }
            Restore => {
                let origin = &item()?.parent;
                require(
                    !origin.is_empty(),
                    "ORIGINAL_FOLDER_MISSING",
                    "回收站未给出原目录，无法安全还原。",
                )?;
                let target = self.locate(origin)?;
                editable(&target)?;
                self.list(Some(target.id()))?.vacant(&name)?;
                let text = format!("将回收站中的「{name}」还原到原目录「{}」。", target.label());
                to = Some(target);
                text
            }
            Purge(typed) => {
                ensure_same_name(&name, typed)?;
                require(
                    item()?.file,
                    "FOLDER_CONTENTS_UNKNOWN",
                    "回收站中无法核实子目录内容，不能永久删除整个文件夹。",
                )?;
                format!("永久删除回收站里的文件「{name}」。此操作不能撤销，也无法再从回收站还原。")
            }
            Pin(value) => {
                let old = item()?
                    .pinned
                    .ok_or_else(|| err("PIN_UNKNOWN", "平台未返回置顶状态。"))?;
                require(old != *value, "NO_CHANGE", "项目已经处于目标置顶状态。")?;
                format!("在「{}」{}「{name}」。", from.label(), change.verb())
            }
            Share(typed) => {
                ensure_same_name(&name, typed)?;
                let file = item()?;
                require(
                    file.file && file.shared != Some(true),
                    "SHARE_RESTRICTED",
                    "仅可为本人未分享的单个文件创建公开链接。",
                )?;
                display["access"] = json!("公开，无提取码，任何获得链接的人都可访问");
                display["valid_days"] = json!(1);
                format!(
                    "将「{}」中的「{name}」公开分享一天。任何获得链接的人都可访问。不会自动发送给他人。",
                    from.label()
                )
            }
        };
        if let Some(count) = display["descendants"].as_u64() {
            message.push_str(&format!("操作同时影响文件夹内的 {count} 个项目。"));
        }
        if let Some(dest) = &to {
            display["destination"] = json!(dest.label());
            display["destination_id"] = json!(dest.id());
        }
        display["name"] = json!(name);
        display["message"] = json!(message);
        let label = format!("{} · {name}", change.verb());
        Ok(Checked {
            row,
            from,
            to,
            bytes,
            display,
            label,
            target,
        })
    }

    fn upload_permission(&self, size: u64) -> Result<()> {
        require(
            !self.upload_token.is_empty(),
            "UPLOAD_UNAVAILABLE",
            "未取得云盘上传权限。",
        )?;
        let allowed = self
            .request(
                self.http
                    .get(format!("{HOST}/pcuserpan/checkUserCertifyAndUnit")),
                PAN,
            )
            .json()?;
        same_owner(&allowed, self.uid)?;
        require(
            confirmed(&allowed)
                && allowed
                    .get("newCode")
                    .is_none_or(|v| int(v) == Some(200001)),
            "UPLOAD_UNAVAILABLE",
            "云盘尚未确认上传资格，请先在官方端完成机构或身份核验。",
        )?;
        let limits = self
            .request(self.http.get(format!("{HOST}/opt/getLimitFlow")), PAN)
            .query(&[("encryptHex", ""), ("signId", "")])
            .json()?;
        same_owner(&limits, self.uid)?;
        require(
            !rejected(&limits) && truth(&limits["uploadFlag"]),
            "UPLOAD_UNAVAILABLE",
            "云盘当前不允许上传，请核实剩余空间和上传限制。",
        )?;
        require(
            positive(&limits["filesize"])?.is_some_and(|n| size <= n),
            "FILE_TOO_LARGE",
            "未能确认文件符合云盘当前的大小限制。",
        )
    }

    fn upload_url(&self, folder: &str) -> Result<Url> {
        let data = self
            .request(
                self.http
                    .get(format!("{HOST}/pcuserpanUpload/generateUploadUrl")),
                PAN,
            )
            .query(&[
                ("puid", self.uid),
                ("folderUpload", "false"),
                ("fldid", folder),
                ("_token", &self.upload_token),
                ("fid", self.fid),
            ])
            .json()?;
        same_owner(&data, self.uid)?;
        require(
            confirmed(&data),
            "UPLOAD_UNAVAILABLE",
            "平台未提供可用上传地址。",
        )?;
        let raw = data["uploadUrl"].as_str().ok_or_else(unknown)?;
        let url = net::join(HOST, raw, false)?;
        require(
            url.origin().ascii_serialization() == HOST
                && matches!(
                    url.path(),
                    "/v2/pcuserpanUpload/uploadUserFile" | "/pcuserpanUpload/uploadUserFile"
                )
                && dom::param(&url, "puid")?.as_deref() == Some(self.uid)
                && dom::param(&url, "fldid")?.as_deref() == Some(folder)
                && dom::param(&url, "fid")?.is_none_or(|v| v == self.fid)
                && dom::param(&url, "signature")?.is_some_and(|v| !v.is_empty()),
            "INVALID_UPLOAD_TARGET",
            "上传地址、账号或目录与预览不符，文件未发送。",
        )?;
        Ok(url)
    }

    fn send(&self, c: &Client<'_>, change: &Change, checked: &mut Checked, until: i64) -> Result {
        let source = checked.from.id();
        let plan = match change {
            Mkdir(name) => self.post("/opt/newRootfolder").form(&[
                ("parentId", source),
                ("name", name),
                ("selectDlid", "onlyme"),
                ("newfileid", "0"),
                ("cx_p_token", ""),
                ("puid", self.uid),
            ]),
            Upload(file) => {
                let url = self.upload_url(source)?;
                let part = multipart::Part::bytes(checked.bytes.take().ok_or_else(bad)?)
                    .file_name(file.clone())
                    .mime_str("application/octet-stream")
                    .map_err(|_| bad())?;
                self.request(
                    self.http.post(url.as_str()).header("Origin", HOST),
                    "https://pan-yz.chaoxing.com/pcuserpan/upload",
                )
                .multipart(multipart::Form::new().part("file", part))
            }
            Rename(name) => {
                let row = checked.row()?;
                self.post("/opt/rename").form(&[
                    ("name", name.as_str()),
                    ("resid", &row.id),
                    ("encryptedId", &row.encrypted),
                    ("puid", self.uid),
                ])
            }
            Move(_) => self.post("/opt/moveres").form(&[
                ("resids", checked.row()?.id.as_str()),
                (
                    "folderid",
                    &format!("{}_{}", checked.destination()?.id(), self.uid),
                ),
            ]),
            Trash => {
                let row = checked.row()?;
                self.post("/opt/delres").form(&[
                    ("resids", row.id.as_str()),
                    ("resourcetype", "0"),
                    ("puids", self.uid),
                    ("encryptedids", &row.encrypted),
                ])
            }
            Restore => self
                .post("/recycle/recover")
                .form(&[("resids", checked.row()?.id.as_str()), ("t", "0")]),
            Purge(_) => self
                .post("/recycle/delres")
                .form(&[("resids", &checked.row()?.id)]),
            Pin(value) => self
                .post(if *value {
                    "/opt/setupTop"
                } else {
                    "/opt/cancalTop"
                })
                .query(&[("parentId", source), ("fileinfoId", &checked.row()?.id)]),
            Share(_) => self.post("/share/create").form(&[
                ("resids", checked.row()?.id.as_str()),
                ("type", "SHARE_NORMAL"),
                ("vt", "VT_ONE_DAY"),
            ]),
        };
        // Folder traversal and platform upload checks may outlast a claimed preview.
        require(
            (until.saturating_sub(PREVIEW_SECONDS)..until).contains(&now()),
            "EXPIRED",
            "预览已过期，未写入云盘。",
        )?;
        c.begin_write()?;
        let reply = plan.send()?;
        require(reply.status == 200, "CLOUD_REPLY", "未能确认平台响应。")?;
        let data = reply.json()?;
        same_owner(&data, self.uid)?;
        same_owner(&data["data"], self.uid)?;
        Ok(data)
    }

    fn matches_at(&self, parent: &Location, old: &Entry, name: &str) -> Result<Entry> {
        let list = self.list(Some(parent.id()))?;
        let row = list.item(&old.id)?;
        if row.name != name
            || row.file != old.file
            || (old.size.is_some() && row.size != old.size)
            || (!old.object.is_empty() && row.object != old.object)
        {
            return Err(changed());
        }
        Ok(row.clone())
    }
    fn absent(&self, source: Option<&Location>, id: &str) -> Result<bool> {
        let list = self.list(source.map(Location::id))?;
        list.full()?;
        Ok(list.rows.iter().all(|r| r.id != id))
    }
    fn verify(&self, change: &Change, checked: &Checked, receipt: &Value) -> Result {
        let mut result =
            json!({"state":"verified","verified":true,"message":"已在云盘中重新核实本次操作。"});
        let old = || checked.row();
        let source = &checked.from;
        match change {
            Mkdir(name) | Upload(name) => {
                let list = self.list(Some(source.id()))?;
                list.full()?;
                let matches = list
                    .rows
                    .iter()
                    .filter(|item| item.name == *name)
                    .collect::<Vec<_>>();
                let [row] = matches.as_slice() else {
                    return Err(changed());
                };
                if row.file != matches!(change, Upload(_))
                    || !reply_id_ok(receipt, &row.id)
                    || (!row.file && (row.locked || uploaded_id(receipt).is_empty()))
                {
                    return Err(changed());
                }
                let data = &receipt["data"];
                if !data["name"].is_null() && data["name"] != *name {
                    return Err(changed());
                }
                if matches!(change, Upload(_)) {
                    let remote = first(data, &["objectId", "objectid"]);
                    if row.size != checked.display["bytes"].as_u64()
                        || (!remote.is_empty() && remote != row.object)
                        || (!data["size"].is_null() && positive(&data["size"])? != row.size)
                        || (uploaded_id(receipt).is_empty() && remote.is_empty())
                    {
                        return Err(changed());
                    }
                }
                result["file_id"] = json!(row.id);
                result["folder"] = json!(source.address());
            }
            Rename(name) => {
                if !reply_id_ok(receipt, &old()?.id) {
                    return Err(changed());
                }
                self.matches_at(source, old()?, name)?;
            }
            Move(_) => {
                self.matches_at(checked.destination()?, old()?, &old()?.name)?;
                if !self.absent(Some(source), &old()?.id)? {
                    return Err(changed());
                }
            }
            Trash => {
                let bin = self.list(None)?;
                let record = bin.item(&old()?.id)?;
                if record.name != old()?.name
                    || record.file != old()?.file
                    || (!record.parent.is_empty() && record.parent != source.id())
                    || !self.absent(Some(source), &record.id)?
                {
                    return Err(changed());
                }
            }
            Restore => {
                self.matches_at(checked.destination()?, old()?, &old()?.name)?;
                if !self.absent(None, &old()?.id)? {
                    return Err(changed());
                }
            }
            Purge(_) => {
                if !self.absent(None, &old()?.id)? {
                    return Err(changed());
                }
            }
            Pin(value) => {
                let current = self.matches_at(source, old()?, &old()?.name)?;
                if current.pinned != Some(*value) {
                    return Err(changed());
                }
            }
            Share(_) => {
                let data = &receipt["data"];
                let link = share_link(data, &old()?.name)?;
                let current = self.matches_at(source, old()?, &old()?.name)?;
                if current.shared != Some(true) {
                    return Err(changed());
                }
                result["share_link"] = json!(link);
                result["expires_at_ms"] = data["end"].clone();
                result["message"] =
                    json!("平台已返回一天期公开链接，文件列表已标为分享。未发送给任何人。");
            }
        }
        Ok(result)
    }
}

fn share_link(data: &Value, name: &str) -> Result<String> {
    let start = int(&data["begin"]).ok_or_else(unknown)?;
    let end = int(&data["end"]).ok_or_else(unknown)?;
    let link = data["weburl"].as_str().ok_or_else(unknown)?;
    let url = net::safe(link, false)?;
    let safe_id = url.path().strip_prefix("/share/info/").is_some_and(|s| {
        (8..=128).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    });
    require(
        data["name"] == name
            && data["type"] == "SHARE_NORMAL"
            && (data["password"].is_null() || data["password"] == "")
            && end.checked_sub(start) == Some(86_400_000)
            && start.abs_diff(now() * 1000) <= 300_000
            && url.query().is_none()
            && matches!(
                url.host_str(),
                Some("pan-yz.chaoxing.com" | "pan-yz.cldisk.com")
            )
            && safe_id
            && url.as_str() == link,
        "SHARE_UNVERIFIED",
        "平台未能确认分享对象和有效期，请在官方云盘核查。",
    )?;
    Ok(link.to_owned())
}

impl Client<'_> {
    pub(crate) fn prepare_drive(
        &self,
        change: Change,
        folder: String,
        file_id: String,
        revision: String,
    ) -> Result {
        let intent = Intent {
            change,
            folder,
            file_id,
            revision,
        };
        let space = Space::open(self)?;
        let checked = space.checked(self, &intent)?;
        let stamp = checked.stamp()?;
        Preview {
            kind: intent.change.kind(),
            target: checked.target,
            label: checked.label,
            payload: json!({"intent":intent,"stamp":stamp,"until":now()+PREVIEW_SECONDS}),
            display: checked.display,
            ttl: PREVIEW_SECONDS,
            client: self,
        }
        .save()
    }
    pub(crate) fn commit_drive(&self, kind: &str, body: &Value) -> Result {
        let intent: Intent = serde_json::from_value(body["intent"].clone()).map_err(|_| bad())?;
        require(
            intent.change.kind() == kind,
            "INVALID_INPUT",
            "云盘操作不匹配。",
        )?;
        let space = Space::open(self)?;
        let mut ready = space.checked(self, &intent)?;
        if body["stamp"] != ready.stamp()? {
            return Err(changed());
        }
        let until = int(&body["until"]).ok_or_else(bad)?;
        let result=space.send(self,&intent.change,&mut ready,until).and_then(|receipt|{
            if rejected(&receipt) && !truth(&receipt["success"]) && !truth(&receipt["result"]){
                return Ok(json!({"state":"rejected","verified":false,"message":"平台拒绝了本次云盘操作。"}));
            }
            if !confirmed(&receipt){return Err(unknown());}
            self.verify_generation()?;
            space.verify(&intent.change,&ready,&receipt)
        });
        match result {
            Ok(data) => Ok(data),
            Err(e) if !self.started.get() => Err(e),
            Err(_) => Ok(json!({"state":"uncertain","verified":false,
                "message":if matches!(intent.change,Share(_)) {
                    "可能已生成公开链接，但未核实权限或期限。请立即查看官方云盘「我的分享」，不要重试。"
                }else{"平台已应答，但未能核实最终文件状态。请先查看云盘或回收站，勿重复执行。"}})),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_share_must_match_a_single_public_day_and_an_official_uncredentialed_address() {
        let begin = now() * 1000;
        let valid = json!({"weburl":"https://pan-yz.cldisk.com/share/info/demo-share-1234","name":"资料.pdf",
            "type":"SHARE_NORMAL","begin":begin,"end":begin+86_400_000});
        assert!(share_link(&valid, "资料.pdf").is_ok());
        assert!(share_link(&valid, "其他.pdf").is_err());
        for (k, v) in [
            ("type", json!("SHARE_APP")),
            ("password", json!("fixture")),
            ("password", json!({"hidden":true})),
            ("begin", json!(begin - 7 * 86_400_000)),
            ("end", json!(begin + 604_800_000)),
            (
                "weburl",
                json!("https://pan-yz.cldisk.com/share/info/test1234?key=fixture"),
            ),
            (
                "weburl",
                json!("https://pan-yz.cldisk.com/download/downloadFileV2"),
            ),
            (
                "weburl",
                json!("https://pan-yz.cldisk.com/share/info/x/../../bad"),
            ),
            (
                "weburl",
                json!("https://i.chaoxing.com/share/info/test1234"),
            ),
            (
                "weburl",
                json!("http://pan-yz.cldisk.com/share/info/test1234"),
            ),
        ] {
            let mut changed = valid.clone();
            changed[k] = v;
            assert!(share_link(&changed, "资料.pdf").is_err());
        }
    }
}
