//! A resumed download always goes through a fresh listing and the normal trusted HTTP plan.
//! The original link can expire and is never saved.
use super::*;
use crate::{
    files::{download_headers, download_name, validate_prefix},
    net::{Plan, Stream},
};
use std::io::{self, Write};
use tempfile::TempPath;

const CHECKPOINT: u64 = 4 * MIB;

fn budget_error() -> Problem {
    err(
        "DOWNLOAD_BUDGET",
        "下载达到本次文件流量上限，未保存为完整文件。",
    )
}

// Meter actual response-body bytes, including failed reads followed by an error.
// The transport may internally buffer more; no application read goes past the budget.
struct Meter<'a> {
    body: Box<dyn Read + Send>,
    remaining: &'a mut u64,
}
impl Read for Meter<'_> {
    fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
        let limit = (*self.remaining).min(target.len() as u64) as usize;
        if limit == 0 {
            return Ok(0);
        }
        let count = self.body.read(&mut target[..limit])?;
        *self.remaining -= count as u64;
        Ok(count)
    }
}

impl Source {
    fn same_download(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Drive {
                    folder: a,
                    file_id: x,
                },
                Self::Drive {
                    folder: b,
                    file_id: y,
                },
            ) => {
                x == y
                    && (a == b
                        || ((!a.contains('/') || !b.contains('/'))
                            && a.rsplit('/').next() == b.rsplit('/').next()))
            }
            _ => self == other,
        }
    }
}
fn range_error() -> Problem {
    err(
        "BAD_RANGE",
        "平台返回的续传范围或版本不一致。保留原进度，请选择重新下载。",
    )
}
fn strong_etag(value: &str) -> bool {
    (3..=256).contains(&value.len())
        && value.starts_with('"')
        && value.ends_with('"')
        && value[1..value.len() - 1]
            .bytes()
            .all(|b| b == 0x21 || (0x23..=0x7e).contains(&b))
}

fn etag(s: &Stream) -> Option<String> {
    s.headers
        .get("etag")?
        .to_str()
        .ok()
        .filter(|v| strong_etag(v))
        .map(str::to_owned)
}
fn range_end(stream: &Stream, old: &Record, size: Option<u64>) -> Result<u64> {
    let raw = stream
        .headers
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes "))
        .ok_or_else(range_error)?;
    let (span, total) = raw.split_once('/').ok_or_else(range_error)?;
    let (start, end) = span.split_once('-').ok_or_else(range_error)?;
    let num = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
            .ok_or_else(range_error)
    };
    let (start, end, total) = (num(start)?, num(end)?, num(total)?);
    if Some(total) != old.total
        || start != old.bytes
        || end < start
        || end >= total
        || total > MAX_DOWNLOAD
        || size.is_some_and(|n| n != end - start + 1)
        || etag(stream) != old.validator
        || old.validator.is_none()
    {
        return Err(range_error());
    }
    Ok(end + 1)
}

impl Record {
    fn checkpoint(&mut self, file: &File, hash: &Sha256, bytes: u64) -> Result<()> {
        file.sync_data()?;
        self.sha256 = format!("{:x}", hash.clone().finalize());
        self.bytes = bytes;
        self.updated = now();
        Ok(())
    }
    // A crash can leave uncommitted bytes after the last verified checkpoint.
    // They are never included in the next Range offset or hash.
    fn partial(&self, app: &Core) -> Result<(File, Sha256)> {
        let mut file = storage::private_rw(&self.path(app)?)?;
        let length = file.metadata()?.len();
        if length < self.bytes || length > self.total.unwrap_or(MAX_DOWNLOAD) {
            return Err(changed());
        }
        let hash = hash_reader(&mut file, self.bytes)?;
        if format!("{:x}", hash.clone().finalize()) != self.sha256 {
            return Err(changed());
        }
        Ok((file, hash))
    }
}

impl Client<'_> {
    pub(crate) fn offline_resume(&self, key: &str, restart: bool) -> Result {
        let db = self.offline_index()?;
        let r = db.get(key)?;
        require(r.pending, "NOT_PENDING", "该下载已经结束。")?;
        match &r.source {
            Source::Course {
                course,
                folder,
                file_id,
            } => self.download_material_with(course, file_id, folder, restart),
            Source::Drive { folder, file_id } => self.drive_file_with(file_id, folder, restart),
            Source::Local => Err(bad()),
        }
    }

    pub(crate) fn save_offline(
        &self,
        plan: Plan<'_>,
        source: Source,
        name: &str,
        expected: Option<u64>,
        restart: bool,
    ) -> Result {
        let mut remaining = MAX_DOWNLOAD + 1;
        self.save_offline_budget(plan, source, name, expected, restart, &mut remaining)
    }

    pub(crate) fn save_offline_budget(
        &self,
        mut plan: Plan<'_>,
        source: Source,
        name: &str,
        expected: Option<u64>,
        restart: bool,
        remaining: &mut u64,
    ) -> Result {
        if *remaining == 0 {
            return Err(budget_error());
        }
        let mut db = self.offline_index()?;
        let previous = db
            .items
            .iter()
            .position(|r| r.pending && r.source.same_download(&source));
        if previous.is_none() {
            db.room()?;
        }
        let mut resume = None;
        if let Some(i) = previous
            && !restart
        {
            let old = &db.items[i];
            if let Some(tag) = old.validator.as_ref().filter(|s| strong_etag(s))
                && old.total.is_some_and(|total| {
                    old.bytes > 0 && old.bytes < total && expected.is_none_or(|n| n == total)
                })
            {
                resume = Some(old.partial(self.app)?);
                plan = plan
                    .header("Range", &format!("bytes={}-", old.bytes))
                    .header("If-Range", tag);
            }
        }
        if resume.is_none() && expected.is_some_and(|n| n > *remaining) {
            return Err(budget_error());
        }
        let mut stream = plan.download()?;
        let (media, size) = download_headers(&stream, resume.is_some())?;
        if size.is_some_and(|n| n > *remaining)
            || (stream.status == 200 && expected.is_some_and(|n| n > *remaining))
        {
            return Err(budget_error());
        }
        // Inspect a replacement body before discarding any earlier progress. Some login
        // gateways return HTML with status 200 and an incorrect application/octet-stream.
        let mut prefix = Vec::new();
        let mut interrupted = false;
        if stream.status == 200 {
            interrupted = stream
                .body
                .by_ref()
                .take(1024.min(*remaining))
                .read_to_end(&mut prefix)
                .is_err();
            *remaining -= prefix.len() as u64;
            if interrupted {
                stream.body = Box::new(io::empty());
            }
            require(
                !prefix.is_empty(),
                "INCOMPLETE",
                "未收到文件内容，未改动原下载进度。",
            )?;
            validate_prefix(&prefix)?;
            require(
                prefix.len() as u64 <= size.or(expected).unwrap_or(MAX_DOWNLOAD),
                "SIZE_CHANGED",
                "文件长度与平台声明不符。",
            )?;
        }
        let file_name = download_name(name, &media)?;
        let new = Record::new(source, file_name)?;
        let (index, start, mut file, mut hash, stop) = if stream.status == 206 {
            let i = previous.ok_or_else(range_error)?;
            let old = &mut db.items[i];
            let end = range_end(&stream, old, size)?;
            let (f, h) = resume.ok_or_else(range_error)?;
            old.source = new.source;
            // On a redirect the media type can differ; preserve the safe name originally assigned.
            f.set_len(old.bytes)?;
            old.removal = None;
            (i, old.bytes, f, h, Some(end))
        } else {
            require(
                size.zip(expected)
                    .is_none_or(|(found, wanted)| found == wanted),
                "SIZE_CHANGED",
                "下载大小与目录记录不一致，请先刷新。",
            )?;
            let mut r = new;
            r.pending = true;
            r.total = size.or(expected);
            r.validator = r.total.and_then(|_| etag(&stream));
            storage::private_dir(&self.app.paths.downloads)?;
            let index = if let Some(i) = previous {
                r.offline_id.clone_from(&db.items[i].offline_id);
                db.items[i] = r;
                i
            } else {
                db.items.push(r);
                db.items.len() - 1
            };
            let path = db.items[index].path(self.app)?;
            // Replace a stale partial path atomically, without following or truncating its target.
            if path.is_symlink() {
                return Err(changed());
            }
            let temporary = tempfile::NamedTempFile::new_in(&self.app.paths.downloads)?;
            let file = if previous.is_some() {
                temporary.persist(&path).map_err(|e| e.error)?
            } else {
                temporary.persist_noclobber(&path).map_err(|e| e.error)?
            };
            (index, 0, file, Sha256::new(), db.items[index].total)
        };
        db.save(self.app)?;
        let mut bytes = start;
        let mut body = prefix.as_slice().chain(Meter {
            body: stream.body,
            remaining,
        });
        let mut buf = [0u8; 64 * 1024];
        loop {
            let count = match body.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    interrupted = true;
                    break;
                }
            };
            if bytes + count as u64 > stop.unwrap_or(MAX_DOWNLOAD) {
                file.set_len(db.items[index].bytes)?;
                return Err(err(
                    "SIZE_CHANGED",
                    "收到的字节数超过声明长度或 500 MiB 限制，下载已停止。",
                ));
            }
            file.write_all(&buf[..count])?;
            hash.update(&buf[..count]);
            bytes += count as u64;
            if bytes - db.items[index].bytes >= CHECKPOINT && Some(bytes) != stop {
                db.items[index].checkpoint(&file, &hash, bytes)?;
                db.save(self.app)?;
            }
        }
        if bytes > 0 {
            let mut head = vec![0u8; bytes.min(1024) as usize];
            file.rewind()?;
            file.read_exact(&mut head)?;
            if let Err(e) = validate_prefix(&head) {
                let invalid = db.items[index].path(self.app)?;
                drop(file);
                fs::remove_file(invalid)?;
                db.items.remove(index);
                db.save(self.app)?;
                return Err(e);
            }
        }
        db.items[index].checkpoint(&file, &hash, bytes)?;
        // Unknown-length streams cannot prove EOF at the exact budget without
        // an extra read. Leave a checkpoint instead of publishing a truncated file.
        if *remaining == 0 && size.is_none() {
            db.save(self.app)?;
            return Err(budget_error().with(db.items[index].view(self.app)));
        }
        if interrupted
            || bytes == 0
            || stop.is_some_and(|n| bytes != n)
            || db.items[index].total.is_some_and(|n| bytes != n)
        {
            db.save(self.app)?;
            let r = &db.items[index];
            let message = if r.validator.is_some() && bytes > 0 && Some(bytes) != r.total {
                "下载中断，已保存校验进度。可在离线资料中继续。"
            } else {
                "下载中断。平台未提供可安全续传的版本信息，请在离线资料中重新下载。"
            };
            return Err(err("INCOMPLETE", message).with(r.view(self.app)));
        }
        self.verify_generation()?;
        drop(file);
        let original = db.reserved_name(&db.items[index].name)?;
        let record = &mut db.items[index];
        let mut part = TempPath::try_from_path(record.path(self.app)?)?;
        part.disable_cleanup(true);
        let mut path = self.app.paths.downloads.join(&original);
        for attempt in 0..10 {
            match part.persist_noclobber(&path) {
                Ok(()) => {
                    record.pending = false;
                    record.validator = None;
                    record.total = Some(bytes);
                    record.name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or_else(bad)?
                        .to_owned();
                    let mut output = record.view(self.app);
                    output["path"] = json!(path);
                    output["resumed_bytes"] = json!(start);
                    db.save(self.app)?;
                    return Ok(output);
                }
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists && attempt < 9 => {
                    part = e.path;
                    let next = unique_name(&original)?;
                    require(
                        allowed(&next),
                        "BAD_NAME",
                        "文件重名，无法分配安全的新名称。",
                    )?;
                    path = self.app.paths.downloads.join(next);
                }
                Err(e) => return Err(e.error.into()),
            }
        }
        Err(err("FILE_EXISTS", "未能分配新文件名。"))
    }
}
