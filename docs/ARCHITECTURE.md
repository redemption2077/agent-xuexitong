# 一套 Rust 核心，多种使用方式

目标是让用户用自己的 Agent 指挥学习通，把日常操作和长时间工作流组合起来。课程和活动都使用稳定的对象标识，客户端不替用户选择模型、题库、运行频率或默认操作目标。

```mermaid
flowchart TB
    User[用户] --> Agent[用户选择的 AI Agent]
    Agent --> Stdio[stdio MCP]
    Agent --> HTTP[Streamable HTTP MCP]
    User --> CLI[CLI]
    User --> GUI[桌面与移动界面]
    Stdio --> Host[axxt]
    HTTP --> Host
    GUI --> Host
    Host --> Core[axxt-core]
    CLI --> Core
    Core --> Read[课程、作业、消息与资源适配]
    Core --> Journal[预览、执行和回执]
    Read --> Platform[学习通]
    Journal --> Platform
    Host <-->|仅限指定请求| Phone[辅助设备]
    Mobile[axxt-mobile] --> Host
```

## 核心

- [工具注册](../crates/core/src/catalog.rs) 以 Rust 类型声明输入、默认值与权限类别。相同定义用于 CLI 参数、MCP 工具、Web 表单和参考文档。拒绝多余字段和越界数字。
- [请求分发](../crates/core/src/lib.rs) 处理会话和结果。联网操作核对账号与机构。课程名不能唯一命中时返回候选项。
- [传输](../crates/core/src/net.rs) 负责 HTTPS、站点范围、Cookie、响应上限与跳转策略。课件下载按文件流处理，第三方 CDN 不接收平台凭据。
- [作业表单](../crates/core/src/forms.rs) 仅解析数据。提交路径检查题号、题型、表单归属、作答记录和附件快照。[章节读取](../crates/core/src/chapters.rs) 保留未知状态。
- [操作记录](../crates/core/src/journal.rs) 使用 SQLite 即时事务。预览与登录代次、用户、对象、内容和有效期绑定。执行时原子领取并清空待执行正文。状态不明会锁定同一目标，避免重新提交。
- [设备协作](../crates/core/src/link.rs) 管理配对和短时文件请求。手机端不能浏览主机文件系统。操作员凭据、配对凭据与学习通登录凭据相互分离。

## 运行时

`axxt` 是 CLI 和主机程序。stdio 适合本机 Agent。HTTP 服务用同一套 MCP 处理器，Web 界面通过受保护的本机接口操作核心。长时间任务由外部 Agent 规划，独立浏览器窗口只处理已预览的目标。独立的 MCP 进程和桌面进程通过私有目录、文件锁和 SQLite 协调。

`axxt-mobile` 将主机嵌入 iOS 与 Android 应用。Swift、Java 只负责原生生命周期、受限 WebView 和文件选择。界面资源随二进制分发，不加载第三方前端脚本。手机本机界面绑定随机回环端口，默认不开放 MCP。主机模式与辅助模式共用一套应用，纯辅助视图不需要学习通账号。

## 边界与进度

当前重点是学生端。桌面注册 51 个工具，移动端提供其中 44 个。浏览器消息和独立课程窗口依赖桌面环境。真实写入、特殊题型、学校专属登录、教师端、教务功能和长期移动后台运行都没有达到完整替代的验收标准。

每增加一项功能，应记录入口、所需身份、输入、执行结果、独立回查方式和实际验证环境。用仍需打开官方客户端的具体场景衡量剩余工作。
