//! Public catalogue reads are anonymous, with no redirects and no account jar.
use super::*;

const MAX: u64 = 5 * MIB;
fn course_route(url: &Url, fields: &[&str]) -> bool {
    let mut names = std::collections::BTreeSet::new();
    url.query_pairs().all(|(key, value)| {
        fields.contains(&key.as_ref())
            && names.insert(key.to_string())
            && match key.as_ref() {
                "keyword" | "key" | "searchword" => {
                    value.chars().count() <= 64
                        && !value.chars().any(char::is_control)
                        && !value.contains("://")
                        && clean(&value, 64) == value
                }
                "page" | "curPage" => value.parse::<u16>().is_ok_and(|n| (1..=5000).contains(&n)),
                "pageSize" | "pagesize" => value == "12",
                "searchLang" => value == "zh-CN",
                "coursetype" => matches!(&*value, "0" | "1" | "2" | "3"),
                "enc" => {
                    !value.is_empty()
                        && value.len() <= 128
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                }
                "detailShell" => value == "1",
                "cateId" if value.is_empty() => true,
                _ => is_id(&value),
            }
    })
}

fn allowed(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| invalid_url())?;
    let host = url.host_str().ok_or_else(invalid_url)?;
    if raw.len() > 8192
        || !raw.starts_with(&format!("https://{host}/"))
        || raw.contains(['\\', '\0'])
        || raw.chars().any(|v| v.is_control() || v.is_whitespace())
        || url.scheme() != "https"
        || url.port().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid_url());
    }
    static BOOK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^/ebook/(?:detail|read)_[0-9a-f]{41}\.html$").unwrap());
    static PLAY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^sid=[0-9]{10}&d=[a-f0-9]{32}$").unwrap());
    let path = url.path();
    let valid = match host {
        "book.chaoxing.com" => {
            url.query().is_none()
                && (path == "/"
                    || BOOK.is_match(path)
                    || (path.starts_with("/search/") && path.ends_with(".html")))
        }
        "www.xueyinonline.com" => match path {
            "/searchapi/sarchresult" | "/searchapi/sarchinput" => {
                course_route(&url, &["searchword", "searchLang", "page"])
            }
            "/mooc/categorycourselist" => {
                course_route(&url, &["categoryid", "coursetype", "page", "pagesize"])
            }
            "/frontend/englishsearch" => course_route(&url, &["key", "page", "pageSize"]),
            "/detail/introduce" | "/detail/knowledge-catalog" => course_route(
                &url,
                &[
                    "courseId",
                    "orgCourseId",
                    "jinkeType",
                    "enc",
                    "detailShell",
                    "t",
                ],
            ),
            _ => {
                url.query().is_none()
                    && (path == "/mooc/courselist"
                        || path.strip_prefix("/detail/").is_some_and(is_id))
            }
        },
        "xxk.chaoxing.com" => match path {
            "/api/front/course/getCourses" => course_route(&url, &["cateId"]),
            "/api/front/course/getCoursesByCla" => {
                course_route(&url, &["id", "keyword", "curPage", "pageSize"])
            }
            _ => false,
        },
        "ssvideo.superlib.com" => match path {
            "/data/home/pastLectures"
            | "/data/home/recommend/classics"
            | "/data/home/recommend/module"
            | "/data/home/capsules"
            | "/data/home/microMajor" => url.query_pairs().all(|(k, v)| {
                matches!(k.as_ref(), "cpage" | "pageSize")
                    && v.parse::<u16>().is_ok_and(|n| (1..=200).contains(&n))
            }),
            "/pc/video/play" => url.query().is_some_and(|q| PLAY.is_match(q)),
            _ => false,
        },
        _ => false,
    };
    if valid { Ok(url) } else { Err(invalid_url()) }
}
impl Http {
    pub(crate) fn public_get(&self, raw: &str) -> Result<Response> {
        let url = allowed(raw)?;
        let req = self
            .client
            .get(url.clone())
            .header(header::USER_AGENT, AGENT)
            .header(header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9")
            .header(header::ACCEPT_ENCODING, "identity")
            .build()?;
        let stream = if let Some(wire) = &self.fixture {
            wire.exchange(req)?
        } else {
            let res = self.client.execute(req)?;
            Stream {
                status: res.status().as_u16(),
                headers: res.headers().clone(),
                body: Box::new(res),
            }
        };
        match stream.status {
            200 => {}
            202 | 403 | 429 => return Err(blocked()),
            401 => return Err(err("CATALOG_RESTRICTED", "资源需要授权，未转发登录信息。")),
            _ => return Err(err("CATALOG_HTTP", "未能读取公开资源，未跟随跳转。")),
        }
        let mut bytes = Vec::new();
        stream
            .body
            .take(MAX + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| err("NETWORK", "响应读取中断。"))?;
        require(
            bytes.len() as u64 <= MAX,
            "TOO_LARGE",
            "公开目录响应超过限制。",
        )?;
        let mut headers = stream.headers;
        headers.remove(header::SET_COOKIE);
        Ok(Response {
            status: stream.status,
            url,
            headers,
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Anonymous;
    impl Wire for Anonymous {
        fn exchange(&self, req: Request) -> Result<Stream> {
            assert_eq!(req.method(), "GET");
            for field in [
                header::COOKIE,
                header::AUTHORIZATION,
                header::REFERER,
                header::ORIGIN,
            ] {
                assert!(!req.headers().contains_key(field));
            }
            assert_eq!(req.headers()[header::USER_AGENT], AGENT);
            let mut headers = HeaderMap::new();
            headers.insert(
                header::SET_COOKIE,
                "_uid=202; Domain=chaoxing.com; Path=/".parse().unwrap(),
            );
            let status = if req.url().path() == "/" { 200 } else { 302 };
            Ok(Stream {
                headers,
                status,
                body: Box::new(std::io::Cursor::new(b"catalog")),
            })
        }
    }
    #[test]
    fn only_public_routes_are_anonymous_and_cannot_change_a_session() {
        let session = SavedCookie {
            name: "_uid".into(),
            value: "101".into(),
            domain: "chaoxing.com".into(),
            path: "/".into(),
            host_only: false,
            http_only: true,
            expires: None,
        };
        let http = Http::new(&[session], "private", Some(Arc::new(Anonymous))).unwrap();
        let catalog = http.public_get("https://book.chaoxing.com/").unwrap();
        assert_eq!(catalog.text().unwrap(), "catalog");
        assert!(!catalog.headers.contains_key(header::SET_COOKIE));
        assert_eq!(http.cookie("_uid").as_deref(), Some("101"));
        assert_eq!(
            http.public_get("https://ssvideo.superlib.com/data/home/pastLectures")
                .err()
                .unwrap()
                .code,
            "CATALOG_HTTP"
        );
        assert!(safe("https://ssvideo.superlib.com/data/home/pastLectures", true).is_err());
        for route in [
            "https://book.chaoxing.com/login",
            "https://www.xueyinonline.com/detail/123?uid=1",
            "https://www.xueyinonline.com/searchapi/sarchinput?searchword=math&token=secret",
            "https://www.xueyinonline.com/detail/knowledge-catalog?courseId=1&courseId=2",
            "https://www.xueyinonline.com/detail/coursebbs?courseId=1",
            "https://xxk.chaoxing.com/api/front/course/apply.html",
            "https://xxk.chaoxing.com/api/front/course/getCoursesByCla?id=1&userId=2",
            "https://book.chaoxing.com@evil.invalid/",
            "https://book.chaoxing.com:443/",
            "https://book.chaoxing.com/#secret",
            "http://book.chaoxing.com/",
            "https://ssvideo.superlib.com/data/home/recommend/module?token=1",
            "https://ssvideo.superlib.com/pc/video/play?sid=1&d=22",
            "https://ssvideo.superlib.com/data/home/recommend/module?pageSize=65535",
        ] {
            assert!(allowed(route).is_err(), "{route}");
        }
    }
}
