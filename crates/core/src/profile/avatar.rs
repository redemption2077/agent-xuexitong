//! A profile image is always fetched for the identity just checked by the host.
//! Keep source bytes, path, upstream URL, cookies and metadata outside the tool response.
use super::*;
use crate::{
    net::{AGENT, Http},
    storage::{self, MIB},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};
use reqwest::blocking::multipart::{Form, Part};
use std::io::{Cursor, Read};

const MAX_SOURCE: u64 = 8 * MIB;

pub(super) struct Portrait {
    image: DynamicImage,
    payload: Vec<u8>,
    pub original: String,
}

fn invalid() -> Problem {
    err(
        "AVATAR_UNAVAILABLE",
        "无法核对本人头像，请在官方账号管理页查看。",
    )
}
fn png(image: &DynamicImage) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| invalid())?;
    Ok(out.into_inner())
}
fn decode(source: &[u8], ext: Option<&str>) -> Result<Portrait> {
    let mut reader = ImageReader::new(Cursor::new(source)).with_guessed_format()?;
    let matching = matches!(
        (reader.format(), ext),
        (Some(ImageFormat::Jpeg), None | Some("jpg" | "jpeg"))
            | (Some(ImageFormat::Png), None | Some("png"))
    );
    require(
        matching,
        "BAD_FILE",
        "仅支持内容与文件类型一致的 JPEG、PNG 图片。",
    )?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    limits.max_alloc = Some(64 * MIB);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| invalid())?;
    require(
        decoder.total_bytes() <= 48 * MIB,
        "TOO_LARGE",
        "图片像素过多，请先缩小。",
    )?;
    let orientation = decoder.orientation().map_err(|_| invalid())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| invalid())?;
    image.apply_orientation(orientation);
    let (w, h) = (image.width(), image.height());
    let edge = w.min(h);
    require(edge > 0, "BAD_FILE", "没有可识别的头像像素。")?;
    if ext.is_some() {
        require(edge >= 32, "BAD_FILE", "头像短边至少需要 32 像素。")?;
        image = image.crop_imm((w - edge) / 2, (h - edge) / 2, edge, edge);
    }
    if image.width().max(image.height()) > 512 {
        image = image.thumbnail(512, 512);
    }
    // Start from a plain pixel buffer, with no EXIF, color profiles or text chunks.
    image = DynamicImage::ImageRgba8(image.into_rgba8());
    let payload = png(&image)?;
    Ok(Portrait {
        image,
        payload,
        original: digest(source),
    })
}
impl Portrait {
    pub fn fingerprint(&self) -> String {
        digest(&self.payload)
    }
    pub fn sample(&self) -> Result {
        let thumb = self.image.thumbnail(72, 72);
        Ok(
            json!({"width":self.image.width(),"height":self.image.height(),"mime":"image/png",
            "preview_png":STANDARD.encode(png(&thumb)?),"sha256":self.fingerprint(),"bytes":self.payload.len()}),
        )
    }
    pub fn form(self, service_id: &str) -> Result<Form> {
        let part = Part::bytes(self.payload)
            .file_name("avatar.png")
            .mime_str("image/png")?;
        Ok(Form::new()
            .part("file", part)
            .text("uid", service_id.to_owned()))
    }
    pub fn record(&self) -> Value {
        json!({"mime":"image/png","width":self.image.width(),"height":self.image.height(),"base64":STANDARD.encode(&self.payload)})
    }
}
impl Client<'_> {
    pub(super) fn staged_portrait(&self, file: &str) -> Result<Portrait> {
        require(
            storage::allowed_attachment(file) && file == clean(file, 160),
            "BAD_FILE",
            "请选择本账号待交目录中的 JPEG 或 PNG 图片。",
        )?;
        let ext = file
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let bytes = storage::read_private(&self.app.paths.inbox()?.join(file), MAX_SOURCE)?;
        decode(&bytes, Some(&ext))
    }
    pub(super) fn current_portrait(&self) -> Result<Portrait> {
        let uid = id(&self.who.uid)?;
        let http = Http::new(&[], AGENT, self.app.wire()?)?;
        let url = format!("https://photo.chaoxing.com/p/{uid}_100");
        let stream = http.get(&url).single().download()?;
        require(
            stream.status == 200,
            "AVATAR_UNAVAILABLE",
            "平台未公开返回当前账号头像，未跟随重定向。",
        )?;
        let mut image = Vec::new();
        stream.body.take(MAX_SOURCE + 1).read_to_end(&mut image)?;
        require(
            (image.len() as u64) <= MAX_SOURCE,
            "TOO_LARGE",
            "头像文件过大。",
        )?;
        decode(&image, None)
    }
    pub(crate) fn profile_avatar(&self) -> Result {
        Ok(self.current_portrait()?.record())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staged_avatar_crops_only_verified_pixel_content() {
        let mut source = png(&DynamicImage::new_rgb8(100, 72)).unwrap();
        source.extend_from_slice(b"metadata-to-strip");
        let photo = decode(&source, Some("png")).unwrap();
        assert_eq!(photo.image.width(), 72);
        assert_eq!(photo.image.height(), 72);
        assert!(!photo.payload.windows(17).any(|w| w == b"metadata-to-strip"));
        assert!(decode(&source, Some("jpg")).is_err());
        assert!(decode(b"<svg onload='secret()'></svg>", None).is_err());
        assert!(decode(&png(&DynamicImage::new_rgb8(20, 20)).unwrap(), Some("png")).is_err());
    }
}
