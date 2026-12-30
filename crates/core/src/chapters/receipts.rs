//! A legacy handle is not a receipt. Match a student's explicitly completed
//! task on all three identifiers, within the same enrolled course and class.
use super::*;
use std::collections::BTreeMap;

pub(crate) fn identity(chapter: &Value, job: &Value, attachment: &Value) -> Option<String> {
    let chapter = string(chapter);
    let attachment = string(attachment);
    let job = job.as_str()?;
    if !is_id(&chapter)
        || !is_id(&attachment)
        || chapter == "0"
        || attachment == "0"
        || job.is_empty()
        || job.len() > 180
        || job.chars().any(char::is_whitespace)
    {
        return None;
    }
    fingerprint(&(chapter, job, attachment)).ok()
}

fn kind_matches(kind: &str, label: &str) -> bool {
    matches!(
        (kind, label),
        ("document", "文档")
            | ("video", "视频")
            | ("quiz", "章节测验")
            | ("read", "阅读")
            | ("hyperlink", "超链接")
            | ("vote", "投票问卷")
    )
}
pub(super) fn needs(row: &Value) -> bool {
    row["_receipt"].is_string()
        && row["state"] == "unknown"
        && row["_no_pass_flag"] == true
        && row["required"].is_null()
        && matches!(
            row["kind"].as_str(),
            Some("video" | "document" | "quiz" | "read" | "hyperlink" | "vote")
        )
}

pub(super) fn reconcile(rows: &mut [Value], history: &[Value]) -> Result<()> {
    let mut index = BTreeMap::new();
    for entry in history {
        if let Some(key) = entry["_receipt"].as_str() {
            require(
                index.insert(key, entry).is_none(),
                "RECORD_CONFLICT",
                "学习记录中出现重复的任务标识。",
            )?;
        }
    }
    let mut seen = BTreeSet::new();
    for row in rows.iter() {
        if let Some(key) = row["_receipt"].as_str() {
            require(
                seen.insert(key),
                "RECORD_CONFLICT",
                "任务卡片中出现重复的任务标识。",
            )?;
            if let Some(entry) = index.get(key) {
                let conflict = matches!(row["state"].as_str(), Some("pending"))
                    && entry["complete"] == true
                    || row["state"] == "passed" && entry["complete"] == false;
                require(
                    !conflict
                        && (!needs(row)
                            || kind_matches(&string(&row["kind"]), &string(&entry["kind"]))),
                    "RECORD_CONFLICT",
                    "任务卡片与学习记录的类型或状态不一致。",
                )?;
            }
        }
    }
    for row in rows.iter_mut().filter(|r| needs(r)) {
        if let Some(entry) = row["_receipt"].as_str().and_then(|k| index.get(k))
            && entry["complete"] == true
        {
            row["state"] = json!("passed");
            row["state_source"] = json!("learning_records");
            row["manual_preview"] = json!(false);
            if entry["finished_at"].is_string() {
                row["finished_at"] = entry["finished_at"].clone();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_redacted_records_bind_a_document_without_job_flag() {
        let key = identity(&json!(7), &json!("job"), &json!(12)).unwrap();
        let card = json!({"kind":"document","state":"unknown","_no_pass_flag":true,"_receipt":key});
        let entry = json!({"kind":"文档","complete":true,"_receipt":identity(&json!("7"),&json!("job"),&json!("12"))});
        let mut matches = [card.clone()];
        reconcile(&mut matches, std::slice::from_ref(&entry)).unwrap();
        assert_eq!(matches[0]["state"], "passed");
        assert_eq!(matches[0]["state_source"], "learning_records");
        assert!(!public(json!(matches)).to_string().contains(&key));
        for other in [
            identity(&json!(8), &json!("job"), &json!(12)),
            identity(&json!(7), &json!("other"), &json!(12)),
            identity(&json!(7), &json!("job"), &json!(13)),
            None,
        ] {
            let mut rows = [card.clone()];
            rows[0]["_receipt"] = json!(other);
            reconcile(&mut rows, std::slice::from_ref(&entry)).unwrap();
            assert_eq!(rows[0]["state"], "unknown");
        }
        let mut rows = [card];
        assert!(reconcile(&mut rows, &[entry.clone(), entry.clone()]).is_err());
        assert_eq!(rows[0]["state"], "unknown");
        for state in [Value::Null, json!(false)] {
            let mut not_done = entry.clone();
            not_done["complete"] = state;
            reconcile(&mut rows, &[not_done]).unwrap();
            assert_eq!(rows[0]["state"], "unknown");
        }
        let mut changed = entry;
        changed["kind"] = json!("视频");
        assert!(reconcile(&mut rows, &[changed]).is_err());
        assert_eq!(rows[0]["state"], "unknown");
    }
}
