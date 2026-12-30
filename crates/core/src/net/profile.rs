//! Only the authenticated user's profile projection. No caller-supplied user identifier.
use super::*;
const HOST: &str = "useryd.chaoxing.com";
const FIELDS: &str = "uid,puid,nick,dept,hiddenName,hiddenDept,hiddenSchoolName";
pub(super) fn endpoint(puid: &str) -> Result<Url> {
    require(
        is_id(puid) && puid != "0",
        "ACCOUNT_UNVERIFIED",
        "无法核对本人资料编号。",
    )?;
    Url::parse_with_params(
        &format!("https://{HOST}/apis/user/getUser"),
        [("puid", puid), ("myPuid", puid), ("fields", FIELDS)],
    )
    .map_err(|_| invalid_url())
}
pub(super) fn allowed(url: &Url, cdn: bool) -> bool {
    if url.host_str() != Some(HOST) {
        return true;
    }
    !cdn && url.query_pairs().next().is_some_and(|(key, puid)| {
        key == "puid" && endpoint(&puid).is_ok_and(|expected| expected == *url)
    })
}
impl Http {
    pub(crate) fn self_profile(&self, puid: &str) -> Result<Response> {
        self.get(endpoint(puid)?).limit(256 * 1024).single().send()
    }
    pub(super) fn own_request(&self, req: &Request, login: bool) -> Result<()> {
        if req.url().host_str() != Some(HOST) {
            return Ok(());
        }
        require(
            !login
                && req.method() == reqwest::Method::GET
                && self.cookie("_uid").is_some_and(|puid| {
                    endpoint(&puid).is_ok_and(|expected| &expected == req.url())
                }),
            "ACCOUNT_UNVERIFIED",
            "仅可访问本次登录的本人资料。",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Test;
    impl Wire for Test {
        fn exchange(&self, req: Request) -> Result<Stream> {
            assert_eq!(req.url(), &endpoint("101").unwrap());
            Ok(Stream {
                status: 200,
                headers: HeaderMap::new(),
                body: Box::new(std::io::Cursor::new(b"self")),
            })
        }
    }
    #[test]
    fn only_the_exact_self_projection_can_leave_the_client() {
        let cookie = SavedCookie {
            name: "_uid".into(),
            value: "101".into(),
            domain: "chaoxing.com".into(),
            path: "/".into(),
            host_only: false,
            http_only: true,
            expires: None,
        };
        let http = Http::new(&[cookie], AGENT, Some(Arc::new(Test))).unwrap();
        let expected = endpoint("101").unwrap();
        assert_eq!(http.self_profile("101").unwrap().text().unwrap(), "self");
        assert!(http.self_profile("102").is_err());
        assert!(http.post(&expected).send().is_err());
        assert!(http.get(&expected).login().send().is_err());
        assert!(http.get(&expected).download().is_err());
        for raw in [
            "https://useryd.chaoxing.com/apis/user/getUser?puid=101".to_string(),
            format!("{expected}&puid=202"),
            expected.to_string().replace("myPuid=101", "myPuid=202"),
            expected.to_string().replace("getUser", "searchUser"),
            expected.to_string().replace("hiddenDept", "anything"),
        ] {
            assert!(safe(&raw, false).is_err());
        }
    }
}
