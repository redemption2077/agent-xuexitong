# 参与开发

Rust 工作区由 `crates/core`、`crates/axxt` 和 `crates/mobile` 组成。优先从[架构说明](docs/ARCHITECTURE.md)和[验证范围](docs/REVIEW.md)了解实现。禁止提交账号、二维码、签名地址、未脱敏的页面、答卷或私聊。新增回归样本请标明来源，见[验收证据与分类](docs/qa/EVIDENCE.md)。

## 本机检查

需要稳定版 Rust、Rustfmt、Clippy 和 C 工具链。Node.js 用于界面和 MCP 协议测试，Python 3 用于核对验证矩阵。使用锁文件构建。

```sh
scripts/check-checkout.sh
cargo build --locked --workspace
python3 scripts/check-qa-matrix.py
scripts/check.sh
AXXT_TEST_CHROME=1 AXXT_TEST_MCP=1 scripts/check.sh
cargo run --locked -p axxt -- ui --demo
```

带 `AXXT_TEST_CHROME` 的测试仅在 macOS 和 Linux 上使用本机 Chromium，针对内存内的虚构页面，禁用站点 DNS。macOS 的 Rust 测试进程给 Chromium 传入 `--use-mock-keychain`，避免临时用户目录触发系统钥匙串提示。该参数不会编入正常客户端。可设置 `AXXT_CHROME` 指向独立的 Chrome Headless Shell。模拟平台拦截整个 HTTP 发送层，不会回落到学习通。测试创建独立私有目录，不需要个人登录。可另用 `cargo audit` 审查依赖。

修改工具参数或说明后重新生成参考文档。

```sh
cargo run --locked --quiet -p axxt --example reference > docs/COMMANDS.md
```

更新操作目录时，同步维护 [operations.csv](docs/qa/operations.csv)。每个工具保留一行，写清验证的具体路径、尚未覆盖的分支和可复现用例。只通过演示或合成浏览器测试的路径不能标为真实平台可用。`scripts/check-qa-matrix.py` 检查完整性，不自动判断验证等级。

## 离线界面和 MCP 测试

安装可选的 Node.js 开发依赖后，从仓库运行以下命令。脚本只启动独立的离线演示，不使用个人会话。可用 AXXT_UI_CAPTURE 指定离线截图目录。

```sh
npm install --no-save --package-lock=false --ignore-scripts playwright-core@1.66.1
cargo build --locked -p axxt
node scripts/test-enrollment-ui.cjs
node scripts/test-study-ui.cjs
node scripts/test-exam-ui.cjs
node scripts/test-exam-review-ui.cjs
node scripts/test-exam-images.cjs
node scripts/test-classroom-ui.cjs
node scripts/test-position-ui.cjs
node scripts/test-accounts-ui.cjs
node scripts/test-home-ui.cjs
node scripts/test-work-ui.cjs
node scripts/test-discovery-mcp.cjs
node scripts/test-work-mcp.cjs
node scripts/test-classroom-mcp.cjs
```

[GitHub Actions](.github/workflows/ci.yml) 检查发往 `main` 的拉取请求和合入 `main` 的提交。只改手写 Markdown 时检查本地链接。已通过检查的分支合入后，若文件完全一致且分支已包含最新主线，直接复用检查结果。

完整检查会在 Linux 和 macOS 干净检出上运行构建、格式、Clippy、测试、命令文档比对和离线 MCP 客户端。两端还会核对发布路径、工具矩阵及内嵌 JavaScript。Linux 另跑隔离浏览器用例、首页、作业、课程管理、章节、课堂及考试界面，同时验证 Compose 无缓存构建、健康状态和重建后的数据卷。`scripts/test-compose.sh` 使用本机 6176 端口和本地镜像标签，限一次性 Docker 环境使用，退出时移除本次创建的测试项目及测试卷。

## 增加功能

1. 在工具目录声明类型、参数、读写范围和是否联网。优先使用稳定的课程、班级和任务编号，不接受 Agent 提供任意平台接口或任意本机路径。
2. 在核心增加解析和处理逻辑。各端通过同一条路径调用。不要在界面内维护另一套学习通业务逻辑。
3. 新写操作需覆盖预览、同一身份和对象复核、并发领取、超时及平台状态不明确的情况。把正常页面、结构变动、提示词注入和截断响应放入测试。
4. 更新工具文档、支持范围与上游版本。只使用可以再分发的代码，保留原始授权。更新依赖时同步更新打包用许可声明。

## 构建客户端

各端共用根目录的 [icon.png](icon.png)。更换图标时替换这张正方形原图，网页、macOS、iOS 和 Android 构建时会自动生成对应尺寸。

参见[桌面与手机](docs/DEVICES.md)和[自托管](docs/HOSTING.md)。Linux 静态版可用 `cargo zigbuild --release --locked -p axxt --target aarch64-unknown-linux-musl` 后运行 `scripts/bundle-linux.sh aarch64`。x86_64 使用相应的 Rust 目标和参数。
