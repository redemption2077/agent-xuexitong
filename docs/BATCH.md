# 跨账号查询与批量确认

按[多账号与切换](ACCOUNTS.md)添加账号，再用 `accounts` 核对本机账号编号、别名和登录身份。每项都要填写 `account_id`、`tool` 和 `args`，即使工具没有参数也要写 `"args": {}`。每批 1–20 项，允许跨账号、跨课程和跨活动，顺序由调用方决定。批量操作不会切换当前账号，也不会自动选择所有账号。

| 用途 | CLI | MCP | 参数 |
| --- | --- | --- | --- |
| 查询 | `axxt batch-read` | `ax_batch_read` | `items` |
| 预览整批写入 | `axxt batch-prepare` | `ax_batch_prepare` | `items` |
| 确认一次 | `axxt batch-confirm` | `ax_batch_confirm` | `batch_id`、`target` |
| 取消待确认批次 | `axxt batch-cancel` | `ax_batch_cancel` | `batch_id` |
| 查看回执 | `axxt batch-status` | `ax_batch_status` | 可选 `batch_id`，省略时列出最近批次 |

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

- 课堂和课程查询包括 `courses`、`term`、`classroom`、`activities`、`attendance`、`checkin_info`、`poll`、`class_quiz`、`rating`、`buzz`、`pick`、`discussion`、`group_task`。
- 学习和消息查询包括 `schedule`、`brief`、`notices`、`announcements`、`exams`、`mistakes`、`homework`、`deadlines`、`grades`、`materials`、`drive`、`chapters`、`tasks`、`progress`。支持聊天的平台还可使用 `chats`、`messages`。
- 账号和本机查询包括 `status`、`profile`、`places`、`inbox`。
- 写入预览包括 `prepare_checkin`（签到或签退）、`prepare_poll`（投票或问卷）、`prepare_class_quiz`、`prepare_rating`、`prepare_buzz`、`prepare_discussion`、`prepare_homework`、`prepare_quiz`、`prepare_group_submit`。同一账号的相同目标、同一小组的共同提交，在一个批次中只能出现一次。

每项的 `args` 沿用单项工具定义，不能再次指定 `account_id`。嵌套批次、直接 `confirm`、登录或账号管理、任意命令、文件下载和考试操作均不接受。若工具类型或参数格式不符合要求，整份请求会在执行第一项前被拒绝。

## 如何看结果

- `items[index]` 保留输入顺序，`index` 从 0 开始。查询结果在 `result`，错误在 `error`。有漏查时 `complete=false`，查看各项的 `errors` 和 `next_offset`。全部查询失败时返回 `BATCH_FAILED` 和逐项原因。
- 预览全部成功才返回 `status=pending` 和整批 `target`。任一项预览失败，其他已生成项会取消。新预览可使旧的同目标单项预览失效。
- `expires_at` 是 Unix 秒，取各项最早的失效时间，整批最多十分钟。抢答、二维码和短期定位可能更早过期。确认前会核对登录会话、账号别名、项目顺序和内容。任一预览已被替换或失效时，整批不会开始。
- 确认后按顺序逐项执行，已发送的操作无法回滚。只有 `verified` 表示平台记录已核实，`accepted` 仅表示已受理，例如草稿暂存。`completed` 表示各项都已受理或核实。已知的 `rejected`、`stale`、`failed` 会单独标明，其余独立项目仍可继续。整批部分成功时返回 `BATCH_PARTIAL`。
- 遇到 `uncertain` 会立刻停止后续项目并标记为 `skipped`。断线后只查 `batch_status` 和对应账号的 `actions`，再核对平台记录，切勿重发。中断的批次不会自动恢复。即使 `ok=false`，也要查看 `data.items` 中保留的回执。
- 批次记录仅保存账号编号、工具名、时间、状态，以及待确认期间需要的票据和校验摘要。单项待执行内容沿用各账号的私有操作记录。状态查询不返回正文或确认目标。丢失完整预览时请取消并重新预览。最多保留 20 个待确认批次，已结束批次在后续写入时清理到最近七天、最多 30 条。
