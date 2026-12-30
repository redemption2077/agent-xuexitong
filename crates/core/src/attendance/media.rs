//! Photo and QR bytes must come from a single explicitly staged image. Preview never uploads.
use super::*;
use crate::storage::{self, MIB};
use reqwest::blocking::multipart;
use std::io::Cursor;
use std::sync::Mutex;

// Serialize image decoding to bound memory use across the local UI and MCP.
static SCAN: Mutex<()> = Mutex::new(());
fn busy() -> Problem {
    err("BUSY", "正在处理另一张二维码，请稍后再试。")
}
pub(crate) fn scan_staged(core: &crate::Core, file: &str) -> Result<String> {
    let _guard = SCAN.try_lock().map_err(|_| busy())?;
    require(
        storage::allowed_attachment(file),
        "BAD_FILE",
        "请选择待交目录中的二维码图片。",
    )?;
    let bytes = storage::read_private(&core.paths.inbox()?.join(file), 12 * MIB)?;
    Image::load(file, bytes)?.decode_code()
}
pub(crate) fn scan_capture(bytes: Vec<u8>) -> Result<String> {
    let _guard = SCAN.try_lock().map_err(|_| busy())?;
    require(
        bytes.len() <= 12 * MIB as usize,
        "BAD_FILE",
        "请使用不超过 12 MiB 的图片。",
    )?;
    let name = if bytes.starts_with(b"\x89PNG") {
        "scan.png"
    } else {
        "scan.jpg"
    };
    Image::load(name, bytes)?.decode_code()
}

pub(super) struct Image {
    bytes: Vec<u8>,
    name: String,
    format: image::ImageFormat,
    decoded: image::DynamicImage,
}
impl Image {
    pub(super) fn staged(c: &Client<'_>, file: &str) -> Result<Self> {
        require(
            storage::allowed_attachment(file),
            "BAD_FILE",
            "请用待交目录中的照片。",
        )?;
        let bytes = storage::read_private(&c.app.paths.inbox()?.join(file), 12 * MIB)?;
        Self::load(file, bytes)
    }
    fn load(name: &str, bytes: Vec<u8>) -> Result<Self> {
        let ext = name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut reader = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
        let format = match (reader.format(), ext.as_str()) {
            (Some(f @ image::ImageFormat::Png), "png")
            | (Some(f @ image::ImageFormat::Jpeg), "jpg" | "jpeg") => f,
            _ => {
                return Err(err(
                    "BAD_FILE",
                    "请使用内容与扩展名一致的 PNG 或 JPEG 图像。",
                ));
            }
        };
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        let decoded = reader
            .decode()
            .map_err(|_| err("BAD_FILE", "照片损坏、尺寸过大或无法解码。"))?;
        Ok(Self {
            bytes,
            name: name.into(),
            format,
            decoded,
        })
    }
    pub(super) fn info(&self) -> Value {
        json!({"name":self.name,"width":self.decoded.width(),"height":self.decoded.height(),
            "sha256":digest(&self.bytes),"bytes":self.bytes.len()})
    }
    pub(super) fn scan(&self, aid: &str) -> Result<String> {
        qr_input(&self.decode_code()?, aid)
    }
    fn decode_code(&self) -> Result<String> {
        let img = if self.decoded.width().max(self.decoded.height()) > 2400 {
            self.decoded.thumbnail(2400, 2400).into_luma8()
        } else {
            self.decoded.to_luma8()
        };
        let mut source = rqrr::PreparedImage::prepare(img);
        let mut grids = source.detect_grids();
        require(
            grids.len() == 1,
            "QR_MISMATCH",
            "照片需包含一个清晰、完整的二维码。",
        )?;
        let (_, raw) = grids
            .pop()
            .ok_or_else(bad)?
            .decode()
            .map_err(|_| err("QR_MISMATCH", "未识别二维码。"))?;
        Ok(raw)
    }
    pub(super) fn upload(
        self,
        c: &Client<'_>,
        ready: impl FnOnce() -> Result<()>,
    ) -> Result<String> {
        let auth = c
            .http
            .get("https://pan-yz.chaoxing.com/api/token/uservalid")
            .single()
            .json()?;
        require(
            auth.get("result").is_none_or(truth)
                && auth.get("success").is_none_or(truth)
                && (auth["puid"].is_null() || string(&auth["puid"]) == c.who.uid),
            "UPLOAD_FAILED",
            "云盘未确认本人上传权限，未上传照片。",
        )?;
        let token = auth["_token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 4096)
            .ok_or_else(|| err("UPLOAD_FAILED", "无法核对云盘上传权限。"))?;
        let part = multipart::Part::bytes(self.bytes)
            .file_name(self.name)
            .mime_str(self.format.to_mime_type())
            .map_err(|_| bad())?;
        let form = multipart::Form::new()
            .text("puid", c.who.uid.clone())
            .part("file", part);
        // The permission lookup can outlast the activity or the location grant.
        ready()?;
        c.begin_write()?;
        let result = c
            .http
            .post("https://pan-yz.chaoxing.com/upload")
            .query(&[("_from", "mobilelearn"), ("_token", token)])
            .multipart(form)
            .single()
            .send()?;
        require(result.status == 200, "UPLOAD_FAILED", "未能核实照片上传。")?;
        let data = result.json()?;
        let object = first(&data, &["objectId", "objectid"]);
        require(
            data.get("result").is_none_or(truth)
                && data.get("success").is_none_or(truth)
                && (data["puid"].is_null() || string(&data["puid"]) == c.who.uid)
                && ["objectId", "objectid"]
                    .iter()
                    .all(|k| data[*k].is_null() || string(&data[*k]) == object)
                && valid_object(&object),
            "UPLOAD_FAILED",
            "云盘未确认照片，签到尚未发出。",
        )?;
        Ok(object)
    }
}
pub(super) fn valid_object(s: &str) -> bool {
    (1..=256).contains(&s.len())
        && s.bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"_-.".contains(&v))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_bytes() {
        assert!(Image::load("pic.png", b"hello".to_vec()).is_err());
        assert!(Image::load("bad.jpg", b"\xff\xd8\xff".to_vec()).is_err());
    }
}
