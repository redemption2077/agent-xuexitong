//! Persistent paper state for the single mobile official window.
use super::{
    controller::{Call, DRIVER, ENTRY, Engine, ExamTab},
    *,
};
pub(crate) use crate::native::preflight;
use crate::native::{Window, busy, exam_tab};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(crate) struct Tab(Arc<Mutex<ExamTab<Window>>>);

// Mobile only gets one evaluation per document. The first may request
// a search, but the second may only check the filter and select the row.
fn locate(row: &Value, mode: &str) -> String {
    format!(
        r#"((run,row)=>{{
        const state=run({{name:row.name,_search:'{mode}'}})
        if(state.searching===true) return state
        return state.ready===true ? run(row) : {{clicked:false}}
    }})(({ENTRY}),{row})"#
    )
}
pub(crate) fn entry(row: &Value) -> String {
    if row["review_only"] == true || row["can_open"] == true {
        locate(row, "apply")
    } else {
        format!("({ENTRY})({row})")
    }
}
pub(crate) fn filtered_entry(row: &Value) -> String {
    locate(row, "check")
}
pub(crate) fn script(input: &Value) -> String {
    format!("({DRIVER})({input})")
}
impl Engine for Window {
    fn run_page(&mut self, input: Value) -> Result {
        self.evaluate(input)
    }
}

pub(super) fn open(c: &Client<'_>, row: &Value) -> Result {
    let window = Window::new()?;
    let id = &window.id;
    let tab = Tab(Arc::new(Mutex::new(ExamTab {
        browser: window.clone(),
        name: string(&row["name"]),
        key: string(&row["exam_key"]),
        id: id.clone(),
        owner: c.who.uid.clone(),
        review_only: row["review_only"] == true,
        target: json!({"course":row["course_key"],"exam":row["_exam_id"]}),
        bound: None,
    })));
    let _guard = tab.0.lock().map_err(|_| busy())?;
    let response = match window.launch_exam(c, tab.clone(), row) {
        Err(e) if !c.started.get() => return Err(e),
        value => value,
    };
    if let Ok(reply) = response.as_ref()
        && reply["clicked"] == true
    {
        return Ok(
            json!({"state":"opened","window_id":id,"message":if row["review_only"]==true{"已请求打开本人考试记录。"}else{"已请求打开考试。请核对官方页面中的考试说明。"}}),
        );
    }
    if let Ok(reply) = response
        && reply["failed_before_open"] == true
    {
        return Ok(
            json!({"state":"rejected","message":"未能核对浏览器账号或定位考试，未点击进入。"}),
        );
    }
    Ok(
        json!({"state":"uncertain","window_id":id,"message":"未核实进入结果，请查看原生考试窗口，勿重复操作。"}),
    )
}
pub(super) fn inspect(c: &Client<'_>, id: &str) -> Result<Screen> {
    exam_tab(c, id)?.0.try_lock().map_err(|_| busy())?.inspect()
}
pub(super) fn execute(c: &Client<'_>, state: &Screen, op: &Operation) -> Result {
    exam_tab(c, &state.window_id)?
        .0
        .try_lock()
        .map_err(|_| busy())?
        .handle(
            &c.scope,
            Call::Change {
                operation: op.clone(),
                revision: state.revision(&c.scope)?,
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{TEST_LOCK, deliver, next_command};
    use std::{
        thread,
        time::{Duration, Instant},
    };
    fn answer(response: Value) {
        let stop = Instant::now() + Duration::from_secs(4);
        let job = loop {
            if let Some(s) = next_command() {
                break serde_json::from_str::<Value>(&s).unwrap();
            }
            assert!(Instant::now() < stop);
            thread::sleep(Duration::from_millis(10));
        };
        assert!(next_command().is_none());
        assert_eq!(job["purpose"], "exam");
        deliver(&json!({"window":job["window"],"id":"wrong","result":{}}).to_string());
        deliver(&json!({"window":job["window"],"id":job["id"],"result":response}).to_string());
    }
    #[test]
    fn only_bound_host_can_answer() {
        let _serial = TEST_LOCK.lock().unwrap();
        let c = crate::Core::demo().unwrap();
        let client = Client::connect(&c, false).unwrap();
        let row = json!({"name":"测试页","exam_key":digest("test")});
        preflight().unwrap();
        let worker = thread::spawn(|| {
            answer(json!({"clicked":true}));
            let cover = json!({"identity":"demo","page":{"phase":"instructions","can_start":true}});
            answer(cover.clone());
            answer(cover);
            answer(json!({"result":"clicked"}));
            answer(
                json!({"identity":"demo","page":{"phase":"answering","questions":[{"id":"9","kind":"single","stem":"示例"}]}}),
            );
        });
        let v = open(&client, &row).unwrap();
        let id = string(&v["window_id"]);
        assert_eq!(v["state"], "opened");
        assert!(inspect(&client, "wrong").is_err());
        let before = inspect(&client, &id).unwrap();
        let r = execute(&client, &before, &Operation::Start).unwrap();
        assert_eq!(r["state"], "verified");
        worker.join().unwrap();
        deliver(&json!({"event":"closed","window":id}).to_string());
        assert!(inspect(&client, &id).is_err());
        preflight().unwrap();
    }
}
