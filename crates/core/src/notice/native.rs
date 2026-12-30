//! Restrict mobile evaluation to one account, one notice and one confirmed
//! sequence. Retain only step digests while the temporary WebView is open.
use super::*;
use crate::native::Window;

pub(crate) struct Target {
    pub(crate) deadline: i64,
    steps: Vec<(String, bool)>,
    next: usize,
}
impl Target {
    fn new(plan: &[Value]) -> Result<Self> {
        let first = plan.first().ok_or_else(bad)?;
        let deadline = int(&first["deadline"]).ok_or_else(bad)?;
        require(deadline > now(), "STALE", "通知操作已过期。")?;
        let steps = plan
            .iter()
            .map(|input| {
                let inspect = matches!(input["op"].as_str(), Some("list" | "inspect" | "observe"));
                Ok((fingerprint(input)?, inspect))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            deadline,
            steps,
            next: 0,
        })
    }
    pub(crate) fn url(&self) -> &str {
        PAGE
    }
    pub(crate) fn script(&mut self, input: &Value) -> Result<String> {
        let key = fingerprint(input)?;
        let advancing = self.steps.get(self.next).is_some_and(|(s, _)| s == &key);
        let repeat =
            self.next > 0 && self.steps[self.next - 1].1 && self.steps[self.next - 1].0 == key;
        require(
            self.deadline > now() && (advancing || repeat),
            "STALE",
            "通知或操作步骤已失效。",
        )?;
        if advancing {
            self.next += 1;
        }
        Ok(format!("({DRIVER})({input})"))
    }
}
pub(super) fn open(
    client: &Client<'_>,
    plan: &[Value],
    run: impl FnOnce(&mut dyn FnMut(Value) -> Result) -> Result,
) -> Result {
    let window = Window::new()?;
    let result = match window.launch_notice(client, Target::new(plan)?) {
        Ok(launch) if launch["opened"] == true => run(&mut |data| window.evaluate(data)),
        Ok(_) => Err(err("NO_WINDOW", "无法核实本人通知窗口。")),
        Err(e) => Err(e),
    };
    if window.close().is_err()
        && let Ok(mut result) = result
    {
        result["close_required"] = json!(true);
        result["message"] = json!(format!(
            "{} 请检查并关闭手机上的通知窗口。",
            string(&result["message"])
        ));
        return Ok(result);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Core,
        native::{TEST_LOCK, deliver, next_command, preflight},
    };
    use std::{
        thread,
        time::{Duration, Instant},
    };
    fn next() -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(raw) = next_command() {
                let job: Value = serde_json::from_str(&raw).unwrap();
                assert_eq!(job["purpose"], "notice");
                assert!(next_command().is_none());
                return job;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    }
    fn answer(job: &Value, response: Value) {
        deliver(&json!({"window":job["window"],"id":job["id"],"result":response}).to_string());
    }
    #[test]
    fn only_one_confirmed_notice_sequence_can_run() {
        let _guard = TEST_LOCK.lock().unwrap();
        preflight().unwrap();
        let c = Core::demo().unwrap();
        let client = Client::connect(&c, false).unwrap();
        let plan = ["list", "open", "inspect", "fill", "send", "observe"]
            .iter()
            .map(|op| {
                json!({"op":op,"action":"reply","id":"901","uid":client.who.uid,
                "deadline":now()+90,"title":"示例","message":"核对消息"})
            })
            .collect::<Vec<_>>();
        let mut t = Target::new(&plan).unwrap();
        assert_eq!(t.url(), PAGE);
        assert!(t.script(&plan[4]).is_err());
        t.script(&plan[0]).unwrap();
        t.script(&plan[0]).unwrap();
        t.script(&plan[1]).unwrap();
        assert!(t.script(&plan[1]).is_err());
        t.script(&plan[2]).unwrap();
        let mut changed = plan[3].clone();
        changed["message"] = json!("正文变更");
        assert!(t.script(&changed).is_err());
        t.script(&plan[3]).unwrap();
        t.script(&plan[4]).unwrap();
        assert!(t.script(&plan[4]).is_err());
        let worker = thread::spawn(|| {
            let launch = next();
            assert_eq!(launch["kind"], "launch");
            assert_eq!(launch["url"], PAGE);
            assert!(launch["script"].is_null());
            answer(&launch, json!({"opened":true}));
            let step = next();
            assert_eq!(step["kind"], "evaluate");
            assert_eq!(step["window"], launch["window"]);
            assert!(step["cookies"].is_null());
            answer(&step, json!({"result":"ready"}));
            let close = next();
            assert_eq!(close["kind"], "close");
            deliver(&json!({"window":close["window"],"event":"closed"}).to_string());
        });
        let result = open(&client, &plan, |run| run(plan[0].clone())).unwrap();
        assert_eq!(result["result"], "ready");
        worker.join().unwrap();
        preflight().unwrap();
    }
}
