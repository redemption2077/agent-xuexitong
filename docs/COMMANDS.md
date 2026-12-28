# 命令与 MCP 工具

macOS 和 Linux 的 CLI 与 MCP 共用 57 个操作。参数后的 ∗ 表示必填。用 `axxt schema` 查看完整输入定义。

仅限终端的入口有 `login`、`mcp`、`demo mcp`、`ui`、`serve`、`access-key`、`health`、`import-session`、`schema`、`stage` 和 `reviewed`。配对和撤销在图形界面完成。

| CLI | MCP | 范围 | 参数 | 用途 |
| --- | --- | --- | --- | --- |
| `axxt actions` | `ax_actions` | 查询 | `--ticket` | 本机近 30 条操作记录。只读，不会重新发起操作。 |
| `axxt activities` | `ax_activities` | 查询 | `--course`∗ `--ongoing` | 查看课堂签到、随堂练习、讨论、投票等活动的编号、参与状态和时间。 |
| `axxt announcements` | `ax_announcements` | 查询 | `--course`∗ | 查询指定课程的公告。 |
| `axxt assignment` | `ax_assignment` | 预览或打开页面 | `--course`∗ `--open-form` `--work-id`∗ | 查看作业要求、题号、选项和附件。open_form 为真会打开作答页，可能记录开始时间。 |
| `axxt assignment-file` | `ax_assignment_file` | 本机文件 | `--course`∗ `--open-form` `--ref`∗ `--work-id`∗ | 按 assignment 返回的 ref 下载一份教师附件或题图。仅支持页面公开给本人的直链。 |
| `axxt brief` | `ax_brief` | 查询 | `--limit` `--offset` | 今日课程、近期未读通知和分批未交作业。部分来源失败时保留其他数据并返回原因。 |
| `axxt cancel` | `ax_cancel` | 本机状态 | `--ticket`∗ | 取消未执行的预览，不能撤回已发出的请求。 |
| `axxt cancel-transfer` | `ax_cancel_transfer` | 本机状态 | `--request-id`∗ | 取消自己发出的待处理文件请求。 |
| `axxt chapters` | `ax_chapters` | 查询 | `--course`∗ | 列出课程章节、章节编号和平台报告的完成进度。 |
| `axxt chats` | `ax_chats` | 查询 | `--query` `--unread` | 列出本人课程群与会话编号。读取会话列表，不逐个点击。 |
| `axxt checkin-info` | `ax_checkin_info` | 查询 | `--activity-id`∗ `--course`∗ | 查看指定签到的当前类型和现场要求，不发出签到请求。 |
| `axxt confirm` | `ax_confirm` | 执行操作 | `--target`∗ `--ticket`∗ | 实际执行一次。必须先展示预览并经本人同意，原样提供 ticket 和 target。未核实时不得重发。 |
| `axxt courses` | `ax_courses` | 查询 | `--query` | 课程列表，key 为课程编号和班号。后续命令优先使用 key，重名会停止。 |
| `axxt deadlines` | `ax_deadlines` | 查询 | `--course` `--limit` `--offset` | 未交作业截止时间。跨课程分批查询，明确返回失败课程、未知时间和下一页。 |
| `axxt devices` | `ax_devices` | 查询 | — | 列出已配对的手机和平板。配对和撤销只能由用户在设备界面完成。 |
| `axxt doctor` | `ax_doctor` | 查询 | — | 检查依赖、私有目录和可选浏览器，绝不显示会话内容。 |
| `axxt download` | `ax_download` | 本机文件 | `--course`∗ `--file-id`∗ `--folder` | 从指定课程和目录下载一个已列出的资料，返回本地路径、大小、SHA-256。 |
| `axxt drive` | `ax_drive` | 查询 | `--folder` | 列出个人云盘文件和子文件夹，使用返回的文件夹编号继续浏览。 |
| `axxt drive-download` | `ax_drive_download` | 本机文件 | `--file-id`∗ `--folder` | 下载本人云盘中小于 500 MiB 的单个文件，保存前检查长度。 |
| `axxt exam-paper` | `ax_exam_paper` | 查询 | `--window-id` | 读取已打开的考试窗口，返回当前可见题目、已填答案、剩余时间、答题卡和 revision。不会开考或翻页。不传 window_id 时查找当前考试。 |
| `axxt exams` | `ax_exams` | 查询 | `--query` | 查询考试安排、状态、已公布的成绩和 exam_key。仅查询列表，不进入考试。 |
| `axxt export-calendar` | `ax_export_calendar` | 本机文件 | — | 全学期课表保存为 iCalendar 文件，写入专用下载目录，不覆盖同名文件。 |
| `axxt grades` | `ax_grades` | 查询 | `--course`∗ `--limit` `--offset` | 读取已发布的作业分数。没有显示的分数保留为空，不作为零分。 |
| `axxt homework` | `ax_homework` | 查询 | `--course`∗ `--pending` | 查询指定班级作业，返回稳定 work_id。查看详情或作答请使用 work_id。 |
| `axxt inbox` | `ax_inbox` | 查询 | — | 列出用户用 axxt stage 选定的待交文件。不会读取个人目录或自动上传。 |
| `axxt login-poll` | `ax_login_poll` | 会话 | — | 检查一次用户扫码与手机确认状态。成功后验证并保存本机会话。 |
| `axxt login-qr` | `ax_login_qr` | 会话 | — | 在本人设备上申请临时登录二维码。向用户展示本地路径，绝不转发二维码。 |
| `axxt logout` | `ax_logout` | 会话 | — | 删除本机会话、选课偏好和操作记录，保留下载和待交文件。 |
| `axxt materials` | `ax_materials` | 查询 | `--course`∗ `--folder` `--search` | 列出指定目录的课程资料，folder 使用斜杠分隔的目录编号。搜索会下钻最多 30 个目录。 |
| `axxt messages` | `ax_messages` | 查询 | `--anchor` `--chat-id`∗ `--limit` `--query` `--radius` | 单个会话的最近消息，支持正文、发送人编号或卡片关键词检索，anchor 指定消息编号查看上下文。 |
| `axxt mistakes` | `ax_mistakes` | 查询 | `--course`∗ `--query` `--question-type` | 课程错题集，可按词与题型过滤。 |
| `axxt notices` | `ax_notices` | 查询 | `--keyword` `--limit` `--unread` | 最近的个人通知，支持未读及关键词过滤，最多检索近 100 条。 |
| `axxt poll` | `ax_poll` | 查询 | `--activity-id`∗ `--course`∗ | 读取本人课程中投票或问卷的题干、选项和参与状态。 |
| `axxt prepare-checkin` | `ax_prepare_checkin` | 预览或打开页面 | `--activity-id`∗ `--code` `--course`∗ `--folder` `--photo-id` `--qr-link` | 预览本人的单次现场签到。仅用老师给出的码、手势、当前二维码或本人现场照片。设备核验交官方端。 |
| `axxt prepare-exam-open` | `ax_prepare_exam_open` | 预览或打开页面 | `--exam-key`∗ | 预览打开一场本人考试。exam_key 来源于 exams。确认后打开官方入口，可能开始计时。 |
| `axxt prepare-exam-page` | `ax_prepare_exam_page` | 预览或打开页面 | `--direction`∗ `--revision`∗ `--window-id`∗ | 预览翻到下一题、上一题、整卷预览或返回单题。切页可能触发平台暂存。 |
| `axxt prepare-exam-save` | `ax_prepare_exam_save` | 预览或打开页面 | `--answers`∗ `--revision`∗ `--window-id`∗ | 预览填写并暂存本页答案。answers 按题号映射，使用页面显示的选项字母，填空按空位传字符串数组。不会交卷。 |
| `axxt prepare-exam-start` | `ax_prepare_exam_start` | 预览或打开页面 | `--revision`∗ `--window-id`∗ | 仅当官方说明页允许时预览开始考试。确认后可能立即计时。须本人完成阅读承诺与现场核验。 |
| `axxt prepare-exam-submit` | `ax_prepare_exam_submit` | 预览或打开页面 | `--allow-incomplete` `--revision`∗ `--window-id`∗ | 单独预览正式交卷，先核对本次 revision 和整卷答题卡。确认后可能无法修改。allow_incomplete 仅在本人明确要求带未答题提交时设置。 |
| `axxt prepare-homework` | `ax_prepare_homework` | 预览或打开页面 | `--answers`∗ `--course`∗ `--files` `--mode` `--work-id`∗ | 预览草稿或正式交卷，不上传。answers 为题号到答案的映射，填空用数组，files 为题号到待交文件名。 |
| `axxt prepare-message` | `ax_prepare_message` | 预览或打开页面 | `--chat-id`∗ `--message`∗ | 预览发送一条指定会话的单行纯文本。实验功能，确认时会打开该会话，可能标记已读。 |
| `axxt prepare-poll` | `ax_prepare_poll` | 预览或打开页面 | `--activity-id`∗ `--answers`∗ `--course`∗ | 预览自己在进行中的投票或问卷中的选择。以题号为键，多选用选项 value 数组。 |
| `axxt prepare-quiz` | `ax_prepare_quiz` | 预览或打开页面 | `--answers`∗ `--chapter-id`∗ `--course`∗ `--job-id`∗ | 预览本人的章节测验答案，尚未提交。仅限指定章节的常规测验。 |
| `axxt prepare-study` | `ax_prepare_study` | 预览或打开页面 | `--chapter-id`∗ `--course`∗ `--job-id` | 在独立可见窗口学习。可选单个任务，否则按顺序播放至下一测验。保持原速，遇弹题请本人在窗口处理。 |
| `axxt prepare-window` | `ax_prepare_window` | 预览或打开页面 | `--activity-id` `--course`∗ | 预览打开独立官方课程窗口，便于本人处理主题讨论、现场核验、问卷或其他复杂互动。不会自动提交。 |
| `axxt profile` | `ax_profile` | 查询 | — | 在线核对当前登录人和学校。 |
| `axxt progress` | `ax_progress` | 查询 | `--limit` `--offset` | 跨课任务点完成情况。未返回总数或失败的条目独立标出，不计为完成。 |
| `axxt quiz` | `ax_quiz` | 预览或打开页面 | `--chapter-id`∗ `--course`∗ `--job-id`∗ | 打开指定章节测验并读取可见题目。平台可能记录打开时间。 |
| `axxt request-file` | `ax_request_file` | 本机状态 | `--device-id`∗ `--kind` `--reason`∗ | 请求指定设备提供一份文件或照片。kind 为 file 或 photo，reason 说明用途。等待本人选择，文件只进入待交目录。 |
| `axxt schedule` | `ax_schedule` | 查询 | `--view` `--week` | 周课表，week 为 0 表示本周。today 和 next 按北京时间读取当天和下一节课。 |
| `axxt set-term` | `ax_set_term` | 本机状态 | `--keys`∗ | 按 courses 中精确的 key 设置本人本学期跨课查询范围。空数组恢复全部课程，仅修改本机。 |
| `axxt status` | `ax_status` | 查询 | — | 本机状态。未访问学习通，不代表会话仍有效。 |
| `axxt stop-window` | `ax_stop_window` | 本机状态 | `--window-id`∗ | 向本人指定窗口发送关闭请求。不会将未完成任务标成已完成。 |
| `axxt tasks` | `ax_tasks` | 查询 | `--chapter-id`∗ `--course`∗ `--pending` | 列出指定章节的视频、文档、图书和测验。unknown 也保留在待核实列表中。 |
| `axxt term` | `ax_term` | 查询 | — | 当前跨课查询范围。本机没有选课记录时使用全部课程。 |
| `axxt transfer-status` | `ax_transfer_status` | 查询 | `--request-id` | 按编号查看设备请求，留空列出最近记录。received 表示已暂存，尚未上传学习通。 |
| `axxt window-status` | `ax_window_status` | 查询 | `--window-id`∗ | 查询独立窗口状态及每项平台确认结果。只有 verified 列表表示已完成。 |

由 [Rust 工具目录](../crates/core/src/catalog.rs) 自动生成。
