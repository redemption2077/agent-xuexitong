//! Question images are read only from this screen. Uploads use the official page's
//! single visible image input and an immutable preview of a user-staged file.
use super::*;
use crate::storage::{self, MIB};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageDecoder as _, ImageFormat, ImageReader};
use std::io::Cursor;
pub(super) const PHOTO_LIMIT: usize = 5 * MIB as usize;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Asset {
    pub slot: String,
    pub name: String,
    #[serde(rename = "_source")]
    pub source: String,
}
impl Asset {
    pub fn key(&self, question: &str, index: usize) -> Result<String> {
        Ok(fingerprint(&(question, index, self))?[..24].to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Photo {
    pub question_id: String,
    pub name: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub resized: bool,
    pub bytes: usize,
    pub sha256: String,
    original: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encoded: String,
}
impl Photo {
    fn read(c: &Client<'_>, question_id: &str, name: &str) -> Result<(Self, Vec<u8>)> {
        require(
            storage::allowed_attachment(name) && clean(name, 160) == name,
            "BAD_FILE",
            "请选择待交文件中的本人 PNG 或 JPEG 图片。",
        )?;
        let source = storage::read_private(&c.app.paths.inbox()?.join(name), 12 * MIB)?;
        let mut reader = ImageReader::new(Cursor::new(&source)).with_guessed_format()?;
        let extension = name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let (fmt, mime) = match (reader.format(), extension.as_str()) {
            (Some(ImageFormat::Png), "png") => (ImageFormat::Png, "image/png"),
            (Some(ImageFormat::Jpeg), "jpg" | "jpeg") => (ImageFormat::Jpeg, "image/jpeg"),
            _ => return Err(err("BAD_FILE", "图片内容须与 PNG 或 JPEG 扩展名一致。")),
        };
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * MIB);
        reader.limits(limits);
        let invalid = |_| err("BAD_FILE", "图片格式或尺寸异常。");
        let mut decoder = reader.into_decoder().map_err(invalid)?;
        require(
            decoder.total_bytes() <= 64 * MIB,
            "TOO_LARGE",
            "照片像素过多，请缩小后重试。",
        )?;
        let orientation = decoder.orientation().map_err(invalid)?;
        let mut original = image::DynamicImage::from_decoder(decoder).map_err(invalid)?;
        original.apply_orientation(orientation);
        let original_edge = original.width().max(original.height());
        let mut edge = original_edge.min(4096);
        let (bytes, width, height) = loop {
            // Resize from the oriented source, not from a previously downsized JPEG.
            let resized;
            let img = if original_edge > edge {
                resized = original.resize(edge, edge, image::imageops::FilterType::Lanczos3);
                &resized
            } else {
                &original
            };
            let mut out = Cursor::new(Vec::new());
            if fmt == ImageFormat::Jpeg {
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92)
                    .encode_image(img)
                    .map_err(invalid)?;
            } else {
                img.write_to(&mut out, fmt).map_err(invalid)?;
            }
            if out.get_ref().len() <= PHOTO_LIMIT || edge <= 1024 {
                break (out.into_inner(), img.width(), img.height());
            }
            edge = (edge * 4 / 5).max(1024);
        };
        require(
            bytes.len() <= PHOTO_LIMIT,
            "TOO_LARGE",
            "图像去除元数据并重新编码后超过 5 MiB。请缩小后再选，或在官方窗口上传。",
        )?;
        let photo = Self {
            question_id: question_id.into(),
            name: name.into(),
            mime: mime.into(),
            width,
            height,
            resized: original_edge > edge,
            bytes: bytes.len(),
            sha256: digest(&bytes),
            original: digest(&source),
            encoded: String::new(),
        };
        Ok((photo, bytes))
    }
    pub fn attach(&mut self, c: &Client<'_>) -> Result<()> {
        let (current, data) = Self::read(c, &self.question_id, &self.name)?;
        require(*self == current, "STALE", "待交图片已经变化，请重新预览。")?;
        self.encoded = STANDARD.encode(data);
        Ok(())
    }
}
impl Client<'_> {
    pub(crate) fn prepare_exam_image(
        &self,
        window: &str,
        revision: &str,
        question: &str,
        file: &str,
    ) -> Result {
        let (photo, _) = Photo::read(self, question, file)?;
        self.prepare_exam(window, revision, Operation::Image(photo))
    }
    pub(crate) fn exam_image(&self, window: &str, revision: &str, key: &str) -> Result {
        let state = self.exam_view(window)?;
        require(
            !window.is_empty() && state.revision(&self.scope)? == revision,
            "STALE",
            "题目页面已经发生变化，请重新读取。",
        )?;
        require(
            matches!(state.page.phase, Phase::Answering | Phase::Submitted),
            "OFFICIAL_REQUIRED",
            "此阶段没有可查看的题图。",
        )?;
        for q in state.page.all_items() {
            for (index, img) in q.images.iter().enumerate() {
                if img.key(&q.id, index)? == key {
                    if self.app.is_demo() && img.source == "demo:exam-colors" {
                        return demo::swatches();
                    }
                    return crate::polls::reencode_image(&self.http, &img.source);
                }
            }
        }
        Err(err("NO_IMAGE", "此题图不在本次页面中。"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Core,
        exam::{
            controller::{Call, Engine, ExamTab},
            paper::Page,
        },
    };
    use image::{ImageEncoder as _, Rgb, RgbImage};

    #[test]
    fn jpeg_applies_camera_orientation_before_stripping_exif() {
        let c = Core::demo().unwrap();
        let client = Client::connect(&c, false).unwrap();
        let src = RgbImage::from_fn(96, 32, |x, _| {
            if x < 48 {
                Rgb([0u8, 0, 0])
            } else {
                Rgb([255, 255, 255])
            }
        });
        let mut bytes = vec![];
        let mut jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95);
        // TIFF orientation 6 (90 degrees clockwise); no personal metadata.
        jpeg.set_exif_metadata(vec![
            73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
        ])
        .unwrap();
        jpeg.encode_image(&src).unwrap();
        storage::store(
            &c.paths.inbox().unwrap(),
            "portrait.jpg",
            Cursor::new(bytes),
            MIB,
            None,
        )
        .unwrap();
        let (photo, encoded) = Photo::read(&client, "1", "portrait.jpg").unwrap();
        assert_eq!((photo.width, photo.height), (32, 96));
        assert!(!photo.resized);
        let result = image::load_from_memory(&encoded).unwrap().to_luma8();
        assert!(result.get_pixel(16, 10)[0] < 15 && result.get_pixel(16, 81)[0] > 240);
        assert!(!encoded.windows(4).any(|w| w == b"Exif"));
    }

    struct Fixture {
        page: Page,
        buffered: Vec<u8>,
        count: usize,
        reject: bool,
    }
    impl Engine for Fixture {
        fn run_page(&mut self, input: Value) -> Result {
            assert!(input.to_string().len() <= 410_000);
            match input["op"].as_str() {
                Some("inspect") => Ok(json!({"page":self.page,"identity":"local"})),
                Some("image_part") => {
                    assert!(input["input"].get("encoded").is_none());
                    assert_eq!(input["offset"], self.buffered.len());
                    if self.reject && !self.buffered.is_empty() {
                        return Ok(json!({"result":"stale"}));
                    }
                    let data = STANDARD.decode(input["content"].as_str().unwrap()).unwrap();
                    assert!(data.len() <= storage::BRIDGE_BLOCK);
                    self.buffered.extend(data);
                    Ok(json!({"result":"staged"}))
                }
                Some("perform") => {
                    let meta = &input["operation"]["input"];
                    assert!(meta.get("encoded").is_none());
                    assert_eq!(meta["sha256"], digest(&self.buffered));
                    assert_eq!(meta["bytes"], self.buffered.len());
                    self.count += 1;
                    self.page.questions[0].answer_media = true;
                    self.page.questions[0].upload.clear();
                    Ok(json!({"result":"image_selected"}))
                }
                _ => panic!("unexpected operation"),
            }
        }
    }
    #[test]
    fn photo_over_one_mib_preserves_dimensions_and_stages_once_before_change() {
        let c = Core::demo().unwrap();
        let client = Client::connect(&c, false).unwrap();
        let mut src = RgbImage::new(1024, 512);
        getrandom::fill(&mut src).unwrap();
        let mut out = Cursor::new(vec![]);
        src.write_to(&mut out, ImageFormat::Png).unwrap();
        storage::store(
            &c.paths.inbox().unwrap(),
            "scan.png",
            out.into_inner().as_slice(),
            3 * MIB,
            None,
        )
        .unwrap();
        let (mut photo, bytes) = Photo::read(&client, "5", "scan.png").unwrap();
        assert!(photo.bytes > MIB as usize && photo.bytes <= PHOTO_LIMIT);
        assert_eq!((photo.width, photo.height), (1024, 512));
        assert!(!photo.resized);
        photo.attach(&client).unwrap();
        for reject in [false, true] {
            let page: Page = serde_json::from_value(json!({"phase":"answering","total":1,
                "questions":[{"id":"5","kind":"text","stem":"作答","upload":["image/png"]}]}))
            .unwrap();
            let mut tab = ExamTab {
                browser: Fixture {
                    page,
                    buffered: vec![],
                    count: 0,
                    reject,
                },
                name: "合成练习".into(),
                id: random_id().unwrap(),
                key: digest("local"),
                owner: "101".into(),
                target: Value::Null,
                bound: None,
                review_only: false,
            };
            let revision = tab.inspect().unwrap().revision("local").unwrap();
            let result = tab
                .handle(
                    "local",
                    Call::Change {
                        revision,
                        operation: Operation::Image(photo.clone()),
                    },
                )
                .unwrap();
            if reject {
                assert_eq!(result["state"], "stale");
                assert_eq!(tab.browser.count, 0);
            } else {
                assert_eq!(result["state"], "accepted");
                assert_eq!(result["verified"], false);
                assert_eq!(tab.browser.count, 1);
                assert_eq!(tab.browser.buffered, bytes);
            }
        }
    }
}
