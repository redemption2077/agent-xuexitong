use super::*;
use crate::places::{Point, Source};

impl Client<'_> {
    pub(super) fn attach_location(
        &self,
        q: &PrepareCheckin,
        info: &Value,
        args: &mut Value,
        display: &mut Value,
    ) -> Result<i64> {
        let count = usize::from(q.location.is_some())
            + usize::from(!q.place_id.is_empty())
            + usize::from(!q.place_name.is_empty())
            + usize::from(!q.location_request.is_empty());
        let required = info["location_required"] == true;
        require(
            count == usize::from(required),
            "POSITION_REQUIRED",
            if required {
                "请在本机定位、配对设备定位、常用地点或自定义坐标中选择一种。"
            } else {
                "该活动未要求位置，不会附带坐标。"
            },
        )?;
        if !required {
            return Ok(90);
        }
        if !q.location_request.is_empty() {
            let (expires, source) = self.location_ready(info, &q.location_request)?;
            args["location_request"] = json!(q.location_request);
            display["location_source"] = json!(source);
            display["valid_until"] = json!(expires);
            let ttl = expires - now();
            require(ttl > 0, "STALE_POSITION", "定位已过期，请重新获取。")?;
            return Ok(ttl);
        }
        if let Some(pos) = &q.location {
            require(
                pos.source != Source::Device,
                "BAD_POSITION",
                "设备定位需绑定本次位置请求，手动坐标请使用 manual。",
            )?;
            pos.convert()?;
            args["location"] = json!(pos);
            display["location_source"] = json!(pos.label());
            display["location"] = json!(pos);
        } else {
            let id = if !q.place_name.is_empty() {
                self.place_id(&q.place_name)?
            } else {
                q.place_id.clone()
            };
            let (name, pos) = self.saved_place(&id)?;
            pos.convert()?;
            args["place_id"] = json!(id);
            args["place_revision"] = json!(fingerprint(&(&name, &pos))?);
            display["location_source"] = json!(format!("已保存地点 · {name}"));
        }
        Ok(90)
    }
    pub(super) fn resolved_position(&self, info: &Value, args: &Value) -> Result<Option<Point>> {
        if info["location_required"] != true {
            return Ok(None);
        }
        let p = if let Some(request) = args["location_request"].as_str() {
            self.take_location(info, request)?
        } else if let Some(id) = args["place_id"].as_str() {
            let (name, pos) = self.saved_place(id)?;
            require(
                args["place_revision"] == fingerprint(&(&name, &pos))?,
                "STALE",
                "已保存的地点发生变化。",
            )?;
            pos
        } else {
            serde_json::from_value::<Point>(args["location"].clone()).map_err(|_| bad())?
        };
        p.check()?;
        Ok(Some(p))
    }
}
pub(super) fn add_fields(p: &Point, fields: &mut BTreeMap<&'static str, String>) -> Result<()> {
    let target = &p.convert()?["bd09"];
    let lat = target["latitude"].as_f64().ok_or_else(bad)?;
    let lon = target["longitude"].as_f64().ok_or_else(bad)?;
    fields.insert("longitude", format!("{lon:.7}"));
    fields.insert("latitude", format!("{lat:.7}"));
    fields.insert("address", p.address.clone());
    fields.insert(
        "location",
        json!({"result":1,"longitude":lon,"latitude":lat,"address":p.address}).to_string(),
    );
    Ok(())
}
