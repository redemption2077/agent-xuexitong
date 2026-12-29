//! Positions are explicit user inputs. No map provider or geocoder is called by this module.
use crate::{auth::Client, common::*};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const FILE: &str = "places.json";
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Coordinates {
    Wgs84,
    Gcj02,
    Bd09,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Source {
    #[default]
    Manual,
    Map,
    Device,
}
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Point {
    pub system: Coordinates,
    #[schemars(range(min=-180.0,max=180.0))]
    pub longitude: f64,
    #[schemars(range(min=-90.0,max=90.0))]
    pub latitude: f64,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub measured_at: Option<i64>,
    #[serde(default)]
    pub accuracy_m: Option<f64>,
}
#[derive(Serialize, Deserialize)]
struct Place {
    id: String,
    name: String,
    point: Point,
}
#[derive(Default, Serialize, Deserialize)]
struct Pins {
    owner: String,
    items: Vec<Place>,
}
fn round(n: f64) -> f64 {
    (n * 1e7).round() / 1e7
}
fn pair((longitude, latitude): (f64, f64)) -> Value {
    json!({"longitude":round(longitude),"latitude":round(latitude)})
}
impl Point {
    pub(crate) fn check(&self) -> Result<()> {
        require(
            (-180.0..=180.0).contains(&self.longitude)
                && (-90.0..=90.0).contains(&self.latitude)
                && (self.longitude != 0. || self.latitude != 0.)
                && self.address == clean(&self.address, 160)
                && !self.address.chars().any(char::is_control)
                && !self.address.contains(['<', '>']),
            "BAD_POSITION",
            "请核对经纬度范围、坐标系与地址。",
        )?;
        if self.source == Source::Device {
            require(
                self.system == Coordinates::Wgs84
                    && self
                        .measured_at
                        .is_some_and(|t| (now() - 90..=now() + 5).contains(&t))
                    && self
                        .accuracy_m
                        .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 100_000.0),
                "STALE_POSITION",
                "设备位置已过期或没有有效精度，请重新获取当前位置。",
            )
        } else {
            require(
                self.measured_at.is_none() && self.accuracy_m.is_none(),
                "BAD_POSITION",
                "手选地点不应附带设备精度或采集时间。",
            )
        }
    }
    pub(crate) fn convert(&self) -> Result {
        self.check()?;
        let p = (self.longitude, self.latitude);
        let (w, g, b) = match self.system {
            Coordinates::Wgs84 => (
                p,
                coordtransform::wgs84_to_gcj02(p.0, p.1),
                coordtransform::wgs84_to_bd09(p.0, p.1),
            ),
            Coordinates::Gcj02 => (
                coordtransform::gcj02_to_wgs84(p.0, p.1),
                p,
                coordtransform::gcj02_to_bd09(p.0, p.1),
            ),
            Coordinates::Bd09 => (
                coordtransform::bd09_to_wgs84(p.0, p.1),
                coordtransform::bd09_to_gcj02(p.0, p.1),
                p,
            ),
        };
        require(
            [w, g, b]
                .iter()
                .all(|(x, y)| (-180.0..=180.0).contains(x) && (-90.0..=90.0).contains(y)),
            "BAD_POSITION",
            "所选坐标无法在当前地图范围内表示。",
        )?;
        Ok(json!({"wgs84":pair(w),"gcj02":pair(g),"bd09":pair(b)}))
    }
    pub(crate) fn label(&self) -> &'static str {
        match self.source {
            Source::Manual => "手动坐标",
            Source::Map => "地图选点",
            Source::Device => "本机定位",
        }
    }
    pub(crate) fn deadline(&self) -> i64 {
        self.measured_at
            .map_or_else(|| now() + 90, |t| t.saturating_add(90))
    }
}
impl Client<'_> {
    fn pins(&self) -> Result<Pins> {
        let pins: Option<Pins> = self.app.paths.get(FILE)?;
        Ok(pins
            .filter(|d| d.owner == self.owner)
            .unwrap_or_else(|| Pins {
                owner: self.owner.clone(),
                items: vec![],
            }))
    }
    pub(crate) fn places(&self, coords: bool, query: &str) -> Result {
        let search = query.trim().to_lowercase();
        let entries = self
            .pins()?
            .items
            .into_iter()
            .filter(|p| p.name.to_lowercase().contains(&search))
            .map(|p| {
                let mut item = json!({"id":p.id,"name":p.name});
                if coords {
                    item["point"] = json!(p.point)
                }
                item
            })
            .collect::<Vec<_>>();
        Ok(json!({"items":entries}))
    }
    fn valid_place_name(name: &str) -> Result<()> {
        require(
            !name.is_empty()
                && name == name.trim()
                && name == clean(name, 64)
                && !name.chars().any(char::is_control)
                && !name.contains(['<', '>']),
            "BAD_NAME",
            "请输入 1 到 64 字的地点名。",
        )
    }
    pub(crate) fn place_id(&self, name: &str) -> Result<String> {
        Self::valid_place_name(name)?;
        let mut rows = self
            .pins()?
            .items
            .into_iter()
            .filter(|p| p.name.eq_ignore_ascii_case(name));
        let entry = rows
            .next()
            .ok_or_else(|| err("NOT_FOUND", "未匹配常用地点的完整名称，请用 places 查询。"))?;
        require(
            rows.next().is_none(),
            "AMBIGUOUS",
            "匹配了多个地点，请指定编号。",
        )?;
        Ok(entry.id)
    }
    pub(crate) fn update_place(&self, q: crate::catalog::UpdatePlace) -> Result {
        require(
            !q.new_name.is_empty() || q.point.is_some(),
            "INVALID_INPUT",
            "请指定新名称或坐标。",
        )?;
        let mut pins = self.pins()?;
        let name = if q.new_name.is_empty() {
            q.name.clone()
        } else {
            q.new_name
        };
        Self::valid_place_name(&name)?;
        require(
            !pins
                .items
                .iter()
                .any(|v| v.id != q.place_id && v.name.eq_ignore_ascii_case(&name)),
            "DUPLICATE",
            "同名地点已存在。",
        )?;
        let p = pins
            .items
            .iter_mut()
            .find(|v| v.id == q.place_id && v.name == q.name)
            .ok_or_else(|| err("NOT_FOUND", "地点编号和原名不一致。"))?;
        p.name = name.clone();
        if let Some(mut point) = q.point {
            point.convert()?;
            point.source = Source::Manual;
            point.measured_at = None;
            point.accuracy_m = None;
            p.point = point;
        }
        self.app.paths.put(FILE, &pins)?;
        Ok(json!({"id":q.place_id,"name":name,"updated":true}))
    }
    pub(crate) fn save_place(&self, name: String, mut point: Point) -> Result {
        point.convert()?;
        Self::valid_place_name(&name)?;
        let mut pins = self.pins()?;
        require(
            pins.items.len() < 128,
            "LIMIT",
            "最多可保存 128 个常用地点。",
        )?;
        require(
            !pins
                .items
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&name)),
            "DUPLICATE",
            "地点名已存在，未覆盖。",
        )?;
        // A favorite is a saved point. Reusing it must never look like a fresh measurement.
        point.source = Source::Manual;
        point.measured_at = None;
        point.accuracy_m = None;
        let id = random_id()?;
        let output = json!({"id":id,"name":name,"saved":true});
        pins.items.push(Place { id, name, point });
        self.app.paths.put(FILE, &pins)?;
        Ok(output)
    }
    pub(crate) fn remove_place(&self, id: &str, name: &str) -> Result {
        let mut pins = self.pins()?;
        let n = pins.items.len();
        pins.items.retain(|p| p.id != id || p.name != name);
        require(
            n == pins.items.len() + 1,
            "NOT_FOUND",
            "地点编号和名称不一致。",
        )?;
        self.app.paths.put(FILE, &pins)?;
        Ok(json!({"removed":true,"id":id}))
    }
    pub(crate) fn saved_place(&self, id: &str) -> Result<(String, Point)> {
        let pin = self
            .pins()?
            .items
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| err("NOT_FOUND", "请重新选择已保存的地点。"))?;
        Ok((pin.name, pin.point))
    }
}
