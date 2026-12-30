//! Narrow, cookie-free IM transport. Only the fixed application and reviewed
//! query shapes are allowed. No redirect can take the token or the per-file key.
use super::*;
use serde_json::json;

const HISTORY_HOST: &str = "https://a3-vip6.easemob.com/cx-dev/cxstudy";
const GROUP_HOST: &str = "https://a1-vip6.easemob.com/cx-dev/cxstudy";

pub(crate) fn media_url(raw: &str) -> bool {
    [HISTORY_HOST, GROUP_HOST].iter().any(|base| {
        raw.strip_prefix(base)
            .and_then(|path| path.strip_prefix("/chatfiles/"))
            .is_some_and(|key| {
                !key.is_empty()
                    && key.len() <= 150
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
    })
}

pub(crate) enum Route<'a> {
    Mute,
    Channels {
        cursor: &'a str,
    },
    Groups {
        page: usize,
    },
    Members {
        group: &'a str,
        page: usize,
    },
    History {
        peer: &'a str,
        group: bool,
        limit: usize,
        before: u64,
    },
    Media {
        address: &'a str,
        secret: &'a str,
    },
}

fn sensitive(raw: &str) -> Result<header::HeaderValue> {
    require(
        !raw.is_empty()
            && raw.len() <= 8192
            && raw.bytes().all(|c| c.is_ascii_graphic() || c == b' '),
        "IM_AUTH",
        "消息服务授权无效。",
    )?;
    let mut h = header::HeaderValue::from_str(raw).map_err(|_| bad())?;
    h.set_sensitive(true);
    Ok(h)
}
fn peer_id(id: &str) -> Result<&str> {
    require(
        (1..=100).contains(&id.len())
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')),
        "CHAT_MISSING",
        "会话编号无效。",
    )?;
    Ok(id)
}

impl Http {
    pub(crate) fn im(&self, user: &str, token: &str, route: Route<'_>) -> Result<Stream> {
        let user = peer_id(user)?;
        let builder = match route {
            Route::Mute => self
                .client
                .get(format!(
                    "{HISTORY_HOST}/users/{user}/notification/mute/type"
                ))
                .query(&[("limit", "100")]),
            Route::Channels { cursor } => {
                require(
                    cursor.len() <= 1024 && !cursor.chars().any(char::is_control),
                    "IM_CURSOR",
                    "会话列表游标无效。",
                )?;
                self.client
                    .get(format!("{HISTORY_HOST}/sdk/user/{user}/user_channels/list"))
                    .query(&[
                        ("limit", "50"),
                        ("cursor", cursor),
                        ("need_mark", "true"),
                        ("needEmptySession", "true"),
                    ])
            }
            Route::Groups { page } => self
                .client
                .get(format!("{GROUP_HOST}/users/{user}/joined_chatgroups"))
                .query(&[
                    ("detail", "true"),
                    ("version", "v3"),
                    ("pagenum", &page.to_string()),
                    ("pagesize", "200"),
                ]),
            Route::Members { group, page } => {
                let group = peer_id(group)?;
                self.client
                    .get(format!("{HISTORY_HOST}/chatgroups/{group}/users"))
                    .query(&[
                        ("version", "v3"),
                        ("pagenum", &page.to_string()),
                        ("pagesize", "50"),
                    ])
            }
            Route::History {
                peer,
                group,
                limit,
                before,
            } => {
                let peer = peer_id(peer)?;
                require(
                    (1..=100).contains(&limit)
                        && (before == 0
                            || (1_000_000_000_000..=9_999_999_999_999).contains(&before)),
                    "INVALID_INPUT",
                    "消息条数或起始时间无效。",
                )?;
                let queue = if group {
                    format!("{peer}@conference.easemob.com")
                } else {
                    format!("{peer}@easemob.com")
                };
                // The latest-page and explicit time-window forms are distinct.
                let body = if before == 0 {
                    json!({"queue":queue,"start":-1,"end":-1,"pull_number":limit,"is_positive":false,
                        "msgType":"","startTime":null,"endTime":null,"userId":null})
                } else {
                    json!({"queue":queue,"start":before.saturating_sub(30*86_400_000),"end":before-1,
                        "pull_number":limit,"is_positive":false})
                };
                self.client
                    .post(format!("{HISTORY_HOST}/users/{user}/messageroaming"))
                    .json(&body)
            }
            Route::Media { address, secret } => {
                require(
                    media_url(address),
                    "BAD_MEDIA",
                    "附件地址与消息服务不匹配。",
                )?;
                let request = self.client.get(address).timeout(Duration::from_secs(75));
                if secret.is_empty() {
                    request
                } else {
                    request.header("share-secret", sensitive(secret)?)
                }
            }
        };
        require(
            !token.is_empty() && !token.chars().any(char::is_whitespace),
            "IM_AUTH",
            "消息服务凭据无效。",
        )?;
        let request = builder
            .header(
                header::AUTHORIZATION,
                sensitive(&format!("Bearer {token}"))?,
            )
            .header(header::ORIGIN, "https://fe.chaoxing.com")
            .header(header::REFERER, "https://fe.chaoxing.com/")
            .header(header::ACCEPT_ENCODING, "identity")
            .build()?;
        require(
            !request.headers().contains_key(header::COOKIE),
            "IM_AUTH",
            "消息服务禁止携带网页登录信息。",
        )?;
        let stream = if let Some(wire) = &self.fixture {
            wire.exchange(request)?
        } else {
            let res = self.client.execute(request)?;
            Stream {
                status: res.status().as_u16(),
                headers: res.headers().clone(),
                body: Box::new(res),
            }
        };
        match stream.status {
            200 => Ok(stream),
            401 => Err(err(
                "IM_AUTH",
                "消息服务授权已失效，请先回到官方客户端核对会话。",
            )),
            202 | 403 | 429 => Err(blocked()),
            _ => Err(err(
                "IM_UNAVAILABLE",
                "消息服务没有返回所需内容，未跟随跳转或自动重发。",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn im_attachment_origins_do_not_expand_general_network_access() {
        let good = format!("{GROUP_HOST}/chatfiles/a9-b1");
        assert!(media_url(&good));
        assert!(safe(&good, true).is_err());
        for bad in [
            good.replace("https:", "http:"),
            good.replace(".com/", ".com.evil.invalid/"),
            format!("{good}/more"),
            format!("{good}?key=1"),
            format!("{good}#x"),
            good.replace("/chatfiles/", "/users/"),
            good.replace("cxstudy", "other"),
            good.replace("a9-b1", "%2e%2e"),
            good.replace("a9-b1", ".."),
        ] {
            assert!(!media_url(&bad));
        }
    }
}
