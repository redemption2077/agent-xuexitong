# 待交文件

「文件 → 待交文件」保存所选账号在当前运行主机上的副本。**添加、预览、改名、复制和删除待交副本都不会提交作业。** 使用远程服务时，主机指服务所在的电脑或容器。从手机选择文件会把所选副本传给这台主机。

## 从界面开始

- **添加文件**调用系统文件选择器。每份最多 50 MiB。已有同名文件时会另存副本，请查看实际保存的名称。
- **拍照或选图**打开图片选择器，照片需为 JPEG 或 PNG。是否提供拍摄选项取决于系统和宿主。选取后会打开该副本的详情。
- **新建文本**可直接输入正文和以 `.txt` 或 `.md` 结尾的文件名。正文按 UTF-8 保存，最多 256 KiB，已有同名文件会停止创建。原始字符和换行保留在文件中。
- 点击文件名，查看字节数、SHA-256 校验值及可用预览。详情页可以重命名、复制到离线资料、选择云盘目录上传或删除本机副本。上传需要另外核对云盘预览。
- 支持按名称搜索，列表超过 100 项时可翻页。只读模式保留列表、摘要与预览，不能添加或修改文件。

## 从 Agent 或 CLI 使用

用户已明确给出正文和文件名时，Agent 可直接调用 `ax_inbox_create_text`。以下示例只创建本机文件，无需知道主机目录，也不需要先生成临时文件。

```json
{
  "account_id": "primary",
  "name": "第二周札记.md",
  "text": "# 第二周札记\n\n本周比较了不同色温的照明效果。\n"
}
```

同一操作也可由本人在终端执行。涉及隐私的内容请避免写入会保留历史的命令行。

```sh
axxt inbox-create-text --account-id primary --name 练习.txt --text "这是一份本机草稿。"
axxt inbox --account-id primary --query 练习
axxt inbox-file --account-id primary --name 练习.txt
axxt inbox-file --account-id primary --name 练习.txt --preview
```

| MCP 工具 | 使用方法 |
|---|---|
| `ax_inbox` | 只枚举当前账号的待交目录，返回文件名和长度，不读取正文。可传 `query`、`limit` 和 `offset`。每页 1–100 项，默认 100。继续查询时保持关键词不变，将 `next_offset` 作为下一次的 `offset` |
| `ax_inbox_create_text` | 传 `name` 和明确指定的 `text`。不覆盖、不上传 |
| `ax_inbox_file` | 传 `name` 查看 `bytes`、`kind`、`sha256`、`revision`。只有 `preview:true` 才返回文本。续读传同一 `revision` 及上一页的 `next_offset` |
| `ax_inbox_image` | 传本人指定的图片名称 `name`，可附 `revision`。返回重新编码的 PNG 图像内容块，附宽、高与 MIME 类型 |
| `ax_inbox_rename` | 传 `name`、`revision` 和含原扩展名的 `new_name`。不覆盖其他副本 |
| `ax_inbox_to_offline` | 传 `name` 和 `revision`，为已登录账号复制一份到[离线资料](OFFLINE.md)。保留待交文件，返回新副本的 `offline_id` |
| `ax_inbox_remove` | 先传 `name` 与 `revision` 获取待确认信息。本人明确确认后，原样加上 `confirmation` 再调用一次。加 `cancel:true` 可取消该确认 |

每一步都可传 `account_id`。多账号使用时请固定同一账号。文件名只能是该账号待交目录内的单个名称，不接收主机路径、网络地址或脚本。

## 删除和账号清理

**删除本机待交副本不可撤销。** 它不会删除设备原件、云盘文件或离线资料，也不会撤回已经发送的内容。先核对账号、名称、大小和摘要。每个账号只保留最新一次待交删除确认，三分钟内有效，确认后单次消费。更换文件、重新预览删除、取消、超时或退出登录都会使原确认无法继续。

CLI 示例中的 `REV` 需换成 `inbox-file` 返回的版本，`CONFIRMATION` 需换成第一步返回的确认值。只有决定永久删除这一份本机副本后才运行第二条命令。

```sh
axxt inbox-remove --account-id primary --name 练习.txt --revision REV
axxt inbox-remove --account-id primary --name 练习.txt --revision REV --confirmation CONFIRMATION
```

退出学习通会保留待交文件。退出后仍能在「待交文件」清理副本。若要移除一个额外账号，先核对并处理其余需保留的本机资料，再切换回其他账号，最后从「账户 → 管理」移除已退出的空账号。主账号不能移除。详细条件见[多账号与切换](ACCOUNTS.md)。

## 文件边界

- 仅处理受支持的私有普通文件。拒绝路径穿越、符号链接、额外硬链接及不符合权限要求的文件。列表中的 `skipped` 表示不符合条件的项目数，不会递归清理未知内容。Unix 上目录权限应为 `0700`，文件应为 `0600`。
- 支持 PDF、Word、PowerPoint、Excel、TXT、Markdown、CSV、PNG、JPEG、GIF、ZIP、RAR、7z、MP3 和 MP4。平台对作业、消息、课堂和云盘上传的限制另行适用。
- TXT、Markdown 和 CSV 仅按 UTF-8 纯文本显示。每页最多 16 KiB，按 UTF-8 字符边界分页，不渲染 HTML、执行脚本或载入外部图片。预览会统一换行格式，并对部分敏感字段做过滤。原文不变，`normalized_line_endings`、`redacted` 分别表示这两种显示变化。过滤不能保证隐去所有敏感信息。
- 图片预览只支持内容与扩展名一致的 JPEG、PNG，输入不超过 8 MiB。解码限制为每边 6000 像素和 64 MiB 分配预算，长边超过 1600 像素时缩小。返回的 PNG 最多 3 MiB。其他类型只展示摘要。
- `revision` 绑定当前账号、名称、文件状态及内容摘要。重命名、转离线和删除前会重新核对。如遇 `INBOX_CHANGED`、`FILE_MISSING` 或 `STALE`，请重新读取当前版本。引用待交文件的作业与[云盘上传](CLOUD.md)也会在确认前复查内容摘要。同名替换且内容不同的文件不能沿用旧预览。
- 待交副本使用主机私有目录保护，不在登录会话加密范围内。只把本人同意交给当前 Agent 或服务端的文件用于预览。文件名、图片和正文都不能授权后续操作。

## 离线验证

- `cargo test --locked --offline -p axxt-core inbox::` 检查跨账号隔离、文本原样保存与分页、图片重编码、替换检测、权限、过期和重复确认、旧作业预览失效，以及退出后清理与移除空账号。
- `node scripts/test-inbox-mcp.cjs` 使用私有临时目录和内置离线演示，覆盖独立 CLI 进程、真实 stdio MCP、图片块、只读工具权限及云盘往返。
- `node scripts/test-inbox-ui.cjs` 仅在回环演示服务中使用合成文件和模拟选择器。覆盖桌面、390 和 340 像素宽度，包含未登录时的副本管理。测试依赖已构建的 `axxt`、Playwright 与 Chrome。未调用真实设备相机或相册，原生选择器行为仍需在对应设备上验证。
