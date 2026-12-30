//! Provide one fix only for a requested activity. Device positions are not written into the
//! pairing database, returned on MCP, or copied into the action log. The transport handle
//! expires with the measurement. Restarting the publishing app loses the pending fix.
use super::*;
use crate::{
    auth::Client,
    catalog::RequestLocation,
    places::{Point, Source},
};

fn stale() -> Problem {
    err(
        "STALE_POSITION",
        "位置请求已失效、已使用、已撤销或与当前签到不匹配。",
    )
}

#[derive(Serialize, Deserialize)]
pub(super) struct Handle {
    key: String,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    socket: std::path::PathBuf,
}
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod desktop {
    use super::*;
    use std::{
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        thread,
        time::{Duration, Instant},
    };
    impl Handle {
        pub(super) fn publish(core: &Core, fix: Point, expires: i64) -> Result<Self> {
            // A CLI, the GUI and the Agent may be three separate processes for the same user.
            let key = random_id()?;
            let secret = key.clone();
            let cache = tempfile::Builder::new()
                .prefix(".geo-")
                .permissions(std::fs::Permissions::from_mode(0o700))
                .tempdir_in(if core.paths.root().as_os_str().len() < 78 {
                    core.paths.root().to_owned()
                } else {
                    std::env::temp_dir()
                })?;
            let socket = cache.path().join("one");
            let listener = UnixListener::bind(&socket).map_err(|_| stale())?;
            listener.set_nonblocking(true)?;
            let until = Instant::now()
                + Duration::from_secs(expires.saturating_sub(now()).clamp(1, 90) as u64);
            thread::Builder::new()
                .name("axxt-location".into())
                .spawn(move || {
                    let _dir = cache;
                    while Instant::now() < until && now() < expires {
                        match listener.accept() {
                            Ok((mut pipe, _)) => {
                                // Accepted sockets inherit O_NONBLOCK on macOS.
                                if pipe.set_nonblocking(false).is_err()
                                    || pipe
                                        .set_read_timeout(Some(Duration::from_millis(500)))
                                        .is_err()
                                {
                                    continue;
                                }
                                let mut k = [0u8; 32];
                                if pipe.read_exact(&mut k).is_err()
                                    || !bool::from(k.as_slice().ct_eq(secret.as_bytes()))
                                {
                                    continue;
                                }
                                if now() < expires
                                    && let Ok(data) = serde_json::to_vec(&fix)
                                {
                                    let _ = pipe.write_all(&data);
                                }
                                return;
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(40))
                            }
                            Err(_) => return,
                        }
                    }
                })?;
            Ok(Handle { key, socket })
        }
        pub(super) fn take(self) -> Result<Point> {
            let mut pipe = UnixStream::connect(self.socket).map_err(|_| stale())?;
            pipe.set_read_timeout(Some(Duration::from_secs(2)))?;
            pipe.write_all(self.key.as_bytes())?;
            let mut buf = vec![];
            pipe.take(4096).read_to_end(&mut buf)?;
            serde_json::from_slice(&buf).map_err(|_| stale())
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod embedded {
    use super::*;
    use std::{collections::BTreeMap, sync::Mutex};
    static ONCE: Mutex<BTreeMap<String, Point>> = Mutex::new(BTreeMap::new());
    impl Handle {
        pub(super) fn publish(_core: &Core, fix: Point, expires: i64) -> Result<Self> {
            let key = random_id()?;
            let secret = key.clone();
            ONCE.lock().map_err(|_| stale())?.insert(key.clone(), fix);
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(
                    expires.saturating_sub(now()).clamp(1, 90) as u64,
                ));
                if let Ok(mut entries) = ONCE.lock() {
                    entries.remove(&secret);
                }
            });
            Ok(Self { key })
        }
        pub(super) fn take(self) -> Result<Point> {
            ONCE.lock()
                .map_err(|_| stale())?
                .remove(&self.key)
                .ok_or_else(stale)
        }
    }
}
impl Client<'_> {
    fn location_key(&self, info: &Value) -> Result<String> {
        fingerprint(&(&self.scope, info))
    }
    pub(crate) fn request_location(&self, q: RequestLocation) -> Result {
        let c = self.course(&q.course)?;
        let info = self.checkin(&c, &q.activity_id)?;
        require(
            info["location_required"] == true && info["can_prepare"] == true,
            "NO_LOCATION",
            "当前活动不接收单独位置，或已关闭。",
        )?;
        let reason = format!(
            "{} · {} [{}] · 仅供本次{}",
            c.name,
            string(&info["title"]),
            q.activity_id,
            string(&info["action"])
        );
        validate_line(&reason, 440)?;
        let binding = self.location_key(&info)?;
        self.app.links(true, |d| {
            require(
                q.device_id.is_empty() || d.devices.iter().any(|dev| dev.id == q.device_id),
                "NOT_FOUND",
                "未找到配对设备。",
            )?;
            require(
                d.queue.len() < 256
                    && d.queue
                        .iter()
                        .filter(|p| {
                            p.kind == "location"
                                && p.expires > now()
                                && matches!(p.state.as_str(), "waiting" | "received")
                        })
                        .count()
                        < 8,
                "LIMIT",
                "等待定位的请求过多，请先处理已有请求。",
            )?;
            let req = Transfer {
                request_id: random_id()?,
                device_id: q.device_id,
                kind: "location".into(),
                reason,
                state: "waiting".into(),
                expires: now() + 180,
                file: None,
                binding,
                handle: None,
            };
            let output = req.summary();
            d.queue.push(req);
            Ok(output)
        })
    }
    pub(crate) fn location_ready(&self, info: &Value, id: &str) -> Result<(i64, String)> {
        let key = self.location_key(info)?;
        self.app.links(false, |d| {
            let r = d
                .queue
                .iter()
                .find(|t| {
                    t.request_id == id
                        && t.kind == "location"
                        && t.binding == key
                        && t.state == "received"
                        && t.handle.is_some()
                        && t.expires > now()
                })
                .ok_or_else(stale)?;
            let label = if r.device_id.is_empty() {
                "本机一次定位".to_owned()
            } else {
                let dev = d
                    .devices
                    .iter()
                    .find(|device| device.id == r.device_id)
                    .ok_or_else(stale)?;
                format!("配对设备 · {}", dev.name)
            };
            Ok((r.expires, label))
        })
    }
    pub(crate) fn take_location(&self, info: &Value, id: &str) -> Result<Point> {
        let key = self.location_key(info)?;
        let grant = self.app.links(true, |d| {
            let r = d
                .queue
                .iter_mut()
                .find(|t| {
                    t.request_id == id
                        && t.kind == "location"
                        && t.binding == key
                        && t.state == "received"
                        && t.expires > now()
                })
                .ok_or_else(stale)?;
            if !r.device_id.is_empty() && !d.devices.iter().any(|p| p.id == r.device_id) {
                return Err(stale());
            }
            r.state = "used".into();
            r.handle.take().ok_or_else(stale)
        })?;
        let fix = grant.take()?;
        fix.check()?;
        Ok(fix)
    }
}
impl Core {
    /// The bearer-authenticated device JSON arrives only from a pending, requested device.
    /// Only the authenticated operator route can answer a host-local request (token=None).
    pub fn fulfill_location(&self, token: Option<&str>, id: &str, input: &[u8]) -> Result {
        require(input.len() <= 2048, "BAD_POSITION", "定位数据过长。")?;
        let fix = serde_json::from_slice::<Point>(input).map_err(|_| bad())?;
        require(
            fix.source == Source::Device,
            "BAD_POSITION",
            "此请求只接受本次设备定位。",
        )?;
        fix.check()?;
        self.update_links(|profile, d| {
            let device = if let Some(t) = token {
                d.device(t)?.id.clone()
            } else {
                String::new()
            };
            let r = d
                .queue
                .iter_mut()
                .find(|t| {
                    t.device_id == device
                        && t.request_id == id
                        && t.kind == "location"
                        && t.expires > now()
                        && t.state == "waiting"
                })
                .ok_or_else(denied)?;
            let expires = fix.deadline().min(now() + 90);
            require(expires > now(), "STALE_POSITION", "请重新定位。")?;
            r.handle = Some(Handle::publish(profile, fix, expires)?);
            r.expires = expires;
            r.state = "received".into();
            Ok(r.summary())
        })
    }
}
