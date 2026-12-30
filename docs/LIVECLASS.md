# 学生端直播、回放与在线课堂

从侧栏或手机「更多」打开「直播与回放」，也可以从课程卡片进入。这一页合并本课的课堂活动和已开放的章节卡片。点击一场直播先看状态，核对账号和入口后，再决定是否打开官方窗口。

## 能看到什么

- 课堂活动包含直播、PPT 课堂、同步课堂、超星课堂和腾讯会议。活动显示「已结束」时，仍需到官方页面核对回看权限。发布人可以不开放回看。[天津工业大学学生手册](https://jd.tiangong.edu.cn/2024/0307/c5859a92272/page.htm)
- 章节直播可以是任务点，也可以是选学内容。平台提供数据时，详情展示回看权限、时长、本人已看时长、百分比和任务点状态。平台的观看记录可能延迟。即使播放到结尾，也要以任务点的独立状态为准。[河北医科大学学生操作说明](https://gschool.hebmu.edu.cn/resources/43/202409/1727339459935022302.pdf#page=3)
- 「速课与课件」汇总章节内标明为速课的语音图文卡片、PPT 课件和 PPT 课堂。速课和课件沿用章节原页。没有找到教师分享的观看地址时，PPT 课堂从本课活动列表进入。
- 「同页资料」列出直播卡片所在页的文档或图书，点击可单独核对该资源。「查找讲义」按名称在本课资料中搜索“讲义”。同页或同名资料与本场内容的关系由本人判断。
- 首页包含活动和第一批章节，继续翻页只读取后续章节。未开放的章节、读取失败的来源和尚未核对状态的场次都会单独提示。仅在聊天中发出的链接、校外会议室或没有直播标记的普通录像不会被自动归入这份列表。

## 教师分享与听讲

- **邀请码**　打开「直播与回放 → 打开分享」，输入教师明确提供的 4 至 5 位大写英文字母或数字邀请码，也可粘贴官方同步课堂观看网址。客户端将短地址解析到固定的听讲页，展示账号、分享类型和来源。确认后本人按官方提示接收课件与声音。[天津工业大学学生手册](https://jd.tiangong.edu.cn/2024/0307/c5859a92272/page.htm)和[南京邮电大学同步课堂说明](https://jwc.njupt.edu.cn/_upload/article/files/19/8b/c6e69d704dc598e1f0210630b64f/5a851356-2d8a-4a92-8ade-12ccf2a458a8.pdf#page=26)介绍了学生收听方式。
- **消息卡片**　原会话中获准查看的速课或网页卡片，如有可核实的官方入口，会显示核对按钮。再次读取原账号、原会话和原消息来核对卡片。普通文字链接不能触发操作。分享人身份和开课时间请本人确认，消息内容不构成授权。
- **直播间与速课**　只支持指定的超星观看页。查验入口不会请求该分享网址。只有确认打开后才会访问它。私有预览暂存待确认数据，操作历史、窗口状态及工具返回不包含原始分享入口或完整邀请码。移动端使用受限官方窗口，桌面端用独立窗口，访问可能留有平台记录。
- **教师端控制**　这里只接收教师发出的课堂分享。不会发起投屏、遥控翻页、自动连麦或代发提问。直播答疑、课堂邀请码失效或其他验证仍由本人在支持的官方页面或 App 内处理。

## 打开方式

| 详情中的入口 | 实际动作 |
| --- | --- |
| `room` | 官方直播活动或明确提供的分享房间。限 `https://zhibo.chaoxing.com/<数字>` |
| `sync` | `x.chaoxing.com/<邀请码>`、对应 HTTPS 短链接或 `https://x.chaoxing.com/course/begin?connectCode=<邀请码>`。只打开教师同步课堂听讲页 |
| `micro` | `https://appswh.chaoxing.com/vclass/page/view/<标识>` 或同一主机下的 `/screen/vclass/view/<标识>`。只接受 1 至 96 位英文字母、数字、下划线及短横线 |
| `chapter` | 打开官方章节对应的原始分页，保留课程、班级、章节和学生身份。由播放器处理播放、验证、控制和记录 |
| `activity_list` | 打开本课学生端活动列表。桌面端尝试将唯一匹配的活动滚动到可见位置，加入、调用外部客户端和设备授权由本人决定 |

所有分享页拒绝用户信息、额外查询参数、片段、伪造域名和附加路径。窗口核对最终地址，未能确认目标时停止。客户端不访问投屏控制接口。

平台明确显示尚未开始或禁止回看时，客户端不提供打开预览。状态无法解析时，保留原章节或活动列表供本人核实。课程、班级、任务或账号不一致时停止处理。需要专用客户端的在线教室仍由官方程序完成入会。[超星课堂学生端操作说明](https://jxkygzb.gingkoc.edu.cn/Upload/2025-09-11/0955587250.pdf#page=5)

桌面端只观察选定页面内唯一可见的播放器。可观察时，`window_status` 返回播放状态、当前播放位置、时长和字幕轨道语言及开启状态。跨站内嵌播放器、另开标签页及移动端的播放器控制和字幕请在官方窗口查看。客户端不读取字幕正文，不提取媒体链接，不下载直播内容，不模拟签到、观看时长或进度上报。打开页面本身可能产生平台访问记录。

## CLI 和 MCP

以下使用虚构的课程、活动和章节编号。CLI 通过 `axxt live-classes --help` 等命令查看参数。离线演示请运行 `axxt ui --demo` 或 `axxt demo mcp`。演示只核对入口，不打开真实平台。

| MCP 工具 | 参数与结果 |
| --- | --- |
| `ax_live_classes` | 传入 `course`。可按章节传 `offset`、`limit`（1–10），或只查一个 `chapter_id`。检查 `complete`、`next_offset`、`errors`、`locked_chapters` 及 `metadata_deferred`。每批最多补充 10 场章节直播的状态，额外场次可单独查询 |
| `ax_live_class` | 传入 `course` 和展开后的 `locator`。活动如 `{"course":"11:21","activity_id":"8701"}`，章节如 `{"course":"11:21","chapter_id":"102","page":1,"card_index":0}`。分页和卡片下标从零开始。返回本次详情和 `revision` |
| `ax_prepare_live_class` | 传上述同一组参数及刚读到的 `revision`。检查 `preview.session`、`preview.effect` 和账号。预览有效 120 秒 |
| `ax_prepare_shared_lesson` | 手动分享只传 `entry`，内容为邀请码或上表支持的链接。消息卡片则传原会话的 `chat_id`、`message_id`、原页 `before` 和 `ref`，其值取自 `cards[].lesson_ref`。两种来源互斥。先确认来源和页面用途，再按预览执行 |
| `ax_confirm`、`ax_cancel` | 仅在本人核对同意后原样提交 `ticket` 和 `target` 一次。取消只传 `ticket`。所有步骤使用同一 `account_id`。确认前再次核对课次、房间及权限 |
| `ax_window_status`、`ax_stop_window` | 桌面端当 `can_query_window=true` 时可用 `window_id` 查询或关闭窗口。课程详情也可找回同一账号、同一版本正在使用的 `active_window_id`。章节直播通过 `ax_live_class` 另查平台记录。手机在官方页面内操作 |

## 核对与复测

本轮只核对公开文档和客户端行为，并使用合成数据、离线浏览器和模拟移动窗口通信测试。没有登录真人账号、进入实际课堂、申请设备权限或核实任何学校的实际播放环境。不同学校的回放权限、域名、专用客户端和课件可用性可能不同。

| 参考资料与固定版本 | 核对内容 |
| --- | --- |
| [AneryCoft/course_helper · d9dc834](https://github.com/AneryCoft/course_helper/blob/d9dc834962dd72fac09d2efb944bf8643bf7c84e/lib/models/active.dart) | 活动类型 17、40、51、56、64，活动名称、状态和 URL 的语义 |
| [Kelejun/XATUHelper · 54e3f0f](https://github.com/Kelejun/XATUHelper/blob/54e3f0f94173d2c883d7eba9301b7db9c3a9e122/XatuHelper/Models/ChaoxingModels.swift#L36-L38) | 学生端本课活动页参数 |
| [Pybsama/Caochaoxing · d7e0bdd](https://github.com/Pybsama/Caochaoxing/blob/d7e0bdd6b93b416104f5757dfe5f3264fc5aa797/Sources/ChaoxingCore/Services/ChaoxingCourseStudyService.swift#L1121-L1156) | `live` 和 `insertlive` 卡片、旧编号转换及只读 `liveinfo` 的参数 |
| [ZhaoJun233/fuckCourse · 3c25144](https://github.com/ZhaoJun233/fuckCourse/blob/3c25144ce31e247056a2085790ac696eb834ebe0/docs/chaoxing-live.md) 与 [Pybsama 的状态模型](https://github.com/Pybsama/Caochaoxing/blob/d7e0bdd6b93b416104f5757dfe5f3264fc5aa797/Sources/ChaoxingCore/Models/ChaoxingCourseStudy.swift#L373-L397) | 区分直播状态和回看标志。`liveStatus=4` 时 `ifReview=0` 为允许，`1` 为不允许，其余值待核实 |
| [imfiiish/chaoxing · 11e8c09](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#L987-L1024) | 观看记录和时长单位 |
| [超星速课章节模块](https://mooc1.chaoxing.com/ananas/modules/zt/microCourse/index-pc.html) | 2026-12-29 读取的公开静态页面，SHA-256 前 16 位 `55fd62a865a16027`。核对章节内嵌卡片及 `vclass/page`、`screen/vclass` 两种路径 |
| [Sophomoresty/mediago · 145906e](https://github.com/Sophomoresty/mediago/blob/145906e57e5b1e37272cab7aa28deb9d42379ee8/internal/extractor/chaoxing/chaoxing_golden_test.go) | 只对照测试样例中的速课分享网页地址形式，没有复用其媒体处理方法 |
| [Kerxs/Lumi · dd7a2c1](https://github.com/Kerxs/Lumi/blob/dd7a2c18079d92c946a0eb302d38ef9a2e4a3840/rust/crates/xxt-core/src/manual.rs#L37) | 章节 `insertppt` 与文档课件的关系 |
| [Fr0zennnnnnnn/mooc-pilot · 510065b](https://github.com/Fr0zennnnnnnn/mooc-pilot/blob/510065be4942a27fcef5729dea269676a0412d2e/src/microcourse.py#L8) | 只核对章节附件类型名称 `microCourse`，不模拟进度或完成操作 |

以上仅作公开行为与字段对照，未复制上游源码、脚本或数据。离线复验使用下列命令，界面检查需已有 Playwright Core 和 Chrome。

```sh
cargo test --locked --offline -p axxt-core liveclass
cargo build --locked --offline -p axxt
node scripts/test-liveclass-mcp.cjs
node scripts/test-liveclass-ui.cjs
node scripts/test-messages-mcp.cjs
node scripts/test-messages-ui.cjs
```
