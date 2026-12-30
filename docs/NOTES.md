# 笔记与收藏

在桌面侧栏或手机的「更多」里打开「笔记与收藏」。默认显示当前账号的本机笔记。点「学习通笔记」才会访问平台的笔记服务。也可在课程详情打开「课程笔记与收藏」，新建笔记时自动带入当前课程和班号。

| 范围 | 可以做什么 | 数据去向 |
| --- | --- | --- |
| 本机笔记 | 新建、编辑、置顶、分本、标签、课程关联、组合搜索、分页 | 当前账号在运行主机上的私有目录 |
| 本机收藏 | 收藏笔记、无查询参数的 HTTPS 链接或课程，也可收藏平台笔记的文字副本 | 独立的本机标记，不改变学习通的收藏状态 |
| 回收站 | 查看、恢复、核对完整标题后永久删除一条本机记录 | 还原时保留原笔记本、标签、置顶和收藏状态 |
| 学习通笔记 | 逐层浏览本人的平台笔记本，检索已读到的标题和摘要，查看文字，保存单条本机副本 | 主动查询学习通。返回的收藏本只读 |
| 平台新建 | 在选定的普通笔记本下新建子笔记本或纯文本笔记 | 核对当前账号、完整路径、标题及正文后逐次确认，平台的可见范围和共享设置继续生效 |
| 导出 | 将单条或当前筛选的全部本机笔记保存为 Markdown 或 JSON，包含筛选结果的所有分页 | 运行主机的下载目录，并登记到该账号的离线资料。文件是明文，已导出的文件独立保留 |

## 管理本机记录

本机功能需要该账号保存的登录会话。日常检索、写入和导出不发起平台请求。点击「选择我的课程」会使用当前账号的课程列表，首次读取可能需要联网。离线时仍可整理已有课程关联。

在网页或桌面端编辑时，离开前会提示确认是否放弃未保存的输入。同一条记录在别处被修改后，旧版本不能覆盖新版。可以保留当前输入另存一条。标签用中文或英文逗号分隔。笔记本「未分类」不可改名或移除。自建笔记本须先移走包括回收站在内的全部条目。

以下命令以当前账号为例。可在每条命令后加 `--account-id` 和 `axxt accounts` 返回的本机账号编号。使用 MCP 时调用相应的 `ax_` 加下划线名称。示例中尖括号内容需换成上一步返回值，命令行可能留存历史，个人内容建议通过图形界面填写。

```sh
axxt save-notebook --name '设计观察'
axxt save-note --title '构图练习' --body '比较两种构图的留白。' --notebook-id '<笔记本编号>' --tags '["课堂","观察"]' --favorite
axxt notes --query '构图' --tag '观察' --favorites
axxt note --note-id '<笔记编号>'
axxt save-note --note-id '<笔记编号>' --revision '<最新版本>' --pinned
axxt export-notes --tag '观察' --format markdown
axxt export-notes --note-id '<笔记编号>' --format json
axxt trash-note --note-id '<笔记编号>' --revision '<最新版本>'
axxt notes --trash
axxt restore-note --note-id '<笔记编号>' --revision '<回收站中的版本>'
```

- `save_note` 更新时只改明确提供的字段。传 `tags=[]` 可清空标签。课程关联使用 `courses` 中的精确 `key`，如 `11:21`。`course_name` 为本机显示名称。收藏链接保存在 `reference`，不会自动访问。
- 本机单条标题最多 160 字，正文最多 50,000 字，最多 20 个不重复标签，每个不超过 32 字。拒绝控制字符、携带查询参数的链接和明显的凭据字段，避免本地保存后回读时被静默替换。笔记正文按文本显示。
- 每账号最多 256 个自建笔记本、10,000 条记录。记录数据总量和单次导出各限 32 MiB，超过导出限制时可拆分。Markdown 文件将正文放入文本代码块，避免导出时激活外部图片或嵌入代码。JSON 是可读档案，目前不提供导入本机 JSON 档案的命令。
- `purge_note` 仅处理回收站中的单条记录，要求最新版本、完整标题及 `permanent=true`。永久删除不会清理其他导出文件或备份，也无法保证系统存储介质上无残留。
- 本机库为账号目录下的 `rust-notes.sqlite3`，绑定本机账号和已验证的学习通身份。退出登录后内容保留，需原身份重新登录才能继续访问。存在笔记、回收站条目、自建笔记本或下载文件时不可移除账号。仅打开一个新账号的空笔记列表不会创建数据库。
- 私有目录权限与登录凭据加密是分开的。笔记库和导出文件不受 `AXXT_KEY_FILE` 的凭据加密保护。应保护运行主机、备份和服务密钥。具有本服务读取权限的客户端也能读取笔记。

## 学习通平台笔记

平台接口使用登录会话，重新核验身份。只接受从本人根目录逐层解析的路径，最多八层。对于平台返回的收藏本，按 `category=5` 识别并限制为只读。平台不返回的收藏类型没有列在这里。普通笔记和置顶结果按编号合并，明确重复冲突时停止。单层最多列出 1,000 项，`partial=true` 时当前范围可能未列全，不允许据此判断「平台一定没有这条笔记」。搜索限当前返回的标题和摘要。

```sh
axxt cloud-notebooks
axxt cloud-notebooks --folder-path '<平台返回的 folder_path>'
axxt cloud-notes --folder-path '<平台返回的 folder_path>' --query '构图'
axxt cloud-note --folder-path '<平台返回的 folder_path>' --note-id '<平台笔记编号>'
axxt import-cloud-note --folder-path '<平台返回的 folder_path>' --note-id '<平台笔记编号>' --revision '<详情版本>' --favorite
```

读取平台笔记只取列表和可见文字，不还原图片、语音、附件、协作编辑结构或其他软件的加密内容。保存副本前会重新读取并比较版本。已保存的原件不可重复导入，避免覆盖本机修改。复制后各自独立。

在普通笔记本里点击「新建平台笔记」或「新建子笔记本」。也可以从本机笔记详情选「在学习通新建副本」。新建只发送预览中显示的标题和纯文本正文，不传本机标签、收藏标记或关联课程。没有自动上传、持续同步、编辑旧平台笔记、删除平台内容或改变共享权限的功能。首次建根目录、原富文本或共享设置请在官方客户端处理。

```sh
axxt prepare-cloud-note --folder-path '<现有笔记本路径>' --title '构图练习' --body '比较两种构图的留白。'
axxt prepare-cloud-notebook --folder-path '<现有笔记本路径>' --name '第二周'
```

上面两条分别生成独立预览。每次预览有效 180 秒，确认时使用同一账号的 `confirm` 和原样返回的 `ticket`、`target`。可用 `cancel` 放弃。路径、名称或身份变化会中止操作。提交后重新查询列表，普通笔记还核对正文。仅 `verified` 表示回查一致。遇到 `uncertain` 请先在学习通核对，勿重复提交。平台笔记标题最多 120 字、正文最多 18,000 个 UTF-16 单元，平台子笔记本名称最多 80 字。不接受带尖括号的富文本。

## 验证范围和资料来源

这里的「平台」表示实现了对应的请求和回查逻辑。开发与回归只使用隔离的 `axxt ui --demo` 和合成数据，未登录真实账号。不同学校、平台版本、风控、共享权限与富文本存储差异仍需要由账号所有者在实际环境核验。验证或权限限制会停止操作，不尝试绕过。

- [江苏第二师范学院学生使用手册](https://szzx.jssnu.edu.cn/2025/0403/c3295a67138/page.htm)说明课程学习笔记场景。[海南工商职业学院学习通使用手册](https://tsg.hntbc.edu.cn/2018_04/24_00/content-9825.shtml)说明私有笔记和共享笔记的区别。
- [windy664/chaoxing-notes，固定提交 e1fce88](https://github.com/windy664/chaoxing-notes/blob/e1fce88bef38abb793d21718ac4e287ced228e31/src/chaoxing.rs#L203-L307)用于核对 PC 端目录、笔记列表、文字详情和子笔记本创建请求的路径、字段与响应位置。[同一版本的新建请求](https://github.com/windy664/chaoxing-notes/blob/e1fce88bef38abb793d21718ac4e287ced228e31/src/chaoxing.rs#L426-L437)和[文档结构说明](https://github.com/windy664/chaoxing-notes/blob/e1fce88bef38abb793d21718ac4e287ced228e31/src/ydoc.rs#L1-L16)用于核对新建纯文本的文档类型与字段名。
- [iAkariAk/chaoxing.nu，固定提交 3a96608](https://github.com/iAkariAk/chaoxing.nu/blob/3a966086a9686c92cf8718a3d48ea7601de5b671/cx/internal/feeds.nu#L37-L73)用于识别平台返回的收藏本，[列表参数](https://github.com/iAkariAk/chaoxing.nu/blob/3a966086a9686c92cf8718a3d48ea7601de5b671/cx/internal/feeds.nu#L109-L146)用于核对置顶、收藏及分页标记。
- [Yjs 文档更新](https://docs.yjs.dev/api/document-updates)和 [XML 文档片段](https://docs.yjs.dev/api/shared-types/y.xmlfragment)为序列化依据。使用 Yjs 13.6.27 独立生成 ASCII、中文、换行与表情的测试向量。产品只实现新建时的最小快照，未复制第三方代码、引入上游程序或复用浏览器配置。

```sh
cargo test --locked --offline -p axxt-core notes::
cargo build --locked --offline -p axxt
node scripts/test-notes-ui.cjs
```

浏览器测试使用开发环境的 Playwright Core 与 Chrome，覆盖桌面、手机、只读服务、确认和取消。Rust 测试还核验重复提交、回执丢失、账号切换、文件保护、回收恢复和旧版本冲突。
