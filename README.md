<h1 align="center">
  <img src="icon.png" width="112" alt="Agent 学习通"><br>
  Agent Xuexitong
</h1>

<div align="center">

把超星学习通接入你常用的 AI 助手

[安装](#快速上手) · [接入 Agent](#接入-agent) · [功能](#功能指南) · [命令行](#命令行) · [部署](#多端部署)

</div>

**Agent 学习通** 是一款面向学生的开源第三方客户端，用 Rust 编写。你可以通过 MCP 让 Codex 等 AI 助手跨课程查找资料、整理待办、核对提交记录，也可以直接使用图形界面或命令行。

> 这周有哪些作业要交？按截止时间排序，时间不确定的单列。再对照课表，找两个写作业的空档。

## 快速上手

在 macOS 或 Linux 上准备好 Git、[稳定版 Rust 和 Cargo](https://rustup.rs/) 以及 C 编译器。macOS 可使用 Xcode 命令行工具，Debian 和 Ubuntu 可安装 `build-essential`。

```sh
git clone https://github.com/redemption2077/agent-xuexitong.git
cd agent-xuexitong
cargo install --locked --path crates/axxt
axxt ui --demo
```

演示模式使用虚构账号。打开「我的课程 → 色彩与构成 → 课程作业」，选中「冷暖色对比练习」，可以体验从读题、预览到提交后核对结果的完整流程。

使用自己的账号时，按 `Ctrl+C` 退出演示，运行 `axxt ui` 并扫码登录。图形界面、命令行和本机 MCP 服务共用登录状态。

<details>
<summary>更新已有安装或排查启动问题</summary>

在仓库目录中运行以下命令，随后重启正在使用的界面或 MCP 服务。

```sh
git pull --ff-only
cargo install --locked --path crates/axxt
```

- 找不到 `axxt` 时，检查 Cargo 的安装目录是否已加入 `PATH`，默认目录为 `$HOME/.cargo/bin`。
- 浏览器没有自动打开时，运行 `axxt ui --print-url`，在本机打开终端输出的临时链接。
- 在无图形界面的主机上，`axxt login --no-open` 会给出登录二维码的图片路径。临时链接和二维码请仅供本人使用。

</details>

## 接入 Agent

支持 stdio MCP 的客户端可以直接启动 `axxt mcp`。以 Codex 为例，先运行 `command -v axxt` 找到可执行文件，再把下面的配置加入 `~/.codex/config.toml`，将 `command` 换成实际路径。

```toml
[mcp_servers.xuexitong]
command = "/absolute/path/to/axxt"
args = ["mcp", "--compact"]
tool_timeout_sec = 180
default_tools_approval_mode = "writes"

[mcp_servers.xuexitong.tools.ax_confirm]
approval_mode = "prompt"

[mcp_servers.xuexitong.tools.ax_batch_confirm]
approval_mode = "prompt"
```

上面的配置启用精简模式，Agent 通过 `ax_guide` 按需查找工具。提交作业、参与投票等操作会先生成预览，确认后再执行。可以按使用场景调整 `args`。

| 使用场景 | `args` |
| --- | --- |
| 用演示账号试用 | `["demo", "mcp", "--compact"]` |
| 只允许查询 | `["mcp", "--compact", "--read-only"]` |
| 直接列出全部工具 | `["mcp"]` |

### 用演示课程试一次

使用上表中的演示配置，重新连接后问 Agent。

> 《色彩与构成》还有哪些作业没交？互评单独列出来。再看看第一章还剩哪些任务点。

| 类型 | 查询结果 |
| --- | --- |
| 个人作业 | 「冷暖色对比练习」未交。 |
| 同伴互评 | 「色彩观察记录」的个人作业已批阅，互评仍待完成。 |
| 第一章任务点 | 「色彩基础」中还有视频「光与色彩」和测验「单元练习」。 |

Agent 先用 `courses` 找到课程，接着查询 `homework`，再用 `chapters` 和 `tasks` 核对第一章的任务点。精简模式下，这些查询都通过 `ax_read` 调用。详见 [MCP 接入指南](docs/AGENT.md) 和 [命令与工具表](docs/COMMANDS.md)。

## 功能指南

| 场景 | 可以做什么 |
| --- | --- |
| 日程与待办 | 查看[周课表](docs/PLANNER.md)、导出日历、汇总各门课的作业截止时间，给[课程通知](docs/NOTICES.md)设置提醒。 |
| 课程与课件 | [管理课程](docs/ENROLLMENT.md)，按[章节](docs/STUDY.md)查任务点、讲义和视频，查看[直播回放](docs/LIVECLASS.md)，保存资料供[离线阅读](docs/OFFLINE.md)。 |
| 课堂互动 | 查看[签到与考勤记录](docs/CLASSROOM.md)，参与投票、[随堂练习](docs/CLASS_FORMS.md)和[课堂讨论](docs/DISCUSSIONS.md)。 |
| 作业与测验 | 读取[题目与附件](docs/COURSEWORK.md)、保存草稿、核对提交结果，处理互评和[分组任务](docs/GROUPS.md)。 |
| 考试与复习 | 查[考试安排和交卷记录](docs/EXAMS.md)，按教师开放的范围回看试卷、答案和解析，整理[成绩](docs/INSIGHTS.md)与[错题](docs/REVIEW_SET.md)。 |
| 消息与文件 | 搜索[会话](docs/MESSAGES.md)，整理[笔记与收藏](docs/NOTES.md)，在[云盘](docs/CLOUD.md)、电脑和[手机](docs/DELIVERY.md)之间传送资料。 |
| 多账号 | 为[不同账号](docs/ACCOUNTS.md)分别保存登录状态和课程范围，对选定的账号[批量查询或预览操作](docs/BATCH.md)。 |

[学生端功能一览](docs/STUDENT.md) · [课程快照与搜索](docs/AGENT.md#离线课程快照) · [学习计划](docs/LEARNING_PLANS.md) · [扫码](docs/SCAN.md) · [界面与外观](docs/APPEARANCE.md)

## 命令行

```sh
axxt login                  # 扫码登录
axxt schedule --view today  # 今天的课表
axxt brief --limit 5        # 近期作业与通知
axxt courses                # 课程名称、教师和课程键
axxt tasks --help           # 查看命令参数
```

从 `courses` 返回的结果中选定课程的 `key`，用它查目录，再取目标小节的 `chapter_id`。

```sh
axxt chapters --course "<课程键>"
axxt tasks --course "<课程键>" --chapter-id "<小节编号>" --pending
```

`--pending` 会保留进度待核实的项目。写脚本时可加 `--json`，按每项的 `state` 区分未完成和待核实。

要查交卷记录，先按名称找考试，再用匹配的 `exam_key` 核对本人提交状态和已公布的成绩。两步都只读考试列表。

```sh
axxt exams --query "<考试名称>"
axxt exam-result --query "<考试名称>" --exam-key "<考试键>" --json
```

## 多端部署

- **电脑** · `axxt ui` 打开本机界面，Apple Silicon 用户也可以构建 [macOS 独立应用](docs/DEVICES.md#桌面端)。
- **手机** · [Android 和 iOS 客户端](docs/DEVICES.md#手机上如何使用)可以独立登录，也可以和电脑配对，在手机上选取文件或拍照发送。
- **服务器** · 使用 Docker Compose 运行 Web 界面和远程 MCP 服务。在仓库根目录执行以下命令。

```sh
docker compose up --build -d --wait
docker compose exec axxt axxt health
docker compose exec axxt axxt access-key
```

打开[本机界面](http://127.0.0.1:6176)，输入最后一条命令显示的管理密钥。默认端口只绑定本机。远程连接、HTTPS 和数据卷管理见[自托管指南](docs/HOSTING.md)。

## 参与开发

[项目架构](docs/ARCHITECTURE.md) · [构建与测试](CONTRIBUTING.md) · [安全与隐私](SECURITY.md) · [第三方项目与致谢](THIRD_PARTY.md) · [MIT 许可](LICENSE)
