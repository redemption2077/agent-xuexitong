//! A device preference belongs to the local installation, not to a student or course.
//! The file contains only these five values. The mobile WebViews do not retain
//! browser storage across launches and a local UI may use a different port each time.
use crate::{Core, common::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const FILE: &str = "appearance.json";
#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Size {
    #[default]
    Standard,
    Large,
    Xlarge,
}
#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Spacing {
    #[default]
    Standard,
    Relaxed,
    Wide,
}
#[derive(Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Appearance {
    theme: Theme,
    size: Size,
    spacing: Spacing,
    reduce_motion: bool,
    touch: bool,
}

impl Core {
    /// Only the authenticated loopback UI mounts this operation. It is never an
    /// agent tool. Restoring all defaults removes the host file altogether.
    pub fn appearance(&self, input: Option<Value>) -> Result {
        let paths = self.host_paths();
        let value = match input {
            Some(input) => {
                let settings: Appearance = serde_json::from_value(input).map_err(|_| bad())?;
                if settings == Appearance::default() {
                    paths.remove(FILE)?;
                } else {
                    paths.put(FILE, &settings)?;
                }
                settings
            }
            None => paths.get::<Appearance>(FILE)?.unwrap_or_default(),
        };
        Ok(json!(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_is_typed_device_scoped_and_fully_resettable() {
        let app = Core::demo().unwrap();
        let primary = app.account_core("primary").unwrap();
        let second = app.account_core("demo2").unwrap();
        let original = app.appearance(None).unwrap();
        assert_eq!(
            original,
            json!({"theme":"system","size":"standard","spacing":"standard","reduce_motion":false,"touch":false})
        );
        assert!(!app.paths().root().join(FILE).exists());
        let mut chosen = json!({"theme":"dark","size":"xlarge","spacing":"wide","reduce_motion":true,"touch":true});
        primary.appearance(Some(chosen.clone())).unwrap();
        assert_eq!(second.appearance(None).unwrap(), chosen);
        assert!(!second.paths().root().join(FILE).exists());
        for (k, v) in [
            ("name", json!("blocked")),
            ("size", json!(900)),
            ("theme", json!("external")),
            ("touch", json!(1)),
            ("spacing", json!("")),
        ] {
            let mut invalid = chosen.clone();
            invalid[k] = v;
            assert!(app.appearance(Some(invalid)).is_err());
            assert_eq!(app.appearance(None).unwrap(), chosen);
        }
        chosen.as_object_mut().unwrap().remove("theme");
        assert!(app.appearance(Some(chosen)).is_err());
        let note = app.paths().root().join("keep.txt");
        std::fs::write(&note, "separate").unwrap();
        app.host_paths().write(FILE, b"malformed").unwrap();
        assert!(app.appearance(None).is_err());
        second.appearance(Some(original.clone())).unwrap();
        assert!(!app.paths().root().join(FILE).exists());
        assert_eq!(app.appearance(None).unwrap(), original);
        assert_eq!(std::fs::read_to_string(note).unwrap(), "separate");
        assert_eq!(
            primary.call("status", json!({}))["data"]["stored_session"],
            true
        );
    }
}
