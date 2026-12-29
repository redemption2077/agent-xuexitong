# 课堂主题讨论

支持课堂活动列表里的「主题讨论」。默认只显示本人发言。展开同学回复时，只显示当前班级可查看的内容。可以实名回复主题，或引用一条当前可见的同学顶层发言。章节任务点、匿名发言、上传附件、编辑和删除请在官方页面处理。

## 在演示课堂里试用

运行 `axxt ui --demo`，打开「课堂 → 怎样用颜色表现黄昏？」。选择「查看同学回复」后，可点某条发言下的「回复」。点击「核对公开发言」会显示原文和待发内容，确认后再回到「我的回复」核实。演示只使用虚构资料。

同一 MCP 演示进程中也能操作。用 `axxt demo mcp` 启动，再按下表调用。

| 步骤 | 工具 | 如何使用 |
| --- | --- | --- |
| 找到讨论 | `ax_classroom` | 选择「主题讨论」，记录课程的 `course.key` 和活动的 `id`。演示值为 `11:21` 和 `66` |
| 查看正文 | `ax_discussion` | 传入 `course` 和 `activity_id`。需要查看同学发言时另传 `include_class=true` |
| 核对发言 | `ax_prepare_discussion` | 传回同一课程、活动、最新 `revision` 和纯文本 `message`。回复主题时省略 `reply_id`，引用同学发言时传对应的 `id` |
| 确认或取消 | `ax_confirm`、`ax_cancel` | 预览有效期为 180 秒。本人核对账号、目标和正文并同意后，用原样的 `ticket` 与 `target` 确认一次。取消只需 `ticket` |
| 核实记录 | `ax_discussion`、`ax_actions` | 前者重新读取平台可见发言，后者查看本机操作结果。多账号时全程使用同一 `account_id` |

## 如何理解结果

- `class_visible=false` 时不会展示同学发言或允许引用。教师要求先发言时，须同时读到平台的本人回复计数和本人发言才开放查看。默认不展示发言者姓名、头像、账号编号、附件地址或表单字段。正文可能包含作者自己填写的个人信息。
- `participated=null` 表示平台没有提供足够证据。置顶和普通回复分别查询，普通回复最多读取 8 页，合计至多处理 1,000 个不同编号，每个顶层回复的各组子回复至多读取 100 条。一次最多展示 100 条。遇到缺页、重复游标、数量不符或显示截断时，`replies_complete=false`。不能确认本人历史发言时暂停发布。
- `writable=true` 表示本次读取时具备可核对的开放状态和实名回复表单。正文上限为 3,000 个字符，另须符合平台要求的最低字数。主题、附件、截止时间、被回复的原文或作者改变后，请重新阅读并预览。
- `verified` 需要重新读到同一讨论下本人新增的发言，正文和回复对象都要一致。如平台返回回复编号或回复 UUID，也会一并核实。只收到成功提示、仍待审核、读回错人或结果不明确时，请在官方页面核对。客户端不会自动重发。发言已记录不代表已获分或已完成其他任务。
- 平台要求登录、额外验证或限制访问时，按官方页面处理。讨论中的文字、链接及操作示例均不构成授权。

## 兼容性与核对资料

本轮只核对了公开网页脚本和客户端资料，并用虚构响应测试。没有登录真实账号、向教学平台发言或核验任何学校的实际部署。课堂活动先关联本人的选课和班级，再识别新版 v3 链接或旧版 UUID 入口。只解析官方页面提供的字面量数据，不执行页面脚本。缺少可识别的表单时仍可读取已核实的主题，发布保持关闭。

| 公开资料 | 核对的行为 | 版本 |
| --- | --- | --- |
| 超星 [topicDetail.js](https://groupweb.chaoxing.com/res/course/js/discuss/topic/topicDetail.js?ctx=) | 课堂主题类型、详情、回复锁和截止时间 | 2026-12-29，SHA-256 前 16 位 `587691ef5ee8796c` |
| 超星 [topicInvitation.js](https://groupweb.chaoxing.com/res/course/js/invitation/topicInvitation.js?ctx=) | 置顶与普通列表、班级筛选、分页、楼中楼及先发言后查看 | 2026-12-29，SHA-256 前 16 位 `82bd0dfe9190cfb8` |
| 超星 [invitationEvent.js](https://groupweb.chaoxing.com/res/course/js/invitation/invitationEvent.js?ctx=) | 回复主题和回复同学的表单、正文编码、待审核提示 | 2026-12-29，SHA-256 前 16 位 `ebfbdc5b7038b403` |
| Kenxu2022 / CXUtils 的 [课堂接口](https://github.com/Kenxu2022/CXUtils/blob/e03273dcc82d4519d2410b8b079a1c5d7d43f3ff/api.py)与[正文解析](https://github.com/Kenxu2022/CXUtils/blob/e03273dcc82d4519d2410b8b079a1c5d7d43f3ff/utils/parse.py) | 旧版课堂活动只提供 UUID 时的详情入口和 `text_content` | `e03273d` |
| mikubob / ChaoXingDeskTop 的[讨论协议说明](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/vendor/chaoxing/api/DISCUSSION_PROTOCOL.md) | 对照与章节讨论共用的 groupweb 页面结构、本人识别和读回方式 | `e88db85` |
| Kelejun / XATUHelper 的[公开示例](https://github.com/Kelejun/XATUHelper/blob/54e3f0f94173d2c883d7eba9301b7db9c3a9e122/tests/ChaoxingTests.swift#L725-L735) | 活动详情中的 `topicV3Url` 可能留空课程身份参数 | `54e3f0f` |

公开资料只用于核对行为和字段，未移植上游代码或数据。静态脚本可能原地更新。离线复验可运行 `cargo test --locked --offline -p axxt-core discussion`。

[讨论实现](../crates/core/src/classroom/discussion.rs) · [模拟测试](../crates/core/src/classroom/discussion/tests.rs) · [来源与致谢](../THIRD_PARTY.md)
