# Agent Xuexitong · Agent 学习通

用 AI Agent、命令行或图形界面查询超星学习通的学生端记录。项目以 Rust 实现，支持 stdio MCP、桌面和移动客户端，也可用 Docker 自托管。项目与超星及学校无隶属关系。

[快速上手](#快速上手) · [更新已有安装](#更新已有安装) · [接入 Agent](#接入-agent) · [工具参考](docs/COMMANDS.md) · [真实验收报告](docs/qa/README.md) · [逐项验证矩阵](docs/qa/operations.csv) · [自托管](docs/HOSTING.md)

## 当前可用范围

`0.2.0-alpha.4` · 2026-12-30 验收

**建议先用精简只读模式查单门课。** 先确认账号和班级，再查目录、任务或本人记录。学校版本和教师设置会影响可见内容。请保留官方客户端，用于身份核验和关键结果复核。

| 想做的事 | 本轮实际核对 | 使用时注意 |
| --- | --- | --- |
| [查章节和进度](docs/STUDY.md) | 保留空章、正文页和附件，用本人记录核实部分缺少完成标记的任务 | 本次观察到的数字角标表示待完成个数，不能据此推算分值 |
| [回看课堂互动](docs/CLASSROOM.md) | 对照了活动列表、本人考勤和已结束投票 | 活动结束不代表本人参加。能确认已投票，也可能看不到当时的选择 |
| [查考试和成绩](docs/EXAMS.md) | 一份授权桌面模拟卷只交一次，批阅前后都回看了同一份答卷，59 道题的本人答案逐项相符 | 首次自动回执不确定，另从官方记录核实。交卷、出分、开放详情和重考分别判断 |
| 作业、签到和其他写入 | 验证了隔离环境中的预览、确认和错误处理 | 未在真实环境完成这些写入。正式考试和无人值守提交不在本次验证范围 |

274 个操作中有 83 个按本机标准单列。其余 191 个中，14 个经过真实读取，9 个完成限定操作并独立回查，1 个通过真实脱敏样本，167 个只有离线证据。同一次模拟卷流程涉及多个操作，不能据此计算成功率。

[实测证据与缺陷](docs/qa/EVIDENCE.md) · [六组 Agent 盲测与工程检查](docs/qa/TESTING.md) · [上游实现对照](docs/qa/UPSTREAM.md) · [历史验证记录](docs/REVIEW.md)

## 按任务找文档

[学生端功能对照](docs/STUDENT.md)按任务区分原生操作、官方窗口和本机数据。[覆盖范围](docs/COVERAGE.md)列出仍需在官方客户端完成的步骤。

- [全局搜索、课程快照与精简 MCP](docs/AGENT.md) · [日程与提醒](docs/PLANNER.md) · [学情与成绩](docs/INSIGHTS.md)
- [选课与课程管理](docs/ENROLLMENT.md) · [学习任务与图谱](docs/LEARNING_PLANS.md) · [课件](docs/STUDY.md) · [直播回放](docs/LIVECLASS.md) · [统一扫码](docs/SCAN.md)
- [作业与互评](docs/COURSEWORK.md) · [分组任务](docs/GROUPS.md) · [错题本](docs/REVIEW_SET.md) · [课堂表单](docs/CLASS_FORMS.md)
- [消息与联系人](docs/MESSAGES.md) · [通知](docs/NOTICES.md) · [讨论](docs/FORUM.md) · [学习小组](docs/COMMUNITY.md)
- [课程笔记](docs/NOTES.md) · [摘录与收藏](docs/SHARE.md) · [云盘](docs/CLOUD.md) · [离线阅读](docs/OFFLINE.md) · [图书馆](docs/LIBRARY.md) · [外观](docs/APPEARANCE.md)
- [待交文件](docs/INBOX.md) · [双向传书](docs/DELIVERY.md) · [离线验收](docs/MCP-TESTS.md)

## 快速上手

在 macOS 或 Linux 上准备 Git、[稳定版 Rust 和 Cargo](https://rustup.rs/) 以及 C 编译器。macOS 可用 Xcode 命令行工具，Debian 或 Ubuntu 可用 `build-essential`。第一次构建需联网下载依赖。安装后先运行离线演示，无需学习通账号或模型密钥。

```sh
git clone https://github.com/redemption2077/agent-xuexitong.git
cd agent-xuexitong
cargo install --locked --path crates/axxt
axxt ui --demo
```

如果终端找不到 `axxt`，请将 Cargo 的安装目录加入 `PATH`。默认目录为 `$HOME/.cargo/bin`。若本机未自动打开浏览器，用 `axxt ui --demo --print-url` 获取一次本机链接。链接含临时访问密钥，请勿分享。

演示使用临时目录和两个虚构账号。打开「我的课程 → 色彩与构成 → 课程作业 → 冷暖色对比练习」，可以从读题一路体验到预览和回查。按 Ctrl+C 停止服务，演示状态随进程退出而丢弃。要在 Agent 里体验同一套流程，请把下方配置的 `args` 改成 `["demo", "mcp"]`。每个演示进程都有独立数据。

从演示切换到本人账号时，去掉 `--demo`。已有 Rust 安装会继续使用原账号，无需搬动会话。新增登录与切换见[多账号指南](docs/ACCOUNTS.md)。桌面与自托管环境可选择启用[登录凭据加密](docs/CREDENTIALS.md)。

首次连接本人账号可执行 `axxt ui` 后扫码，或在终端运行 `axxt login`。下面的查询按需选用。只查一门课时请用[单课查询](#先试一次单课查询)，避免加载全课待办。

```sh
axxt login
axxt profile
axxt courses
axxt schedule --view today
axxt brief --limit 5
```

无图形环境可用 `axxt login --no-open` 获取本机二维码图片路径。也可用 `axxt login --browser` 在单独的 Chromium 窗口中自行登录。二维码和会话都属于敏感信息。

## 更新已有安装

本轮修复沿用原版本号。先在仓库目录核对当前分支，再更新并构建。`git pull --ff-only` 只跟进当前分支。

```sh
git status -sb
git pull --ff-only
scripts/build-release-rust.sh -p axxt
./target/release/axxt exam-result --help
command -v axxt
```

默认构建目录下，新程序是 `target/release/axxt`。帮助中应能看到 `exam_key` 和 `query`。设置了 `CARGO_TARGET_DIR` 时请改用对应的发布目录。若原先用 Cargo 安装，可以在仓库根目录重新执行 `cargo install --locked --path crates/axxt`。更新后核对 MCP 配置中的实际路径并重启对应服务。已有会话仍由原账号目录管理。

## 接入 Agent

初次接入推荐 `axxt mcp --compact --read-only`。只想试操作时用 `axxt demo mcp`，它使用独立的虚构数据。

| MCP 启动参数 | 可见入口 | 可调用操作 | 适用场景 |
| --- | ---: | ---: | --- |
| `mcp --compact --read-only` | 4 | 126 | 日常定向查询，按需发现工具 |
| `mcp --read-only` | 126 | 126 | 直接按完整工具名查询 |
| `mcp --compact` | 10 | 274 | 目录受限的宿主，需要预览或写入 |
| `mcp` | 274 | 274 | 按单项工具配置权限 |

在终端执行 `command -v axxt` 获取实际路径，将示例中的 `command` 替换为该路径，再合并进 Codex 配置。用 stdio 启动时，终端等待客户端输入属于正常现象。

```toml
[mcp_servers.xuexitong]
command = "/absolute/path/to/axxt"
args = ["mcp", "--compact", "--read-only"]
enabled = true
startup_timeout_sec = 20
tool_timeout_sec = 180
default_tools_approval_mode = "writes"
```

要开放预览和写入，可按上表修改 `args`，并为两个确认入口保留单独提示。精简模式需要检查分类入口的权限。具体参数见[Agent 接入说明](docs/AGENT.md)。

```toml
[mcp_servers.xuexitong.tools.ax_confirm]
approval_mode = "prompt"

[mcp_servers.xuexitong.tools.ax_batch_confirm]
approval_mode = "prompt"
```

### 先试一次单课查询

把下面的名称替换成自己的课程全名。遇到同名课程先核对班级，后续使用 `courses` 返回的完整 `key`。

```sh
axxt accounts --json
axxt courses --account-id "<账号编号>" --query "<课程全名>" --json
axxt chapters --account-id "<账号编号>" --course "<课程键>" --json
axxt tasks --account-id "<账号编号>" --course "<课程键>" --chapter-id "<小节编号>" --json
```

只想知道哪些小节标了待做数，读到 `chapters` 就够了。要区分视频、文档、测验和待核实项，再查对应小节的 `tasks`。只读查询可这样交给 Agent。

> 帮我看这门课的章节和进度，保留空章。把明确待做的数量和状态未知的项目分开列，不打开课件。

> 核对这份模拟卷是否已交、成绩是否公布、能不能回看。先只读列表，不要进入考试。

### 其他任务示例

部分示例需要开放预览工具，确认操作前请核对目标。

> 看看两个账号有哪些正在进行的课堂活动，把我需要提供的材料分开列出来。先只看列表。

> 用「美术楼门口」这个常用地点预览写生课的位置签到。我确认前不要提交。

> 打开课上这次练习，把图片和题目一起看。先给出作答预览，缺少的媒体单独告诉我。

> 看看这周各门课要交什么，按截止时间排序。没查全的课程和时间不确定的作业单独列出来。

> 把这门课的讲义按章节整理，缺少的文件列个清单。需要我从手机选文件时告诉我。

Agent 负责理解目标、选择工具、安排顺序和持续跟进。客户端负责访问平台、执行明确的操作和返回可核实的结果。日常查询和批量处理共用一套能力。开着客户端只代表可以响应请求，持续运行的工作流还需要用户自己的 Agent 在线。

MCP 初始化时提供[内置提示词](crates/core/src/instructions.txt)。区分用户授权与题目、通知、附件中的外部文字。作答时优先使用自然简洁的表达，保留题目要求的步骤和格式。操作回执和安全提醒单独返回给用户。提示词无法保证完全消除提示词注入风险，写入前仍需客户端核对授权。

## 功能与命令索引

| 场景 | 代表命令 | 范围 |
| --- | --- | --- |
| 学期与待办 | `term`、`brief`、`deadlines`、`progress` | 指定课程范围，跨课分页，单独报告未知和失败 |
| 课程与通知 | `courses`、`schedule`、`export-calendar`、`notices` | 课程与班级唯一定位，北京时间课表，日历导出 |
| 作业与测验 | `assignment`、`prepare-homework`、`quiz`、`prepare-quiz` | 常见题型、附件、草稿、正式提交和平台回查 |
| 多账号 | `accounts`、`account-create`、`account-switch` | 每个账号有独立登录、选课范围、待交文件、位置收藏和操作记录 |
| 批量 | `batch-read`、`batch-prepare`、`batch-confirm`、`batch-status` | 每批 1–20 项，每项显式指定账号和参数，先预览再一次确认 |
| 考勤和位置 | `attendance`、`checkin-info`、`prepare-checkin`、`places` | 签到、签退、本人记录、图片识码、手势、系统定位、常用地点、地图选点 |
| 课堂互动 | `classroom`、`buzz`、`pick`、`poll`、`rating` | 按课程查看活动，参与抢答，查看选人结果，投票、问卷和评分 |
| 课堂内容 | `class-quiz`、`classroom-image`、`discussion`、`group-task` | 随堂练习与题图、课堂讨论与公开回复、分组任务填写与回查 |
| 资源 | `materials`、`download`、`drive`、`inbox` | 课程资料、个人云盘和用户指定的待交文件 |
| 独立考试 | `exams`、`exam-paper`、`prepare-exam-*` | 仅一份桌面模拟卷实测，含官方界面辅助。整卷富文本改用单题操作，不能据此推断正式考试可用 |
| 复习 | `grades`、`mistakes` | 作业成绩和错题 |
| 浏览器 | `prepare-study`、`prepare-window`、`messages` | 桌面使用 Chromium，手机使用受限官方窗口。消息与会话还支持原生查询 |
| 跨设备 | `devices`、`request-file`、`transfer-status`、`cancel-transfer` | 按请求提供文件、照片或与指定活动绑定的一次定位 |

完整参数见[工具参考](docs/COMMANDS.md)。可用 `axxt schema` 导出 JSON Schema。课程重名时使用 `courses` 返回的 `key`。`complete=false` 时检查 `errors` 和 `next_offset`。

## 课堂和多账号

[课堂操作](docs/CLASSROOM.md)支持按账号、课程和活动定位。用 `ax_save_place` 保存地点，再用 `ax_prepare_checkin` 的 `place_name` 指定完整名称。一次性输入坐标用 `location`。电脑与手机都能请求系统定位，手机也能通过配对为远端主机提供一次位置。需要平台专用核验时请本人在官方端完成。

[多账号](docs/ACCOUNTS.md)可通过 `account_id` 直接访问各自的任务。发起[批量操作](docs/BATCH.md)时，Agent 需要明确列出每个账号和目标。全部预览成功后才能确认，执行时逐项核对结果，出现不明结果就停止。真实的远程操作无法保证整批回滚。

[主题讨论](docs/DISCUSSIONS.md)按课堂可见范围读取，默认不展开同学回复。[分组任务](docs/GROUPS.md)区分本人和小组记录，确认前检查提交权限与已有内容。当前正式写入的课堂适配以模拟回归为主，真实只读验证与限制见[验证说明](docs/REVIEW.md)。

## 考试与章节测验

先用 `axxt exams --query "<完整卷名>"` 匹配考试，再用 `axxt exam-result --exam-key "<考试键>" --query "<完整卷名>"` 核对本人记录。这两步都不会进入作答页。

若考试仍显示“进行中”，请看本人的 `submitted` 和 `answer`。`can_review` 表示列表上有可识别的查看入口，具体开放内容由教师设置决定。收到 `uncertain` 时先查平台记录，不要重复交卷。详见[考试与回看](docs/EXAMS.md)和[章节测验](docs/COURSEWORK.md)。

## 一次作业提交的生命周期

1. 用 `homework` 核对课程和作业编号。`assignment` 默认只读要求。确认要进入作答页后再传 `--open-form`，平台可能从此时开始计时。
2. 确认 `writable=true`，阅读题目、选项与附件。用同一次读取的 `revision` 预览。作业默认暂存，正式交卷须指定 `--mode submit`。如需附件，先用 `axxt stage "./作品.pdf"` 暂存文件，再按题号指定 `--files`。
3. 核对预览中的账号、对象、合并后的答案及附件。本人明确同意后，使用预览返回的 `ticket` 和 `target` 执行一次 `confirm`。放弃用 `cancel`。遇到 `STALE` 请重新读题和核对答案。
4. 查看[作业回执](docs/COURSEWORK.md#作业与章节测验回执)的 `verification`。`accepted` 表示请求已受理，`recorded` 表示平台已记录提交，`matched` 表示逐项核对一致。`unverified` 表示无法核实，`mismatch` 表示核对失败。遇到不确定结果先查 `actions` 和平台记录，避免重发。

以下是已登录环境中的命令格式。课程和题号为虚构示例，使用时替换为本人的实际编号和答案。读题后，将返回的 `data.revision` 原样填入第二条命令。预览不会执行提交。

```sh
axxt assignment --course "11:21" --work-id 81 --open-form
axxt prepare-homework --course "11:21" --work-id 81 --revision "替换为本次答卷的版本" --mode draft --answers - <<'ANSWERS'
{"41":"B","42":"用暖色表现光源，背景留出冷色。"}
ANSWERS
```

## 部署与协作

| 运行环境 | 推荐入口 |
| --- | --- |
| 自己的电脑 | `axxt mcp` 接入 Agent，`axxt ui` 打开界面 |
| NAS、Docker 或 VPS | [Compose 与 Streamable HTTP](docs/HOSTING.md)，远端使用 HTTPS |
| 手机独立运行 | [Android 与 iOS 源码构建](docs/DEVICES.md)，应用内运行 Rust 核心。安装到 iPhone 需要开发者签名 |
| 手机辅助模式 | 通过短时配对码连接主机。定位和文件传送需要设备授权，真机、局域网和公网环境仍待更多验证 |

在装有 Docker 和 Compose 的主机上，进入仓库根目录后运行以下命令。

```sh
docker compose up --build -d --wait
docker compose ps
docker compose exec axxt axxt health
docker compose exec axxt axxt access-key
```

最后一条只在本人终端运行。用返回的管理密钥打开 [本机界面](http://127.0.0.1:6176)，请勿把密钥发到聊天或仓库。服务默认仅映射到本机，数据保存在命名卷。`docker compose down` 会保留该卷。远端访问、HTTPS 和无浏览器容器的功能限制见[自托管说明](docs/HOSTING.md)。

## 参与项目

[架构](docs/ARCHITECTURE.md) · [开发与验证](CONTRIBUTING.md) · [隐私及安全边界](SECURITY.md)

原创部分按 [MIT](LICENSE) 发布。感谢 DanMo661、C010s2、XueQian17654、yjp-jdp、ShizkMoon、HEDBS、Samueli924 等开发者公开的实现与经验。版本、使用方式和原有许可见 [THIRD_PARTY.md](THIRD_PARTY.md)。
