//! The demo exercises discovery and confirmation without a browser or attendance write.
use super::*;

impl Campus {
    pub(super) fn live_activities(&self, t: i64, upcoming: bool, closed: bool) -> Vec<Value> {
        let current = if closed { 2 } else { 1 };
        let mut rows = vec![
            json!({"id":"8701","activeType":17,"nameOne":"湿画法现场示范","status":current,
                "startTime":t-300_000,"endTime":t+2_700_000,
                "url":if self.change.load(SeqCst){"https://zhibo.chaoxing.com/80000002"}else{"https://zhibo.chaoxing.com/80000001"}}),
            json!({"id":"8702","activeType":56,"nameOne":"作品讲评与答疑","status":current,
                "startTime":t-240_000,"endTime":t+2_100_000,"url":"https://invalid.example/?private=demo"}),
            json!({"id":"8704","activeType":40,"nameOne":"水彩课件与构图","status":current,
                "startTime":t-420_000,"endTime":t+2_700_000}),
            json!({"id":"8705","activeType":51,"nameOne":"色轮同步讲解","status":current,
                "startTime":t-480_000,"endTime":t+2_100_000,"url":"https://x.chaoxing.com/AXLQZ"}),
        ];
        if upcoming {
            rows.push(
                json!({"id":"8703","activeType":51,"nameOne":"光影关系与色温","status":0,
                "startTime":t+86_400_000,"endTime":t+89_100_000}),
            );
        }
        rows
    }
    pub(super) fn live_detail(&self, req: &Request) -> Result<String> {
        let args = req
            .url()
            .query_pairs()
            .into_owned()
            .collect::<std::collections::BTreeMap<_, _>>();
        require(
            req.method() == "GET"
                && req.url().host_str() == Some("mooc1-2.chaoxing.com")
                && json!(args)
                    == json!({"liveid":"1010000000000099","userid":self.uid.to_string(),
                "courseid":"11","clazzid":"21","knowledgeid":"102","jobid":"live-1010000000000099","ut":"s"}),
            "BAD_TARGET",
            "直播请求未匹配演示章节。",
        )?;
        Ok(json!({"status":true,"userid":self.uid,"temp":{"data":{
            "liveId":"1010000000000099","title":"水彩写生示范","duration":2700,
            "liveStatus":4,"ifReview":i32::from(self.change.load(SeqCst)),
            "playbackTimelong":if self.uid==101{810000}else{0},
            "percentValue":if self.uid==101{30}else{0},
            "viewUrl":"private-demo-player","streamName":"private-demo-stream"
        }}})
        .to_string())
    }
}
