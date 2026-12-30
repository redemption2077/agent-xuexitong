//! The shell can execute only the pre-authorized sequence in the current official IM window.
use crate::common::*;
use serde_json::Value;

pub(crate) struct Target {
    pub(crate) deadline: i64,
    steps: Vec<String>,
    index: usize,
}
impl Target {
    pub(crate) fn url(&self) -> &str {
        "https://fe.chaoxing.com/front/webim/index.html"
    }
    pub(crate) fn script(&mut self, input: &Value) -> Result<String> {
        let key = fingerprint(input)?;
        require(
            now() < self.deadline && self.steps.get(self.index) == Some(&key),
            "STALE",
            "本次消息窗口的账号、会话、内容或时限已改变。",
        )?;
        self.index += 1;
        let driver = include_str!("official.js");
        Ok(format!(
            "(location.origin==='https://fe.chaoxing.com'&&location.pathname.startsWith('/front/webim/')?({driver})({input}):({{result:'wrong_page'}}))"
        ))
    }
}

use crate::{auth::Client, native::Window};
use serde_json::json;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn run(c: &Client<'_>, plan: &[Value]) -> Result {
    let deadline = int(&plan.first().ok_or_else(bad)?["deadline"]).ok_or_else(bad)?;
    let target = Target {
        deadline,
        steps: plan.iter().map(fingerprint).collect::<Result<_>>()?,
        index: 0,
    };
    let window = Window::new()?;
    let response = window.launch_chat(c, target);
    let outcome = (|| {
        require(
            response?["opened"] == true,
            "CHAT_UI",
            "未能核实官方消息窗口。",
        )?;
        super::run_steps(c, plan, |step| window.evaluate(step))
    })();
    let closed = window.close();
    let mut result = outcome?;
    if closed.is_err() {
        result["window_notice"] = json!("请检查并关闭手机上的官方消息窗口。");
    }
    Ok(result)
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
        let wait = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(request) = next_command() {
                return serde_json::from_str(&request).unwrap();
            }
            assert!(Instant::now() < wait);
            thread::sleep(Duration::from_millis(10));
        }
    }
    fn reply(req: &Value, result: Value) {
        deliver(&json!({"window":req["window"],"id":req["id"],"result":result}).to_string())
    }
    #[test]
    fn isolated_mobile_view_limits_the_script_and_closes() {
        let _guard = TEST_LOCK.lock().unwrap();
        let _io = super::super::tests::PROFILE_IO.read().unwrap();
        let core = Core::demo().unwrap();
        let client = Client::connect(&core, false).unwrap();
        let deadline = now() + 60;
        let step = json!({"op":"inspect","uid":"101","deadline":deadline});
        let mut target = Target {
            deadline,
            steps: vec![fingerprint(&step).unwrap()],
            index: 0,
        };
        assert!(target.script(&json!({"op":"send"})).is_err());
        let host = thread::spawn(|| {
            let launch = next();
            assert_eq!(
                launch["url"],
                "https://fe.chaoxing.com/front/webim/index.html"
            );
            assert_eq!(launch["purpose"], "chat");
            assert_eq!(launch["uid"], "101");
            assert!(launch["script"].is_null());
            reply(&launch, json!({"opened":true}));
            let js = next();
            assert_eq!(js["kind"], "evaluate");
            assert_eq!(js["window"], launch["window"]);
            assert!(js["cookies"].is_null());
            reply(&js, json!({"result":"ready"}));
            let close = next();
            assert_eq!(close["kind"], "close");
            deliver(&json!({"window":launch["window"],"event":"closed"}).to_string());
        });
        let window = Window::new().unwrap();
        assert_eq!(window.launch_chat(&client, target).unwrap()["opened"], true);
        assert!(preflight().is_err());
        assert_eq!(window.evaluate(step.clone()).unwrap()["result"], "ready");
        assert!(window.evaluate(step).is_err());
        assert!(!client.started.get());
        window.close().unwrap();
        host.join().unwrap();
        preflight().unwrap();
    }
}
