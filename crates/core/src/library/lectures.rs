//! Public highlights from the five panels on the lecture homepage. A feed is
//! neither the full catalog nor permission to play a series.
use super::*;

const VIDEO: &str = "https://ssvideo.superlib.com";

#[derive(Default, Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LectureChannel {
    #[default]
    Daily,
    Classics,
    Highlights,
    Capsules,
    Topics,
}
impl LectureChannel {
    fn source(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Daily => ("/data/home/pastLectures", "pastLectureList", "每日讲座"),
            Self::Classics => (
                "/data/home/recommend/classics?cpage=1&pageSize=24",
                "classicsSeriesList",
                "名师解经典",
            ),
            Self::Highlights => (
                "/data/home/recommend/module?pageSize=8",
                "recommendSeriesList",
                "视野·新知·思想",
            ),
            Self::Capsules => ("/data/home/capsules", "capsuleList", "知识胶囊"),
            Self::Topics => ("/data/home/microMajor", "microMajors", "微专题"),
        }
    }
}

fn valid_card(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn lecture_id(s: &str) -> bool {
    s.len() == 10 && is_id(s)
}
fn clean_field(s: &str, bound: usize) -> String {
    clean(&dom::plain(s), bound)
}
pub(super) struct Listing {
    data: Value,
    card: String,
}
pub(super) fn listings(channel: LectureChannel, raw: Value) -> Result<Vec<Listing>> {
    let (_, list_key, _) = channel.source();
    require(
        raw["success"] == true,
        "CATALOG_RESTRICTED",
        "公开讲座栏目暂不可用，未请求登录或受限内容。",
    )?;
    let list = raw["data"][list_key]
        .as_array()
        .filter(|l| !l.is_empty() && l.len() <= 100)
        .ok_or_else(unknown)?;
    let mut seen = HashSet::new();
    let mut rows = Vec::with_capacity(list.len());
    for record in list {
        let topic = channel == LectureChannel::Topics;
        let id = string(&record[if topic { "mid" } else { "sid" }]);
        let title = clean_field(&first(record, &["rsname", "sname", "mtitle"]), 240);
        require(
            is_id(&id) && seen.insert(id.clone()) && !title.is_empty(),
            "UNKNOWN_PAGE",
            "讲座或专题的编号、标题不完整或重复。",
        )?;
        let teachers = record["teachers"]
            .as_array()
            .into_iter()
            .flatten()
            .take(32)
            .filter_map(|t| {
                let name = clean_field(&string(&t["tname"]), 90);
                (!name.is_empty())
                    .then(|| json!({"name":name,"role":clean_field(&string(&t["tduty"]),160)}))
            })
            .collect::<Vec<_>>();
        let card = string(&record["scard"]);
        let free = match int(&record["free"]) {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        };
        let eligible = channel == LectureChannel::Daily
            && free == Some(true)
            && lecture_id(&id)
            && valid_card(&card);
        let mut data = json!({"id":id,"kind":if topic{"topic"}else{"lecture"},"title":title,"teachers":teachers,
            "intro":clean_field(&first(record,&["intro","mintro"]),1600),
            "episodes":int(&record["videoNum"]).filter(|n|*n>0),
            "published":compact(&string(&record["releaseDate"]),32),"free_label":free,"can_check_entry":eligible});
        if eligible {
            data["revision"] = json!(fingerprint(&(channel, &data, &card))?);
        }
        rows.push(Listing { data, card });
    }
    Ok(rows)
}

pub(super) fn player(info: &Listing, page: &str) -> Result {
    let doc = Html::parse_document(page);
    let mut found = Vec::new();
    for script in doc.select(&dom::sel("script:not([src])")) {
        let code = script.text().collect::<String>();
        for line in code.lines() {
            let Some(body) = line.trim_start().strip_prefix("videoInfo:") else {
                continue;
            };
            // Read only the JSON value passed to the visible page. Never execute JS.
            let v = serde_json::Deserializer::from_str(body)
                .into_iter::<Value>()
                .next()
                .ok_or_else(unknown)?
                .map_err(|_| unknown())?;
            found.push(v);
        }
    }
    let [v] = found.as_slice() else {
        return Err(err(
            "LECTURE_RESTRICTED",
            "未识别公开讲座详情，请在官方平台核实访问权限。",
        ));
    };
    require(
        int(&v["free"]) == Some(1)
            && string(&v["sid"]) == info.data["id"]
            && v["scard"] == info.card
            && clean_field(&string(&v["vname"]), 240) == info.data["title"],
        "LECTURE_CHANGED",
        "讲座或可用范围已变化，请重新查看当前推荐。",
    )?;
    // Never return media addresses, internal IDs, cookies or any player configuration.
    Ok(
        json!({"title":info.data["title"],"teachers":info.data["teachers"],
      "duration":clean_field(&string(&v["runtime"]),48),"keywords":clean_field(&string(&v["keywords"]),400),
      "intro":clean_field(&string(&v["vintro"]),1600)}),
    )
}
impl Core {
    pub(crate) fn library_lectures(&self, channel: LectureChannel, query: &str) -> Result {
        let query = query.trim();
        require(
            query == clean(query, 80) && !query.chars().any(char::is_control),
            "INVALID_INPUT",
            "筛选词最多 80 字。",
        )?;
        let (path, _, label) = channel.source();
        let rows = listings(
            channel,
            self.anonymous_http()?
                .public_get(&format!("{VIDEO}{path}"))?
                .json()?,
        )?;
        let count = rows.len();
        let search = query.to_lowercase();
        let items = rows
            .into_iter()
            .map(|r| r.data)
            .filter(|v| {
                let contains = |s: &Value| string(s).to_lowercase().contains(&search);
                contains(&v["title"])
                    || contains(&v["intro"])
                    || v["teachers"].as_array().is_some_and(|ts| {
                        ts.iter()
                            .any(|t| contains(&t["name"]) || contains(&t["role"]))
                    })
            })
            .collect::<Vec<_>>();
        Ok(
            json!({"source":"超星名师讲坛","channel":channel,"label":label,"coverage":"homepage",
            "listed":count,"matched":items.len(),"items":items,"query":query}),
        )
    }
    pub(crate) fn lecture_entry(&self, sid: &str, revision: &str) -> Result {
        require(
            lecture_id(sid) && !revision.is_empty(),
            "INVALID_INPUT",
            "请使用每日讲座的编号和 revision。",
        )?;
        let http = self.anonymous_http()?;
        let channel = LectureChannel::Daily;
        let rows = listings(
            channel,
            http.public_get(&format!("{VIDEO}{}", channel.source().0))?
                .json()?,
        )?;
        let row = rows
            .into_iter()
            .find(|r| r.data["id"] == sid)
            .ok_or_else(|| err("NOT_FOUND", "该条目已不在当日推荐清单。"))?;
        require(
            row.data["can_check_entry"] == true,
            "LECTURE_RESTRICTED",
            "未确认此项有免费入口。",
        )?;
        require(
            row.data["revision"] == revision,
            "STALE",
            "推荐信息已变化，请刷新后再查看。",
        )?;
        let response =
            http.public_get(&format!("{VIDEO}/pc/video/play?sid={sid}&d={}", row.card))?;
        let mut data = player(&row, response.text()?)?;
        data["demo"] = json!(self.is_demo());
        if !self.is_demo() {
            // The public homepage provides these two navigation fields verbatim.
            data["sid"] = json!(sid);
            data["scard"] = json!(row.card);
        }
        data["message"] =
            json!("已核对公开讲座入口，播放权限以官方页面为准。未播放或记录学习时长。");
        Ok(data)
    }
}
