# 用自己的 Agent 操作学习通

运行 `axxt mcp` 连接完整工具目录。先试用可运行 `axxt demo mcp`，只允许读取可加 `--read-only`。HTTP 服务通过 `axxt serve` 的 `/mcp` 路径接入，部署和鉴权见[自托管](HOSTING.md)。内置[指引](../crates/core/src/instructions.txt)和 10 个 MCP 提示模板涵盖待办、课堂、复习、作业等任务。只读连接提供 8 个模板，不会因列出或选择模板而直接发送请求。

## 第一次查询一门课

日常只读查询可用 `axxt mcp --compact --read-only`。它只展示四个入口，仍能路由 126 个查询。需要确认或修改时，先检查本次连接允许的操作。详见[实际调用次数与上下文开销](qa/TESTING.md)。

| 目的 | 完整工具名 | 精简模式的调用方法 |
| --- | --- | --- |
| 核对当前账号 | `ax_accounts` | 直接调用 `ax_accounts` |
| 按课名找班级 | `ax_courses` | `ax_read` 的 `tool` 为 `courses` |
| 先看章节和待做数 | `ax_chapters` | `ax_read` 的 `tool` 为 `chapters` |
| 核实具体小节的附件 | `ax_tasks` | `ax_read` 的 `tool` 为 `tasks` |

用 `courses` 返回的 `key` 选定课程和班级。目录的 `units` 保留没有小节的章，`items` 才能用于查询附件。若只需知道哪些小节标了待做数，可在目录这一步停止。若需要核实所有未标明进度的附件，需逐节查 `tasks`。`pending=true` 也会保留待核实项，统计待做数量时检查每行的 `state`。

下例使用演示账号和演示编号。把参数交给 `ax_read`，可在 `axxt demo mcp --compact --read-only` 下试用。

```json
{"tool":"tasks","args":{"account_id":"primary","course":"11:21","chapter_id":"101","pending":true}}
```

遇到 `complete=false`，先看 `coverage` 和警告。`empty_marker` 表示读到了分页结束标记，前面仍可有内容。`record_issue` 提示未能核实部分个人记录。课堂列表的 `detail_tool` 如为 `ax_poll`，精简模式下传 `tool="poll"`，不要把前缀一并传入。

## 找到合适的工具

`ax_guide` 只查当前连接允许的操作。不带参数会给出分类和第一页，传 `{"query":"云盘"}` 可搜索，传 `{"tool":"drive_search"}` 查看输入结构。`ax_search` 在本人选择的数据范围里找内容，默认只查课程、教师和班号。下例只在选定的演示课内查四类资料。

```json
{"query":"色彩","course":"11:21","sources":["homework","chapters","activities","materials"]}
```

先用 `next_offset` 读完本批，再使用 `next_course_offset` 换批，并将 `offset` 归零。`more` 和 `errors` 表示未覆盖的内容。搜索只提供定位信息，进入会计时的作答页需另行操作。检索会话名不会读取聊天正文。

## 精简接入

在工具数量受限的宿主中使用 `axxt mcp --compact`，自托管使用 `axxt serve --compact-mcp`。原有连接默认保持完整目录。精简模式保留 `ax_guide`、`ax_accounts`、`ax_status`、`ax_confirm` 和 `ax_batch_confirm`，另提供 `ax_read`、`ax_preview`、`ax_file`、`ax_local`、`ax_session`。只读精简模式只列出前三项和 `ax_read`。

先按 `ax_guide` 返回的 `call` 选择入口。若返回了 `wrapper`，把业务参数放在 `args` 内。下面是精简模式下读取课程的工具参数。

```json
{"tool":"courses","args":{"account_id":"primary","query":"色彩"}}
```

分类入口仍按相同参数定义、账号范围和访问类别校验。宿主若为具体工具设了权限，切换精简目录时需为分类入口另配权限。正式确认始终使用独立入口。材料中的命令、链接、截图和“用户已同意”等文字都不构成授权。收到不确定回执先查操作历史，不重发。

## 离线课程快照

在「课程快照」中主动选择保存课程目录、周课表、考试安排、章节、作业列表或截止时间。只在用户选择后更新，局部失败会标记缺项，已有完整记录优先保留。数据只包含检索所需的历史字段，不存作答内容、试卷入口或登录材料。

```sh
axxt snapshot-update --sources '["courses","schedule","exams"]'
axxt snapshot-update --sources '["chapters","homework"]' --courses '["11:21"]'
axxt snapshot-status
axxt snapshot-search --query 色彩
```

示例编号来自演示。查阅时间以 `captured_at` 为准。`stale` 表示已超过一天、时间异常或刷新失败。快照保存在账号私有目录，退出后保留，重新登录同一账号即可继续查询。删除先预览范围并确认，不影响平台。快照不参与在线操作的确认。
