//! Authenticated binary downloads. File IDs are resolved by the core, never as paths.
use crate::{ACCOUNT_HEADER, Account, fault, response};
use axum::{
    Router,
    body::Body,
    extract::Path,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use axxt_core::{Core, OfflineFile, Problem};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use std::io::{BufReader, Cursor};
use tokio::sync::Semaphore;
use tokio_util::io::ReaderStream;

pub(super) fn assets() -> Router {
    Router::new()
        .route(
            "/vendor/pdfjs/pdf.min.mjs",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_bytes!("../../../ui/vendor/pdfjs/pdf.min.mjs").as_slice(),
                )
            }),
        )
        .route(
            "/vendor/pdfjs/pdf.worker.min.mjs",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_bytes!("../../../ui/vendor/pdfjs/pdf.worker.min.mjs").as_slice(),
                )
            }),
        )
        .route(
            "/vendor/pdfjs/LICENSE",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    include_str!("../../../ui/vendor/pdfjs/LICENSE"),
                )
            }),
        )
}
fn io_error() -> Problem {
    Problem::new("IO_ERROR", "无法读取离线资料。")
}
// Decode only the two supported raster formats and send clean pixels to the WebView.
fn thumbnail(file: std::fs::File) -> axxt_core::Result<Vec<u8>> {
    let invalid = || Problem::new("NO_PREVIEW", "图片格式不符、尺寸太大或数据损坏。");
    let mut reader = image::ImageReader::new(BufReader::new(file)).with_guessed_format()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return Err(invalid());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|_| invalid())?;
    let bounded = if decoded.width() > 1800 || decoded.height() > 1800 {
        decoded.thumbnail(1800, 1800)
    } else {
        decoded
    };
    let mut out = Cursor::new(Vec::new());
    bounded
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|_| invalid())?;
    Ok(out.into_inner())
}
enum Payload {
    File(OfflineFile),
    Thumbnail(String, Vec<u8>),
}

async fn bytes(core: Core, id: String, headers: HeaderMap, preview: bool) -> Response {
    if !headers.contains_key(ACCOUNT_HEADER) {
        return fault("INVALID_INPUT", "需要明确指定文件所属账号。");
    }
    static IO: Semaphore = Semaphore::const_new(3);
    let Ok(permit) = IO.try_acquire() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let record = match tokio::task::spawn_blocking(move || -> axxt_core::Result<_> {
        let _permit = permit;
        let record = core.offline_export(&id, preview)?;
        if preview && !record.name.to_ascii_lowercase().ends_with(".pdf") {
            let image = thumbnail(record.file)?;
            return Ok(Payload::Thumbnail(record.sha256, image));
        }
        Ok(Payload::File(record))
    })
    .await
    {
        Ok(Ok(Payload::File(r))) => r,
        Ok(Ok(Payload::Thumbnail(hash, image))) => {
            return (
                [
                    (header::CONTENT_TYPE, "image/png"),
                    (
                        header::HeaderName::from_static("x-axxt-sha256"),
                        hash.as_str(),
                    ),
                ],
                image,
            )
                .into_response();
        }
        Ok(Err(e)) => return response(Err(e)),
        Err(_) => return response(Err(io_error())),
    };
    attachment(record)
}
pub(super) fn attachment(record: OfflineFile) -> Response {
    let mut disposition = String::from("attachment; filename=\"download.bin\"; filename*=UTF-8''");
    use std::fmt::Write;
    for b in record.name.bytes() {
        let _ = write!(&mut disposition, "%{b:02X}");
    }
    let stream = ReaderStream::with_capacity(tokio::fs::File::from_std(record.file), 64 * 1024);
    Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::CONTENT_LENGTH, record.bytes)
        .header("X-Axxt-File", B64.encode(record.name.as_bytes()))
        .header("X-Axxt-Sha256", record.sha256)
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| response(Err(io_error())))
}
pub(super) async fn export(
    Account(core): Account,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    bytes(core, id, headers, false).await
}
pub(super) async fn preview(
    Account(core): Account,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    bytes(core, id, headers, true).await
}
pub(super) async fn existing(Account(core): Account) -> Response {
    response(
        tokio::task::spawn_blocking(move || core.offline_existing())
            .await
            .unwrap_or_else(|_| Err(io_error())),
    )
}
pub(super) async fn adopt(
    Account(core): Account,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !headers.contains_key(ACCOUNT_HEADER) {
        return fault("INVALID_INPUT", "需要明确指定文件所属账号。");
    }
    response(
        tokio::task::spawn_blocking(move || core.offline_adopt(&id))
            .await
            .unwrap_or_else(|_| Err(io_error())),
    )
}
