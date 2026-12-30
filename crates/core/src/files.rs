use crate::{
    auth::Client,
    common::*,
    courses::Course,
    dom,
    net::{ANS, MOOC, Plan, Stream},
    storage::{self, MAX_DOWNLOAD},
};
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::json;
use std::{
    collections::{BTreeSet, VecDeque},
    io::Read,
    path::Path,
    sync::LazyLock,
};

const PAN: &str = "https://pan-yz.chaoxing.com/pcuserpan/index";
struct Material {
    name: String,
    kind: String,
    id: String,
    enc: String,
}
impl Material {
    fn directory(&self) -> bool {
        self.kind == "afolder"
    }
}
fn parse(page: &str) -> Result<Vec<Material>> {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"toOpen\(\s*'([^']*)','([^']*)',(\d+),'[^']*',\s*'[^']*','[^']*',[^,]+,[^,]+,'[^']*','([^']*)'"#).unwrap()
    });
    let mut rows = vec![];
    for m in ITEM.captures_iter(page) {
        let name = percent_decode_str(&m[1])
            .decode_utf8()
            .map_err(|_| unknown())?
            .into_owned();
        rows.push(Material {
            name: dom::unescape(&name),
            kind: m[2].into(),
            id: m[3].into(),
            enc: m[4].into(),
        });
    }
    if page.matches("toOpen(").count() > rows.len()
        || (rows.is_empty()
            && ![
                "暂无资料",
                "暂无文件",
                "没有资料",
                "暂无数据",
                "empty-data",
                "no-data",
            ]
            .iter()
            .any(|k| page.contains(k)))
    {
        return Err(unknown());
    }
    Ok(rows)
}

pub(crate) fn download(plan: Plan<'_>, dest: &Path, name: &str, expected: Option<u64>) -> Result {
    save(plan.download()?, dest, name, expected)
}
fn save(s: Stream, dest: &Path, name: &str, expected: Option<u64>) -> Result {
    let (media, size) = download_headers(&s, false)?;
    require(
        size.zip(expected).is_none_or(|(n, e)| n == e),
        "SIZE_CHANGED",
        "文件大小已变化。",
    )?;
    let mut body = s.body;
    let mut prefix = vec![];
    body.by_ref().take(1024).read_to_end(&mut prefix)?;
    validate_prefix(&prefix)?;
    let name = download_name(name, &media)?;
    let expected = size.or(expected);
    storage::store(
        dest,
        &name,
        prefix.as_slice().chain(body),
        expected.unwrap_or(MAX_DOWNLOAD).min(MAX_DOWNLOAD),
        expected,
    )
}

pub(crate) fn download_headers(s: &Stream, partial: bool) -> Result<(String, Option<u64>)> {
    let headers = &s.headers;
    let media = headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let bad_type = media.split(['/', '+']).any(|m| {
        matches!(
            m,
            "html" | "xml" | "xhtml" | "json" | "javascript" | "x-javascript" | "svg"
        )
    });
    require(
        (s.status == 200 || (partial && s.status == 206))
            && !media.starts_with("multipart/")
            && !bad_type
            && (s.status == 206 || !headers.contains_key("content-range"))
            && [
                "content-length",
                "content-encoding",
                "content-type",
                "content-range",
                "etag",
            ]
            .iter()
            .all(|h| headers.get_all(*h).iter().count() <= 1)
            && headers
                .get("content-encoding")
                .is_none_or(|v| v == "identity"),
        "NOT_FILE",
        "平台未返回可保存的文件。",
    )?;
    let size = headers
        .get("content-length")
        .map(|v| {
            v.to_str()
                .ok()
                .and_then(|n| n.parse::<u64>().ok())
                .ok_or_else(unknown)
        })
        .transpose()?;
    require(
        size.is_none_or(|n| n > 0 && n <= MAX_DOWNLOAD),
        "FILE_TOO_LARGE",
        "下载大小不符合限制。",
    )?;
    Ok((media, size))
}
pub(crate) fn validate_prefix(prefix: &[u8]) -> Result<()> {
    let lower = String::from_utf8_lossy(prefix)
        .trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n'])
        .to_ascii_lowercase();
    require(
        ![
            "<!doctype html",
            "<html",
            "<script",
            "<svg",
            "<?xml",
            "<head",
        ]
        .iter()
        .any(|s| lower.starts_with(s)),
        "NOT_FILE",
        "返回内容为网页，未保存。",
    )
}
pub(crate) fn download_name(name: &str, media: &str) -> Result<String> {
    let mut name = storage::filename(if name.is_empty() { "download" } else { name })?;
    let ext = Path::new(&name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !(storage::allowed_attachment(&name)
        || matches!(
            ext.as_str(),
            "md" | "webp" | "m4a" | "mov" | "epub" | "amr" | "wav" | "ics"
        ))
    {
        name.push_str(match media {
            "image/jpeg" => ".jpg",
            "image/png" => ".png",
            "image/gif" => ".gif",
            "image/webp" => ".webp",
            "application/pdf" => ".pdf",
            _ => ".bin",
        });
    }
    storage::filename(&name)
}
impl Client<'_> {
    fn material_page(&self, c: &Course, folder: Option<(&str, &str)>) -> Result<Vec<Material>> {
        let mut pairs = vec![
            ("courseid", c.id.as_str()),
            ("clazzid", &c.class),
            ("cpi", &c.cpi),
            ("ut", "s"),
        ];
        if let Some((f, k)) = folder {
            pairs.push(("dataId", id(f)?));
            pairs.push(("enc", k));
        }
        parse(
            &self
                .http
                .get(format!("{ANS}/coursedata/stu-datalist"))
                .query(&pairs)
                .text()?,
        )
    }
    fn material_path(&self, c: &Course, folder: &str) -> Result<Vec<Material>> {
        let mut rows = self.material_page(c, None)?;
        if !folder.is_empty() {
            require(
                folder.split('/').count() <= 10,
                "DEPTH",
                "资料目录超过十层。",
            )?;
            for part in folder.split('/') {
                id(part)?;
                let hits = rows
                    .iter()
                    .filter(|r| r.directory() && r.id == part)
                    .collect::<Vec<_>>();
                require(hits.len() == 1, "FOLDER_MISSING", "无法唯一定位资料目录。")?;
                rows = self.material_page(c, Some((part, &hits[0].enc)))?;
            }
        }
        Ok(rows)
    }
    pub fn materials(&self, s: &str, folder: &str, search: &str) -> Result {
        let c = self.course(s)?;
        let mut queue = VecDeque::from([(folder.to_owned(), None::<Material>)]);
        let mut visited = BTreeSet::new();
        let mut hits = Vec::new();
        let mut truncated = false;
        let term = search.to_lowercase();
        while let Some((path, parent)) = queue.pop_front() {
            let key = path.rsplit('/').next().unwrap_or("").to_owned();
            if !visited.insert(key) {
                continue;
            }
            if visited.len() > 30 {
                truncated = true;
                break;
            }
            let rows = match parent {
                Some(r) => self.material_page(&c, Some((&r.id, &r.enc)))?,
                None => self.material_path(&c, folder)?,
            };
            for row in rows {
                let nested = if path.is_empty() {
                    row.id.clone()
                } else {
                    format!("{path}/{}", row.id)
                };
                if row.name.to_lowercase().contains(&term) {
                    if hits.len() >= 200 {
                        truncated = true;
                        break;
                    }
                    let mut data =
                        json!({"folder":path,"id":row.id,"name":row.name,"type":row.kind});
                    if row.directory() {
                        data["open_folder"] = json!(nested);
                    }
                    hits.push(data);
                }
                if !term.is_empty() && row.directory() && !visited.contains(&row.id) {
                    if nested.matches('/').count() < 10 && queue.len() < 30 {
                        queue.push_back((nested, Some(row)));
                    } else {
                        truncated = true;
                    }
                }
            }
            if hits.len() >= 200 && !queue.is_empty() {
                truncated = true;
                break;
            }
        }
        Ok(json!({"items":hits,"truncated":truncated}))
    }
    pub fn download_material(&self, s: &str, file: &str, folder: &str) -> Result {
        self.download_material_with(s, file, folder, false)
    }
    pub(crate) fn download_material_with(
        &self,
        s: &str,
        file: &str,
        folder: &str,
        restart: bool,
    ) -> Result {
        let c = self.course(s)?;
        id(file)?;
        let matches = self
            .material_path(&c, folder)?
            .into_iter()
            .filter(|m| !m.directory() && m.id == file)
            .collect::<Vec<_>>();
        require(matches.len() == 1, "FILE_MISSING", "无法唯一定位指定文件。")?;
        let req = self
            .http
            .get(format!("{MOOC}/coursedata/downloadData"))
            .query(&[
                ("dataId", file),
                ("classId", &c.class),
                ("cpi", &c.cpi),
                ("courseId", &c.id),
                ("ut", "s"),
            ])
            .header("Referer", "https://pan-yz.chaoxing.com/");
        self.save_offline(
            req,
            crate::offline::Source::Course {
                course: c.key,
                folder: folder.to_owned(),
                file_id: file.to_owned(),
            },
            &matches[0].name,
            None,
            restart,
        )
    }
    pub fn drive_file(&self, file: &str, folder: &str) -> Result {
        self.drive_file_with(file, folder, false)
    }
    pub(crate) fn drive_file_with(&self, file: &str, folder: &str, restart: bool) -> Result {
        id(file)?;
        let listing = self.pan(folder)?;
        let row = listing["items"]
            .as_array()
            .ok_or_else(unknown)?
            .iter()
            .find(|v| v["id"] == file && v["kind"] == "file")
            .ok_or_else(|| err("FILE_MISSING", "云盘目录下未找到该文件。"))?;
        let size = row["filesize"].as_u64().ok_or_else(unknown)?;
        require(
            size > 0 && size < MAX_DOWNLOAD,
            "FILE_TOO_LARGE",
            "云盘文件须小于 500 MiB。",
        )?;
        let req = self
            .http
            .get("https://pan-yz.chaoxing.com/download/downloadFileV2")
            .header("Referer", PAN)
            .query(&[
                ("fleid", file),
                ("puid", &string(&row["puid"])),
                ("currentFolderId", &string(&listing["folder"])),
                ("p_auth_token", ""),
                ("encryptedId", &string(&row["encrypted_id"])),
                ("auditRecordIdEnc", ""),
            ]);
        self.save_offline(
            req,
            crate::offline::Source::Drive {
                folder: string(&listing["path"]),
                file_id: file.to_owned(),
            },
            &string(&row["name"]),
            Some(size),
            restart,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_download_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("out");
        let make = |bytes: Vec<u8>, mime: &str| {
            let mut h = reqwest::header::HeaderMap::new();
            h.insert("content-type", mime.parse().unwrap());
            Stream {
                status: 200,
                headers: h,
                body: Box::new(std::io::Cursor::new(bytes)),
            }
        };
        for r in [
            make(b"<html>login".to_vec(), "text/plain"),
            make(vec![1], "application/json"),
            make(vec![2], "text/plain"),
        ] {
            assert!(save(r, &dir, "file.pdf", Some(4)).is_err());
        }
        let saved = save(
            make(
                vec![1, 2, 3],
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ),
            &dir,
            "data.docx",
            Some(3),
        )
        .unwrap();
        assert!(string(&saved["path"]).ends_with("data.docx"));
    }
    #[test]
    fn parse_open() {
        let raw = r#"<dt onclick="toOpen('%E6%96%87.pdf','pdf',53,'x', 'x','x',1,1,'x','internal',false)">"#;
        assert_eq!(parse(raw).unwrap()[0].name, "文.pdf");
        assert!(parse("bad response").is_err());
    }
}
