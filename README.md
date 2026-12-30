<h1 align="center">
  <img src="icon.png" width="128" height="128" alt=""><br>
  Agent Xuexitong
</h1>

<div align="center">

**Agent 学习通** · 让你的 AI Agent 通过 MCP Server 操作超星学习通。

[MCP](#接入-agent) &nbsp;·&nbsp; [CLI](docs/COMMANDS.md) &nbsp;·&nbsp; [桌面与手机](docs/DEVICES.md) &nbsp;·&nbsp; [Docker](docs/HOSTING.md)

</div>

用 Rust 写的第三方学习通客户端，支持查课表、下课件、交作业、看成绩。网页里扫过码，命令行和 MCP 就能接着用。

## 快速上手

macOS / Linux 下需要 Git、[Rust](https://rustup.rs/) 和 C 编译器。

```sh
cargo install --locked --git https://github.com/redemption2077/agent-xuexitong.git axxt
axxt ui --demo
```

`--demo` 会打开本地演示，内置两个模拟账号，不用登录。可以拿「我的课程 → 色彩与构成 → 课程作业」里的「冷暖色对比练习」试一下提交和回查。

用自己的账号时，按 `Ctrl+C` 退出演示，重新运行 `axxt ui` 扫码。只用命令行就跑 `axxt login`，服务器上没有浏览器可以加 `--no-open`。

<details>
<summary>从源码安装 / 更新</summary>

```sh
git clone https://github.com/redemption2077/agent-xuexitong.git
cd agent-xuexitong
cargo install --locked --path crates/axxt
```

更新时在仓库目录执行 `git pull --ff-only`，再跑一次最后一条命令。通过 `--git` 安装的，重新执行原安装命令即可。

- macOS 可以安装 Xcode 命令行工具，Debian / Ubuntu 可以安装 `build-essential`。
- 安装后找不到 `axxt`，检查 `$HOME/.cargo/bin` 是否在 `PATH` 里。
- 网页没自动打开，运行 `axxt ui --print-url`，复制链接到本机浏览器。链接里带有临时密钥。

</details>

## 接入 Agent

Codex CLI 可以直接添加只读的 MCP 服务。

```sh
codex mcp add xuexitong -- "$(command -v axxt)" mcp --compact --read-only
```

重启 Codex 后就可以查课表、作业和通知。想先用模拟账号，在命令里的 `mcp --compact` 前加一个 `demo`。

<details>
<summary>手动配置 Codex</summary>

用 `command -v axxt` 查到程序路径，替换下面的 `command`，写入 `~/.codex/config.toml`。

```toml
[mcp_servers.xuexitong]
command = "/path/to/axxt"
args = ["mcp", "--compact", "--read-only"]
```

如果还要交作业、投票、发消息，去掉 `--read-only`。下面是保留单次和批量提交确认的配置。

```toml
[mcp_servers.xuexitong]
command = "/path/to/axxt"
args = ["mcp", "--compact"]
tool_timeout_sec = 180
default_tools_approval_mode = "writes"

[mcp_servers.xuexitong.tools.ax_confirm]
approval_mode = "prompt"

[mcp_servers.xuexitong.tools.ax_batch_confirm]
approval_mode = "prompt"
```

两份配置选一份即可。

</details>

<details>
<summary>使用 mcpServers 的客户端</summary>

```json
{
  "mcpServers": {
    "xuexitong": {
      "command": "/path/to/axxt",
      "args": ["mcp", "--compact", "--read-only"]
    }
  }
}
```

`command` 填 `axxt` 的绝对路径。

</details>

`--compact` 让 Agent 通过 `ax_guide` 按需查工具。想直接看到完整的工具列表，去掉这个参数即可。详见 [MCP 配置](docs/AGENT.md)。

## 常用命令

```sh
axxt brief                    # 今天的课、近期作业和通知
axxt schedule --view today    # 今天的课表
axxt export-calendar          # 导出整学期课表，生成 .ics 文件
axxt deadlines                # 按截止时间查未交作业
axxt notices --unread         # 未读通知
axxt exams                    # 考试安排
```

`--course` 可以直接填课名。比如查高数还有哪些作业没交，顺便搜一下期末资料。

```sh
axxt homework --course "高等数学" --pending
axxt materials --course "高等数学" --search "期末"
```

碰到两个同名班级，先用 `axxt courses` 找到对应的 `key`，再拿它替换课名。查具体小节的任务点还要用到 `chapters` 返回的 `chapter_id`。

```sh
axxt courses --query "高等数学"
axxt chapters --course "<课程键>"
axxt tasks --course "<课程键>" --chapter-id "<小节编号>" --pending
```

命令后面加 `--help` 看参数，加 `--json` 方便接自己的脚本。完整列表见[命令和 MCP 工具对照表](docs/COMMANDS.md)。

## 功能

| 模块 | 支持的操作 |
| --- | --- |
| [课程](docs/STUDY.md) | 查章节、任务点和学习进度，下载课件，打开课程学习窗口 |
| [作业和测验](docs/COURSEWORK.md) | 看题目和题图、上传附件、保存草稿、提交、查批阅结果和互评 |
| [课堂](docs/CLASSROOM.md) | 签到、投票、问卷、抢答、随堂练习、讨论、查考勤 |
| [考试](docs/EXAMS.md) | 查考试安排、打开试卷、暂存、交卷、查成绩。能回看哪些内容取决于老师的设置 |
| [消息](docs/MESSAGES.md) | 查会话、搜聊天记录、看上下文、收发文件 |
| [多账号](docs/ACCOUNTS.md) | 切换账号、分开保存课程范围、跨账号批量查询 |

更多功能见[学生端功能对照](docs/STUDENT.md)。桌面端的登录状态默认保存在 `~/.config/agent-xuexitong-rs`，可以开启[会话加密](docs/CREDENTIALS.md)。

## Docker

在仓库根目录执行。第一次启动会在容器里编译，宿主机不用装 Rust。

```sh
docker compose up --build -d --wait
docker compose exec axxt axxt access-key
```

打开[本机页面](http://127.0.0.1:6176)，输入第二条命令输出的管理密钥。端口默认只绑定本机，远程 MCP、HTTPS 和数据卷配置见[自托管文档](docs/HOSTING.md)。

## 开发

- [macOS、Android 和 iOS 构建](docs/DEVICES.md)
- [项目结构](docs/ARCHITECTURE.md) · [编译和测试](CONTRIBUTING.md) · [安全与隐私](SECURITY.md)

原创代码按 [MIT](LICENSE) 协议发布。参考过的开源项目及各自的许可见[致谢](THIRD_PARTY.md)。
