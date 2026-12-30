# 日程、待办与系统提醒

打开「日程与课表」查看本周时间轴，点某一天只看当天，再点一次恢复整段。通过「筛选」设置日期范围、课程、来源和关键词。「周课表」按教务周次翻页，原有的「导出日历」只导出学期课表。「本机事项」可以离线管理个人安排，使用已保存会话核对账号，无须验证平台在线状态。

## 哪些内容来自学习通

| 来源 | 时间含义 | 可以做什么 |
| --- | --- | --- |
| 课表 | 当前学期内的上课和下课时间 | 查看教师、地点、节次，按周或日期浏览 |
| 作业 | 未交作业的截止时间 | 查看要求。只有作答入口时列入日期待定，不擅自打开作答页 |
| 考试 | 平台列出的可作答窗口和限时 | 只读考试安排，不进入试卷。仅在窗口长度等于限时时当作固定占用 |
| 课堂活动 | 签到、随堂练习、投票等优先展示截止点。直播、同步课堂、超星课堂、腾讯会议优先展示开始与结束 | 查看课堂或直播详情。开放状态不代表本人参与结果 |
| 本机 | 个人日程、待办、自排课、从 .ics 导入的独立副本 | 新建、修改、删除、设定提醒、标记完成。不会写回学习通 |

在平台项目详情中点击「添加本机提醒」可复制标题和时间。复制后平台改期不会自动更改这份个人记录。没有核实到可靠的官方个人日程修改流程，此版本不提供平台侧日程增删改。

**范围与冲突。** 日期按北京时间 UTC+08 处理，首尾日期均计入。时间段采用前闭后开，相邻两节课不冲突。交叠明细分别标记固定时段重叠、截止点落在其他安排内和考试窗口交叠。考试窗口交叠时可以另选可用时间。勾选「不占用时间」的记录、已完成事项和已关闭活动不参与冲突检查。

课表优先采用班级编号。缺少编号时仅在课程名唯一匹配、教师信息无矛盾时关联。按课程筛选会排除无法确认归属的考试或课程，结果中会说明缺口。跨学期日期、未解析行、课表缺少节次时间、作业只有作答入口及未读完的课程批次也会标出。平台时间未知的项目单列，不能据此推断没有截止日期。

## CLI 与 MCP

普通工具可显式指定 `--account-id` 或 `account_id`。命令示例使用演示编号，操作本人账号时换成实际日期和 `courses` 返回的课程编号。CLI 直接使用运行主机的当前配置。离线演示可在 `axxt demo mcp` 的同一次会话中依次调用下表工具。

| CLI | MCP | 用途 |
| --- | --- | --- |
| `axxt agenda` | `ax_agenda` | 综合日程。默认从今天起七天，最多 92 天 |
| `axxt schedule` | `ax_schedule` | 当前周、指定周、今天或下一节课 |
| `axxt planner-events` | `ax_planner_events` | 本机事项。日期留空查看全部 |
| `axxt planner-save` | `ax_planner_save` | 新建或完整修改本机事项 |
| `axxt planner-mark` | `ax_planner_mark` | 标记完成、重新打开、延后或关闭提醒 |
| `axxt planner-remove` | `ax_planner_remove` | 以编号、当前版本和完整标题删除本机单项 |
| `axxt planner-reminders` | `ax_planner_reminders` | 已到期、未来提醒及各自总数。默认未来 24 小时 |
| `axxt planner-alerts` | `ax_planner_alerts` | 本机日程与通知中心的提醒时刻摘要。无法开启设备通知 |
| `axxt planner-import` | `ax_planner_import` | 预览并导入 iCalendar 文本 |
| `axxt planner-export` | `ax_planner_export` | 离线导出个人事项和提醒 |
| `axxt export-agenda` | `ax_export_agenda` | 导出本次综合查询范围，可传 `alarm_minutes` 给平台事项设置日历提醒 |

```sh
axxt agenda --from 2028-03-06 --to 2028-03-12 --course 11:21
axxt agenda --sources '["homework","exam","activity"]' --limit 10
axxt planner-save --event '{"title":"小组讨论","start":"2028-03-07T14:00","end":"2028-03-07T15:30","location":"自习室","reminder_minutes":15}'
axxt planner-save --event '{"title":"双周实验课","kind":"lesson","start":"2028-03-08T08:15","end":"2028-03-08T10:00","course":"11:21"}' --repeat-count 8 --interval-weeks 2
axxt planner-save --event '{"title":"归还图书","kind":"todo"}'
axxt planner-events --query 讨论
axxt planner-mark --id "$id" --revision "$revision" --action snooze --minutes 10
axxt planner-export
```

- `sources` 可选 `lesson`、`homework`、`exam`、`activity`、`local`。课表与考试按时间筛选，跨课程作业和课堂按所选学期分页，每批默认 10 门，最多 30 门。用 `next_offset` 继续下一批。不同批次可能重复包含课表、考试和本机事项，合并时按 `id` 去重。冲突只覆盖本次返回的项目。检查 `complete`、`errors`、`undated` 和 `coverage`。综合查询最多显示 2400 项、240 对冲突明细。
- `planner_save` 返回 `items`。修改时带回当前 `id` 和 `revision`，并传入完整的 `event`。修改成功后使用新版本。按周生成时每次为独立事项，支持每隔 1–4 周一次，含首次最多 52 次。
- `event.kind` 可选 `event`、`todo`、`lesson`。未定日期的待办省略时间和提醒。全天日程使用 `all_day: true` 和日期，API 的结束日期是最后一天的次日，界面可直接选最后一天。提醒用 `reminder_minutes`，0 表示准时，最多提前 30 天。
- `planner_mark` 的 `action` 可选 `done`、`reopen`、`snooze`、`dismiss`、`restore`。延后从当前时间算起，最多七天。完成和关闭提醒会停止后续提醒。用 `restore` 恢复关闭前的原定提醒。修改时间或提前量可重新设置该提醒。

## 日历文件

选择「导入 .ics」，核对账号、每项内容、新增数和跳过原因，再确认导入。MCP 先传 `{"calendar":{"text":"文件正文"}}`，得到 `state=preview` 后，在十分钟内用同一账号提交完全相同的 `calendar`、`target` 和 `issued_at`。文件、登录会话或原日程发生变化时重新预览。重复内容与已有 UID 均跳过，已修改的本机事项不会被同 UID 覆盖。不会回复邀请、下载附件、执行脚本或请求外部链接。

支持 UTF-8 iCalendar 2.0，单文件最多 256 KiB、展开后最多 500 项。处理 `VEVENT`、简单 `VTODO`、全天日期、UTC、固定北京时间和无时区的浮动时间。无时区按北京时间解释。支持明确结束日期或次数的日、周重复，周重复可选星期和间隔，支持 `EXDATE`。仅导入一个相对开始时间的 `DISPLAY` 提醒。复杂时区、无限重复、月年规则、例外实例等会提示跳过。导入后均为独立副本，日历往返不能保留所有外部属性。

CLI 默认写入当前账号的下载目录并登记到离线资料，不覆盖已有文件。原生客户端可选择「保存到离线资料 → 查看离线资料 → 导出原件」使用系统选择器。浏览器可直接下载。导出文件含个人标题、地点、教师和备注，请妥善保管。个人事项存于当前账号的私有 `planner.json`，最多 1000 项、2 MiB。退出登录会保留此文件。删除最后一项时清除文件。凭据加密不会加密这份个人日程。

## 系统提醒

从「日程与课表 → 提醒 → 系统提醒」或「通知 → 本机提醒 → 系统提醒」进入。默认关闭，选择个人日程、通知中心里本人设定的稍后提醒，或同时选择两者，点击「确认开启」后才可能出现权限请求。关闭可以撤销这里登记的提醒，系统授权需在系统设置中管理。离线演示只提供模拟操作。

- 只为已设时间的本机提醒排期，无远端推送、后台轮询服务或额外的学习通请求。系统通知仅显示类别和通用提示。未来七天内优先安排最近 32 个时刻，同类同一秒合并。客户端打开时、记录变更后、回到前台及开启后页面可见期间每分钟重新核对。排期范围外的新事项需要再次打开客户端刷新。
- macOS、iOS 使用系统本地通知。Android 使用非精确闹钟，无常驻服务和精确闹钟权限。系统省电、设备重启、强制停止应用和通知权限均可能影响投递。Android 重启后请重新打开客户端。浏览器仅在支持通知的安全上下文中、当前标签页仍打开时尝试提醒，休眠或关闭页面可能导致错过。
- 在本页切换账号或退出当前账号时撤销排期，重新登录后需再次开启。若在客户端关闭时从其他进程修改本机数据，先前已交给设备的提醒可能继续显示通用提示，直到重新打开并核对。通知中心「开启本页提醒」单独控制平台收件箱的前台检查，与系统本地提醒相互独立。

## 依据与验证边界

时间轴复用本项目的 [课表](../crates/core/src/schedule.rs)、[作业](../crates/core/src/work.rs)、[考试安排](../crates/core/src/feeds.rs)和[课堂活动](../crates/core/src/classroom/mod.rs)只读适配器。原有协议参考见[来源与致谢](../THIRD_PARTY.md)，包括 [DanMo661/xuexitong-cli 的课表与作业查询](https://github.com/DanMo661/xuexitong-cli/tree/5ca08d64f6c09264da4de23a8e749209fe4b19dd)。没有从外部项目移植代码。

日历交换依据 [RFC 5545 的行折叠](https://www.rfc-editor.org/rfc/rfc5545.html#section-3.1)、[事件边界](https://www.rfc-editor.org/rfc/rfc5545.html#section-3.6.1)、[重复规则](https://www.rfc-editor.org/rfc/rfc5545.html#section-3.8.5.3)和[提醒](https://www.rfc-editor.org/rfc/rfc5545.html#section-3.6.6)实现上述子集。通知能力参照 [Apple 本地通知](https://developer.apple.com/documentation/usernotifications/scheduling-a-notification-locally-from-your-app)、[Android 通知权限](https://developer.android.com/develop/ui/compose/notifications/notification-permission)、[Android 闹钟调度](https://developer.android.com/develop/background-work/services/alarms)和 [MDN 浏览器通知](https://developer.mozilla.org/en-US/docs/Web/API/Notifications_API/Using_the_Notifications_API)。

离线复验使用 `cargo test --locked --offline -p axxt-core planner::`、`node scripts/test-local-alerts.cjs`。构建桌面程序后用 `node scripts/test-planner-ui.cjs` 操作桌面及窄屏演示。使用合成账号、模拟服务器和通知替身，未登录真人账号，未在真实设备申请通知权限或验证实际投递。
