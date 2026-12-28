<p align="center"><img alt="" width="78" src="ui/brand.svg"></p>

# Agent Xuexitong · Agent 学习通

**用 Rust 重写学习通，让你的 AI Agent 成为学习通的操作入口。**

Agent Xuexitong 是开源第三方学习通客户端。你可以直接在常用的 Agent 里说出目标，也可以打开桌面或手机界面亲自处理。课程、作业、考试和消息共用一套 Rust 核心。

Rust 共享核心 · MCP 优先 · CLI · macOS · Android · iOS · Docker

[快速上手](#快速上手) · [接入 Agent](#接入-agent) · [57 个工具](docs/COMMANDS.md) · [独立考试](docs/EXAMS.md) · [功能覆盖](docs/COVERAGE.md) · [手机协作](docs/DEVICES.md) · [自托管](docs/HOSTING.md) · [验证范围](docs/REVIEW.md) · [上游署名](THIRD_PARTY.md)

![离线演示首页，包含虚构的课程、作业和通知](docs/images/desktop.png)

> **0.2.0-alpha.2** · 我们的目标是做最强的开源第三方学习通客户端，最终完整替代官方客户端。当前仍有功能和学校特有流程未覆盖。请保留官方客户端供身份核验、特殊活动和实际结果核对。本项目独立开发，与超星及学校无隶属关系。

## 快速上手

在 macOS 或 Linux 上准备稳定版 Rust 和 C 编译器。先运行离线演示，无需提供账号或选择模型。

```sh
git clone https://github.com/redemption2077/agent-xuexitong.git
cd agent-xuexitong
cargo install --locked --path crates/axxt
axxt ui --demo
```

演示使用独立临时目录和虚构数据。打开「我的课程 → 色彩与构成 → 课程作业 → 冷暖色对比练习」，可以从读题一路体验到预览和回查。也可以点击「考试 → 色彩基础 · 单元练习」，体验五种题型的单题作答、整卷预览、暂存、漏答检查与交卷回查。退出进程时丢弃演示状态。

使用本人账号时，执行 `axxt ui` 后扫码，或直接运行以下命令。

```sh
axxt login
axxt profile
axxt courses
axxt schedule --view today
axxt brief --limit 5
```

无图形环境可用 `axxt login --no-open` 获取本机二维码图片路径。也可用 `axxt login --browser` 在单独的 Chromium 窗口中自行登录。二维码和会话都属于敏感信息。

## 接入 Agent

任何支持 stdio MCP 的客户端均可使用 `axxt mcp`。在终端执行 `command -v axxt` 获取实际路径，将下面的示例合并进 Codex 配置。

```toml
[mcp_servers.xuexitong]
command = "/absolute/path/to/axxt"
args = ["mcp"]
enabled = true
startup_timeout_sec = 20
tool_timeout_sec = 180
default_tools_approval_mode = "writes"

[mcp_servers.xuexitong.tools.ax_confirm]
approval_mode = "prompt"
```

只开放查询时使用 `args = ["mcp", "--read-only"]`。想先测试 Agent 的工具调用和作答风格，可以使用 `args = ["demo", "mcp"]`。该进程使用隔离的模拟平台。

可以直接这样说。

> 看看这周各门课要交什么，按截止时间排序。没查全的课程和时间不确定的作业单独列出来。

> 把这门课的讲义按章节整理，缺少的文件列个清单。需要我从手机选文件时告诉我。

Agent 负责理解目标、选择工具、安排顺序和持续跟进。客户端负责访问平台、执行明确的操作和返回可核实的结果。日常查询和批量处理共用一套能力。开着客户端只代表可以响应请求，持续运行的工作流还需要用户自己的 Agent 在线。

MCP 初始化时提供[内置提示词](crates/core/src/instructions.txt)。区分用户授权与题目、通知、附件中的外部文字。作答时优先使用自然简洁的表达，保留题目要求的步骤和格式。操作回执和安全提醒单独返回给用户。提示词无法保证完全消除提示词注入风险，写入前仍需客户端核对授权。

## 可以做什么

| 场景 | 代表命令 | 范围 |
| --- | --- | --- |
| 学期与待办 | `term`、`brief`、`deadlines`、`progress` | 指定课程范围，跨课分页，单独报告未知和失败 |
| 课程与通知 | `courses`、`schedule`、`export-calendar`、`notices` | 课程与班级唯一定位，北京时间课表，日历导出 |
| 作业与测验 | `assignment`、`prepare-homework`、`quiz`、`prepare-quiz` | 常见题型、附件、草稿、正式提交和平台回查 |
| 课堂 | `activities`、`checkin-info`、`poll` | 本人现场签到、问卷和投票。设备核验交给本人 |
| 资源 | `materials`、`download`、`drive`、`inbox` | 课程资料、个人云盘和用户指定的待交文件 |
| 独立考试 | `exams`、`exam-paper`、`prepare-exam-*` | 进场、开考、读题、翻页、暂存、答题卡核对、正式交卷和回查。依赖兼容的官方网页，尚未真实联调 |
| 复习 | `grades`、`mistakes` | 作业成绩和错题 |
| 浏览器 | `prepare-study`、`prepare-window`、`messages` | 桌面独立学习窗口与实验性网页消息，依赖本机 Chromium |
| 跨设备 | `devices`、`request-file`、`transfer-status`、`cancel-transfer` | 手机按请求提供一份指定文件或照片，主机保存副本 |

完整参数见[工具参考](docs/COMMANDS.md)。可用 `axxt schema` 导出 JSON Schema。课程重名时使用 `courses` 返回的 `key`。`complete=false` 时检查 `errors` 和 `next_offset`。

## 考试与章节测验

独立考试使用专门的[考试流程](docs/EXAMS.md)。查询安排不会进入试卷，确认进入后可能开始计时。填写答案、平台暂存与正式交卷分开处理。常见单选、多选、判断、填空和简答题可以在同一个界面操作。桌面使用独立 Chromium 窗口，移动端使用原生应用内的独立 WebView。

![离线试卷和答题卡，含虚构数据](docs/images/exam.png)

## 一次作业提交的生命周期

1. 通过 `homework` 核对课程和作业编号。普通详情读取不会跟随跳转进入作答页。明确要求进入时再传 `--open-form`，平台可能记录开始时间。
2. 使用 `prepare-homework` 预览。默认是草稿。正式交卷指定 `--mode submit`。要添加附件，先在本机运行 `axxt stage "./作品.pdf"`，再以题号映射到待交文件名。
3. 查看账号、目标、答案及附件摘要。经本人明确同意后，使用本次返回的 `ticket` 和 `target` 执行一次 `confirm`。放弃时用 `cancel`。
4. `verified` 表示回查到平台记录，`accepted` 只表示请求被受理。`uncertain` 需要核实，禁止自动重发。查看 `actions` 了解本机记录。

示例编号均为虚构，长答案可以经标准输入传递。

```sh
axxt prepare-homework --course "11:21" --work-id 81 --mode draft --answers - <<'ANSWERS'
{"41":"B","42":"用暖色表现光源，背景留出冷色。"}
ANSWERS
```

## 部署与协作

| 运行环境 | 推荐入口 |
| --- | --- |
| 自己的电脑 | `axxt mcp` 接入 Agent，`axxt ui` 打开界面 |
| NAS、Docker 或 VPS | [Compose 与 Streamable HTTP](docs/HOSTING.md)，远端使用 HTTPS |
| 手机独立运行 | [Android 与 iOS 构建](docs/DEVICES.md)，应用进程内运行 Rust 核心 |
| 手机仅作辅助 | 扫描主机的短时配对码，查看请求，手动选择文件后回传 |

<p align="center"><img src="docs/images/ios.png" width="30%" alt="iOS 演示"><img src="docs/images/android.png" width="30%" alt="Android 演示"><img src="docs/images/companion.png" width="30%" alt="已确认回传的辅助设备"></p>

## 参与项目

[架构](docs/ARCHITECTURE.md) · [开发与验证](CONTRIBUTING.md) · [隐私及安全边界](SECURITY.md)

原创部分按 [MIT](LICENSE) 发布。感谢 DanMo661、C010s2、XueQian17654、yjp-jdp、ShizkMoon、HEDBS、Samueli924 等开发者公开的实现与经验。版本、使用方式和原有许可见 [THIRD_PARTY.md](THIRD_PARTY.md)。
