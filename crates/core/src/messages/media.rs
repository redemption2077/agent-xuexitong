use super::*;
use crate::storage;
use std::io::Read;

pub(super) fn bytes(hub: &Hub<'_>, part: &codec::Part, limit: u64) -> Result<Vec<u8>> {
    require(
        part.size <= limit,
        "FILE_TOO_LARGE",
        "消息附件超出当前操作的大小限制。",
    )?;
    let res = hub.media(part)?;
    let declared = res
        .headers
        .get("content-length")
        .map(|v| v.to_str().ok()?.parse::<u64>().ok());
    let kind = res
        .headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_lowercase();
    require(
        res.status == 200
            && !["html", "xml", "javascript", "json", "svg"]
                .iter()
                .any(|k| kind.contains(k))
            && res
                .headers
                .get("content-encoding")
                .is_none_or(|v| v == "identity")
            && declared.is_none_or(|n| n.is_some_and(|size| size > 0 && size <= limit)),
        "INVALID_MEDIA",
        "平台未返回可读取的消息附件。",
    )?;
    let mut data = Vec::new();
    res.body.take(limit + 1).read_to_end(&mut data)?;
    let size = data.len() as u64;
    require(
        size > 0
            && size <= limit
            && (part.size == 0 || size == part.size)
            && declared.flatten().is_none_or(|n| n == size),
        "INCOMPLETE",
        "消息附件长度与记录不符，未保存。",
    )?;
    let prefix = String::from_utf8_lossy(&data[..data.len().min(256)])
        .trim()
        .to_ascii_lowercase();
    require(
        ![
            "<!doctype",
            "<html",
            "<script",
            "<svg",
            "<?xml",
            "#! /",
            "#!/",
        ]
        .iter()
        .any(|s| prefix.starts_with(s))
            && !matches!(
                data.as_slice(),
                [0x4d, 0x5a, ..]
                    | [0x7f, 0x45, 0x4c, 0x46, ..]
                    | [0xcf, 0xfa, 0xed, 0xfe, ..]
                    | [0xfe, 0xed, 0xfa, 0xcf, ..]
            ),
        "INVALID_MEDIA",
        "附件包含网页或脚本，未保存。",
    )?;
    Ok(data)
}
impl Client<'_> {
    pub(crate) fn message_media(
        &self,
        chat_id: &str,
        message_id: &str,
        reference: &str,
        before: u64,
        image: bool,
    ) -> Result {
        require(
            reference.len() == 64
                && reference.bytes().all(|b| b.is_ascii_hexdigit())
                && is_id(message_id),
            "INVALID_INPUT",
            "请使用原会话返回的消息编号和附件引用。",
        )?;
        let hub = Hub::new(self)?;
        let list = hub.sessions(chat_id)?;
        let row = chat(&list.rows, chat_id)?;
        let history = hub.history(row, 100, before)?;
        let asset = history
            .messages
            .iter()
            .find(|m| m.data["id"] == message_id)
            .and_then(|m| m.assets.iter().find(|a| a.key == reference))
            .ok_or_else(|| err("STALE", "当前会话已找不到同一份附件，请重新读取。"))?;
        if image {
            require(
                asset.part.kind == 1,
                "BAD_MEDIA",
                "请使用图片消息的原始引用。",
            )?;
            let raw = bytes(&hub, &asset.part, 8 * MIB)?;
            return crate::polls::reencode_pixels(&raw);
        }
        let data = bytes(&hub, &asset.part, 32 * MIB)?;
        let standard = match asset.part.kind {
            1 if data.starts_with(b"\x89PNG\r\n\x1a\n") => "png",
            1 if data.starts_with(&[0xff, 0xd8, 0xff]) => "jpg",
            2 if data.get(4..8) == Some(b"ftyp") => "mp4",
            4 if data.starts_with(b"#!AMR") => "amr",
            4 if data.starts_with(b"RIFF") => "wav",
            4 if data.starts_with(b"ID3") => "mp3",
            _ => "bin",
        };
        let name = if storage::allowed_attachment(&asset.filename) {
            asset.filename.clone()
        } else {
            format!("消息附件-{message_id}.{standard}")
        };
        self.verify_generation()?;
        self.store_registered(&name, &data)
    }
}
