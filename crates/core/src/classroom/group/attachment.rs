//! One staged, preview-bound attachment. The private browser receives bytes
//! only at execution; neither a journal body nor a status file stores them.
use super::*;
use crate::storage::{BRIDGE_BLOCK, MIB, allowed_attachment, browser_file_parts, read_private};
use base64::{Engine as _, engine::general_purpose::STANDARD};

const LIMIT: u64 = 8 * MIB;
fn read(c: &Client<'_>, name: &str) -> Result<(Value, Vec<u8>)> {
    require(
        allowed_attachment(name) && clean(name, 210) == name,
        "BAD_FILE",
        "请选择当前账号待交目录中的文件名。",
    )?;
    let bytes = read_private(&c.app.paths.inbox()?.join(name), LIMIT)?;
    let ext = name
        .rsplit('.')
        .next()
        .ok_or_else(bad)?
        .to_ascii_lowercase();
    let matched = match ext.as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        "pdf" => bytes.starts_with(b"%PDF-"),
        "txt" => !bytes.contains(&0) && std::str::from_utf8(&bytes).is_ok(),
        "docx" | "pptx" | "xlsx" => bytes.starts_with(b"PK\x03\x04"),
        _ => false,
    };
    require(
        matched && !bytes.is_empty(),
        "BAD_FILE",
        "请使用单个 8 MiB 以内的 PNG、JPEG、PDF、TXT、DOCX、PPTX 或 XLSX 文件，并核对实际格式。",
    )?;
    let mime = mime_guess::from_ext(&ext).first_or_octet_stream();
    Ok((
        json!({"name":name,"bytes":bytes.len(),"mime":mime.essence_str(),"sha256":digest(&bytes)}),
        bytes,
    ))
}

pub(super) fn describe(c: &Client<'_>, name: &str) -> Result {
    if name.is_empty() {
        return Ok(Value::Null);
    }
    read(c, name).map(|(meta, _)| meta)
}
pub(super) fn materialize(c: &Client<'_>, b: &Value) -> Result {
    let mut result = b.clone();
    if !b["file"].is_null() {
        require(
            matches!(b["op"].as_str(), Some("fill" | "submit")),
            "BAD_FILE",
            "此操作不能附带文件。",
        )?;
        let (current, bytes) = read(c, b["file"]["name"].as_str().ok_or_else(bad)?)?;
        require(
            current == b["file"],
            "FILE_CHANGED",
            "待交附件的内容或文件名已变化，请重新核对。",
        )?;
        if bytes.len() <= BRIDGE_BLOCK {
            result["_encoded"] = Value::String(STANDARD.encode(bytes));
        } else {
            result["_transfer"] = json!(random_id()?);
            result["_parts"] = Value::Array(
                browser_file_parts(&bytes)
                    .map(|(offset, content)| json!({"offset":offset,"content":content}))
                    .collect(),
            );
        }
    }
    Ok(result)
}
pub(super) fn parts(b: &Value) -> &[Value] {
    b["_parts"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
pub(super) fn receipt(record: &Value, expected: &Value) -> bool {
    let mut found = false;
    for key in ["attachment", "attachments", "files"] {
        let value = &record[key];
        if !populated(value) {
            continue;
        }
        if found || expected.is_null() {
            return false;
        }
        let entry = match value {
            Value::Array(list) if list.len() == 1 => &list[0],
            Value::Object(_) => value,
            _ => return false,
        };
        if first(entry, &["name", "fileName"]) != expected["name"]
            || int(&entry["bytes"]).or_else(|| int(&entry["size"])) != int(&expected["bytes"])
            || string(&entry["sha256"]).to_ascii_lowercase() != expected["sha256"]
        {
            return false;
        }
        found = true;
    }
    found != expected.is_null()
}
