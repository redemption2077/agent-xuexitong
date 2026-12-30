# <img src="icon.png" width="40" height="40" align="middle" alt=""> Agent Xuexitong · Agent 学习通

用 AI Agent 操作超星学习通。通过 MCP 接入 Codex 等客户端，直接在对话里查课表、整理作业、找课件、看成绩。

> 这周有哪些作业要交？按截止时间排好，把每门课的要求和附件列在一起。

> 找到这门课第三章的讲义，下载到本机，再列出还没完成的任务点。

项目用 Rust 编写，提供 MCP Server、命令行和图形界面。支持 macOS、Linux、Android、iOS 和 Docker 自托管。

[安装](#安装) · [接入 Agent](#接入-agent) · [命令行](#命令行) · [功能文档](#功能文档) · [自托管](docs/HOSTING.md)

## 安装

在 macOS 或 Linux 上准备 [Rust 和 Cargo](https://rustup.rs/)、Git 和 C 编译器。

```sh
git clone https://github.com/redemption2077/agent-xuexitong.git
cd agent-xuexitong
cargo install --locked --path crates/axxt
axxt ui
```

首次使用，在打开的页面里扫码登录。图形界面、命令行和 MCP 共用本机登录状态。想先体验示例课程，运行 `axxt ui --demo`。

更新时在仓库目录运行 `git pull --ff-only`，重新执行安装命令，然后重启 MCP 服务。

## 接入 Agent

运行 `command -v axxt` 获取程序路径。以 Codex 为例，在 `~/.codex/config.toml` 里加入以下配置，将 `command` 换成实际路径。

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

精简模式通过 `ax_guide` 按需查找工具。只想查询时，在 `args` 里加上 `"--read-only"`。要直接列出所有工具，使用 `args = ["mcp"]`。详见 [MCP 接入指南](docs/AGENT.md)。

## 命令行

```sh
axxt login                  # 扫码登录
axxt schedule --view today  # 今天的课表
axxt brief --limit 5        # 最近的待办
axxt courses                # 我的课程
axxt tasks --help           # 查看命令参数
```

查一门课的任务点时，先从 `courses` 找到课程的 `key`，再从 `chapters` 取得小节的 `chapter_id`。

```sh
axxt chapters --course "<课程键>"
axxt tasks --course "<课程键>" --chapter-id "<小节编号>" --pending
```

命令末尾加 `--json` 可输出紧凑 JSON。完整参数见[命令与 MCP 工具表](docs/COMMANDS.md)。

## 功能文档

| 场景 | 使用指南 |
| --- | --- |
| 课程学习 | [课程管理](docs/ENROLLMENT.md) · [章节与任务点](docs/STUDY.md) · [课表与提醒](docs/PLANNER.md) · [直播回放](docs/LIVECLASS.md) |
| 作业与考试 | [作业与章节测验](docs/COURSEWORK.md) · [分组任务](docs/GROUPS.md) · [考试与回看](docs/EXAMS.md) · [成绩](docs/INSIGHTS.md) · [错题本](docs/REVIEW_SET.md) |
| 课堂互动 | [签到与投票](docs/CLASSROOM.md) · [随堂练习与反馈](docs/CLASS_FORMS.md) · [课堂讨论](docs/DISCUSSIONS.md) · [扫一扫](docs/SCAN.md) |
| 消息与资料 | [消息](docs/MESSAGES.md) · [通知](docs/NOTICES.md) · [笔记](docs/NOTES.md) · [云盘](docs/CLOUD.md) · [离线阅读](docs/OFFLINE.md) |
| 账号与设备 | [多账号](docs/ACCOUNTS.md) · [批量操作](docs/BATCH.md) · [手机和桌面端](docs/DEVICES.md) · [文件传送](docs/DELIVERY.md) · [Docker 部署](docs/HOSTING.md) |

[学生端功能一览](docs/STUDENT.md) · [架构](docs/ARCHITECTURE.md) · [参与开发](CONTRIBUTING.md) · [安全与隐私](SECURITY.md) · [第三方项目与致谢](THIRD_PARTY.md) · [MIT 许可](LICENSE)
