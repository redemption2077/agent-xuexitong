//! Only the authenticated local image endpoint can issue a short-lived reference.
//! No raw QR, image, hostname, invite, signature or device key leaves this module.
use super::*;
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

struct Pending {
    root: PathBuf,
    key: String,
    expires: Instant,
    value: String,
}
struct Cache {
    rows: Vec<Pending>,
    cleaning: bool,
}
static PENDING: Mutex<Cache> = Mutex::new(Cache {
    rows: Vec::new(),
    cleaning: false,
});
fn stale() -> Problem {
    err(
        "STALE_SCAN",
        "图片识别结果已过期、账号不符或已有新的扫码结果，请重新识别。",
    )
}

pub(super) fn resolve(core: &Core, handle: &str) -> Result<String> {
    let mut store = PENDING.lock().map_err(|_| stale())?;
    store.rows.retain(|p| p.expires > Instant::now());
    store
        .rows
        .iter()
        .find(|p| p.root == core.paths.root() && p.key == handle)
        .map(|p| p.value.clone())
        .ok_or_else(stale)
}

impl Core {
    pub(crate) fn clear_scan_cache(&self) {
        if let Ok(mut scans) = PENDING.lock() {
            scans.rows.retain(|p| p.root != self.paths.root());
        }
    }
    pub fn scan_image(&self, bytes: Vec<u8>) -> Result {
        let _guard = self.lock_account()?;
        let raw = crate::attendance::scan_capture(bytes)?;
        let route = parse(&raw)?;
        let mut data = route.summary();
        let root = self.paths.root().to_owned();
        let mut store = PENDING.lock().map_err(|_| stale())?;
        store
            .rows
            .retain(|p| p.root != root && p.expires > Instant::now());
        if matches!(
            route,
            Route::Checkin(..) | Route::Invitation(..) | Route::Course(..) | Route::Live(_)
        ) {
            require(store.rows.len() < 32, "LIMIT", "待核对的扫码结果过多。")?;
            if !store.cleaning {
                std::thread::Builder::new()
                    .name("axxt-scan".into())
                    .spawn(|| {
                        loop {
                            std::thread::sleep(Duration::from_secs(1));
                            let Ok(mut scans) = PENDING.lock() else {
                                return;
                            };
                            scans.rows.retain(|p| p.expires > Instant::now());
                            if scans.rows.is_empty() {
                                scans.cleaning = false;
                                return;
                            }
                        }
                    })?;
                store.cleaning = true;
            }
            let key = random_id()?;
            data["scan_ref"] = json!(key);
            data["valid_seconds"] = json!(120);
            store.rows.push(Pending {
                root,
                key,
                expires: Instant::now() + Duration::from_secs(120),
                value: raw,
            });
        }
        Ok(data)
    }
    pub(crate) fn captured_signin(
        &self,
        handle: &str,
        aid: &str,
        course: &crate::courses::Course,
        uid: &str,
    ) -> Result<String> {
        let raw = resolve(self, handle)?;
        require(
            matches!(parse(&raw)?,Route::Checkin(id,s) if id==aid &&
                s.uid.as_deref().is_none_or(|v|v==uid) &&
                s.course.as_ref().is_none_or(|v|v==&course.id) &&
                s.class.as_ref().is_none_or(|v|v==&course.class) &&
                s.cpi.as_ref().is_none_or(|v|v==&course.cpi)),
            "QR_MISMATCH",
            "请核对本次课堂二维码。",
        )?;
        Ok(raw)
    }
}
