# 跨账号查询与批量确认

按[多账号与切换](ACCOUNTS.md)添加账号，再用 `accounts` 核对本机账号编号、别名和登录身份。每项都要填写 `account_id`、`tool` 和 `args`，即使工具没有参数也要写 `"args": {}`。每批 1–20 项，允许跨账号、跨课程和跨活动，顺序由调用方决定。批量操作不会切换当前账号，也不会自动选择所有账号。

| 用途 | CLI | MCP | 参数 |
| --- | --- | --- | --- |
| 查询 | `axxt batch-read` | `ax_batch_read` | `items` |
| 预览整批写入 | `axxt batch-prepare` | `ax_batch_prepare` | `items` |
| 确认一次 | `axxt batch-confirm` | `ax_batch_confirm` | `batch_id`、`target` |
| 取消待确认批次 | `axxt batch-cancel` | `ax_batch_cancel` | `batch_id` |
| 查看回执 | `axxt batch-status` | `ax_batch_status` | 可选 `batch_id`，省略时列出最近批次 |
| 列出或打开常用查询 | `axxt batch-templates` | `ax_batch_templates` | 省略 `template_id` 列出摘要，指定后读取条件 |
| 保存常用查询 | `axxt batch-template-save` | `ax_batch_template_save` | `name`、`items`，覆盖时另传 `template_id`、`revision` |
| 移除常用查询 | `axxt batch-template-remove` | `ax_batch_template_remove` | `template_id`、`revision` 和完整的 `name` |

## 在界面编排清单

「批量操作」保留课程、课堂、考勤、签到与投票的快捷流程。快捷查询完成后，可选择「编辑查询清单」载入原始条件，按需修改或保存为常用查询。要在同一批次安排不同任务，请从顶部选择「自定义查询」或「自定义提交」。两类清单彼此独立。

1. 点「添加查询任务」，明确选择执行账号和操作。可以按中文名称或工具名搜索。课程、活动、章节、作业、会话等编号可从所选账号的列表中选取，日期、开关、范围和选项按工具要求填写。
2. 在清单上编辑、上移、下移或移除任务。「复制到其他账号」默认不勾选任何人。只读副本不会带上旧结果、聊天定位、精确坐标开关或原账号专属的文件标识。需要补选的副本会标为「待核对」。
3. 选择「查询全部」后，每项单独显示结果。发现错误可「重查此项」或「只重查失败项」，其他项目保留原结果。部分结果要继续核对分页和漏查范围。有下一页时可点「追加下一页」新增一项，再点「查询此项」只读取新增部分。
4. 提交清单要先读取每一项的要求。作业和章节测验会单独提示打开作答页可能开始计时。复制提交任务只复制操作与课程、目标编号，目标账号必须重新读取要求、确认参与权限并单独填写。不会跨账号复制答案、正文、签到码、照片、位置、附件或题目版本。
5. 「生成批量预览」出现错误时可以修改失败项，其他填写内容仍在当前页。完整预览中逐项勾选后才能确认。若要改内容，选「取消并修改」先使原批次失效。页面关闭或刷新后不恢复答卷或确认权限。发出确认后若连接中断，请核对批次状态，不要重新提交。

## 保存与复用只读条件

点击「保存常用查询」之前核对账号和筛选条件。模板保存在运行主机的私有 `batch-templates.json`，同一主机的已授权操作端可以查看。最多 40 份，每份 1–20 项、32 KiB。只保存名称、版本、账号编号、工具和查询参数。不会保存查询结果、提交草稿或确认票据。不要把敏感内容放到名称或关键词里。临时游标、考试定位键、长令牌、包含凭据的文本和精确坐标请求只适合单次使用。

在离线演示会话中，可将下列参数传给 `ax_batch_template_save`。

```json
{
  "name":"上课前查看",
  "items":[
    {"account_id":"primary","tool":"schedule","args":{"view":"today"}},
    {"account_id":"demo2","tool":"deadlines","args":{"limit":5}}
  ]
}
```

用 `ax_batch_templates` 列出摘要，再用同一工具加 `template_id` 读取清单。加载本身不执行查询。核对本人授权的账号和条件后，将返回的 `items` 原样传入 `ax_batch_read`。覆盖或移除时必须带最新版本，旧版本会被拒绝。账号已被移除时，界面要求重新选择或移除该项，不会改用当前账号。只读服务可以查看模板和执行经授权的读取，不能保存或删除模板。

## 用两个离线演示账号走一遍

启动 `axxt demo mcp`，在同一次 MCP 会话中操作。示例账号 `primary`、`demo2` 和课程 `11:21` 只用于演示。执行普通 CLI 命令时使用本机数据，参与实际操作的每个账号都需要本人授权。

先向 `ax_batch_read` 传入以下参数，确认一人的现场要求和另一人的投票选项。子工具使用原名，不加 `ax_` 前缀。

```json
{
  "items": [
    {"account_id":"primary","tool":"checkin_info","args":{"course":"11:21","activity_id":"50"}},
    {"account_id":"demo2","tool":"poll","args":{"course":"11:21","activity_id":"60"}}
  ]
}
```

再向 `ax_batch_prepare` 传入以下参数。投票可额外指定刚才同一账号读到的 `revision`，随堂练习、课堂讨论和分组提交必须带各自的最新版本。

```json
{
  "items": [
    {"account_id":"primary","tool":"prepare_checkin","args":{"course":"11:21","activity_id":"50"}},
    {"account_id":"demo2","tool":"prepare_poll","args":{"course":"11:21","activity_id":"60","answers":{"12":"B"}}}
  ]
}
```

查看每一项的 `preview`。其中 `account_id`、`account_name`、`account` 分别是本机编号、别名和平台姓名，`target` 标明课程、班级及具体对象，`action` 和内层 `preview` 给出操作、正文、选择、附件或现场要求。涉及现场核验时须本人完成。作业或测验预览可能打开作答页，平台可能记录开始时间。

确认整批明细后，向 `ax_batch_confirm` 原样传入预览最外层的两个值。不要把任一单项的 `target` 作为整批目标。确认请求不能修改清单、补项或重新上传答案。

```json
{"batch_id":"从 data.batch_id 复制","target":"从 data.target 完整复制"}
```

需要修改时，先向 `ax_batch_cancel` 传入 `{"batch_id":"原批次编号"}`，再生成新预览。CLI 参数采用连字符，例如 `axxt batch-status --batch-id "$batch_id"`。传递大段内容时，`axxt batch-prepare --items -` 从标准输入读取 JSON **数组**，不需要再套 `items` 对象。

## 允许的子工具

准确列表以当前主机 `axxt batch-read --help` 和 `axxt batch-prepare --help` 返回的 `items.items.properties.tool.enum` 为准。界面读取这两个列表，并按客户端实际权限显示。

| 查询范围 | 可选子工具 |
| --- | --- |
| 账号与课表 | `status`、`profile`、`courses`、`term`、`schedule`、`brief`、`agenda`、`planner_events`、`planner_reminders` |
| 课程与任务点 | `course_library`、`course_info`、`course_forum`、`course_graph`、`chapters`、`tasks`、`progress`、`study_plans`、`study_plan_chapter`、`materials` |
| 课堂与直播 | `classroom`、`activities`、`attendance`、`checkin_info`、`pick`、`buzz`、`rating`、`discussion`、`group_task`、`class_quiz`、`class_form`、`poll`、`ai_practice`、`live_classes`、`live_class` |
| 作业、考试与成绩 | `homework`、`deadlines`、`grades`、`work_review`、`peer_reviews`、`exams`、`exam_result`、`mistakes`、`review_set`、`course_insights`、`learning_records`、`class_points`、`score_distribution` |
| 通知与消息 | `notices`、`notice_inbox`、`notice_reminders`、`announcements`、`course_bulletins`、`chats`、`messages`、`chat_group`、`message_search`、`message_receipt`、`message_bookmarks` |
| 文件、笔记与本机记录 | `drive`、`drive_search`、`drive_trash`、`drive_quota`、`offline_files`、`offline_bookmarks`、`notes`、`cloud_notebooks`、`cloud_notes`、`bookshelf`、`places`、`inbox` |

可批量预览 `prepare_checkin`（签到或签退）、`prepare_poll`（投票或问卷）、`prepare_class_quiz`、`prepare_class_form`、`prepare_rating`、`prepare_buzz`、`prepare_discussion`、`prepare_homework`、`prepare_quiz`、`prepare_group_submit`。同一账号的相同目标、同一小组的共同提交，在一个批次中只能出现一次。

每项的 `args` 沿用单项工具定义，不能再次指定 `account_id`。作业和章节测验均须传入对应账号刚读到的 `revision`，不可跨账号复用。嵌套批次、直接 `confirm`、登录或账号管理、任意命令、文件下载及独立考试的开考、答题、交卷均不接受。若工具类型或参数格式不符合要求，整份请求会在执行第一项前被拒绝。

## 如何看结果

- `items[index]` 保留输入顺序，`index` 从 0 开始。查询结果在 `result`，错误在 `error`。有漏查时 `complete=false`，查看各项的 `errors` 和 `next_offset`。全部查询失败时返回 `BATCH_FAILED` 和逐项原因。
- 预览全部成功才返回 `status=pending` 和整批 `target`。任一项预览失败，其他已生成项会取消。新预览可使旧的同目标单项预览失效。
- `expires_at` 是 Unix 秒，取各项最早的失效时间，整批最多十分钟。抢答、二维码和短期定位可能更早过期。确认前会核对登录会话、账号别名、项目顺序和内容。任一预览已被替换或失效时，整批不会开始。
- 确认后按顺序逐项执行，已发送的操作无法回滚。`completed` 表示各项均已处理。对作业和章节测验，`accepted` 仅表示暂存已受理，`recorded` 表示平台记录了交卷，`verified` 才表示逐项核对一致。见[回执字段](COURSEWORK.md#作业与章节测验回执)。已知的 `rejected`、`stale`、`failed` 会单独标明，其余独立项目仍可继续。整批部分成功时返回 `BATCH_PARTIAL`。
- 遇到 `uncertain` 会立刻停止后续项目并标记为 `skipped`。断线后只查 `batch_status` 和对应账号的 `actions`，再核对平台记录，切勿重发。中断的批次不会自动恢复。即使 `ok=false`，也要查看 `data.items` 中保留的回执。
- 批次记录仅保存账号编号、工具名、时间、状态，以及待确认期间需要的票据和校验摘要。单项待执行内容沿用各账号的私有操作记录。状态查询不返回正文或确认目标。丢失完整预览时请取消并重新预览。最多保留 20 个待确认批次，已结束批次在后续写入时清理到最近七天、最多 30 条。


## 离线复验

用 `cargo test --locked --offline -p axxt-core batch` 检查 Rust 核心和模板。构建桌面程序后运行 `node scripts/test-batch-templates-mcp.cjs` 检查 stdio MCP。用 `node scripts/test-batch-planner-ui.cjs` 和 `node scripts/test-accounts-ui.cjs` 检查自定义清单、快捷模式和只读服务。自动化用合成账号和离线演示，不会向真实学习通提交。不同学校的开放条件和页面版本仍以实际平台为准。
