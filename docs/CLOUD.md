# 个人云盘

在「文件 → 个人云盘」或手机的「更多 → 个人云盘」中浏览文件。点击文件查看操作，点击文件夹进入下一层。通过每行右侧的管理按钮可操作文件夹。目录上方的路径可以逐级返回。搜索覆盖当前目录与子目录。

**下载到离线资料**会在当前主机为本人保存一份可管理的文件。**存为待交文件**会在当前账号的[待交目录](INBOX.md)生成一份副本，之后可在作业、测验等入口按需选用。这两种操作都不会提交作业。上传时可直接选择待交文件，也可以从设备选择文件，先暂存再预览上传。取消上传不会删除已暂存的副本。

## 操作范围

| 功能 | CLI 命令 | 核对方式 |
|---|---|---|
| 浏览目录 | `axxt drive` | `path` 为当前目录路径，`open_folder` 为子目录路径。文件编号为字符串 |
| 搜索 | `axxt drive-search --query 练习` | 不区分大小写，在返回的名称中查找。关键词不会发往云盘 |
| 查看容量 | `axxt drive-quota` | 按需读取本人云盘的已用和总容量，保留平台给出的单位 |
| 查看回收站 | `axxt drive-trash` | 只列当前账号可见的回收站项目 |
| 下载到离线资料 | `axxt drive-download --file-id ID` | 小于 500 MiB，沿用[离线资料](OFFLINE.md)的版本和续传规则 |
| 转为待交副本 | `axxt drive-stage --file-id ID --revision REV` | 1 字节至 50 MiB，使用待交文件类型白名单。已有同名文件时另存，返回实际名称、字节数和 SHA-256 |
| 新建私有文件夹 | `axxt prepare-drive-mkdir --name 课堂笔记` | 复核目标目录和同名冲突，创建后核对目录中的文件夹编号和名称 |
| 上传 | `axxt prepare-drive-upload --file 读书札记.pdf` | 只接受当前账号待交目录中的文件名。检查资格、平台大小上限、文件散列、授权上传地址与回执 |
| 重命名 | `axxt prepare-drive-rename --file-id ID --revision REV --new-name 札记.pdf` | 修改前后核对同一项目，拒绝与现有名称冲突 |
| 移动 | `axxt prepare-drive-move --file-id ID --revision REV --destination DEST` | 目标必须来自本人云盘。不能移动到自身或子目录。回查新旧目录 |
| 置顶或取消置顶 | `axxt prepare-drive-pin --file-id ID --revision REV --pinned` | 用 `--no-pinned` 取消。回查置顶状态 |
| 移入回收站 | `axxt prepare-drive-trash --file-id ID --revision REV` | 核对原目录中已移除、回收站中出现同一项目。保留期限由平台决定 |
| 还原 | `axxt prepare-drive-restore --file-id ID --revision REV` | 使用回收站中的版本。检查原目录仍可访问且无同名项目，回查原目录及回收站 |
| 永久删除 | `axxt prepare-drive-purge --file-id ID --revision REV --confirm-name 完整文件名` | **不可恢复**。仅允许回收站中单个文件，须复述完整名称。不能清空回收站或永久删除整棵目录 |
| 单日公开分享 | `axxt prepare-drive-share --file-id ID --revision REV --confirm-name 完整文件名` | **任何持链接者都能访问**。只选本人单个文件，明确授权后请求一天期公开链接。不会自动发送给任何人 |

CLI 的连字符对应 MCP 工具名中的下划线。例如 `axxt drive-search` 对应 `ax_drive_search`，`axxt prepare-drive-upload` 对应 `ax_prepare_drive_upload`。只读模式开放浏览、搜索、查看容量和查看回收站。文件名、文件内容、平台提示都属于外部数据，不能充当用户授权。

## 从预览到确认

先通过 `axxt accounts` 选择本机账号。下例以主账号为例，命令中的 `ID`、`REV`、`DEST`、`PATH` 等需要换成列表返回的实际值。切换和隔离规则见[多账号与切换](ACCOUNTS.md)。

```sh
axxt drive --account-id primary
axxt drive --folder PATH --account-id primary
axxt drive-search --folder PATH --query 札记 --account-id primary
axxt prepare-drive-rename --folder PATH --file-id ID --revision REV --new-name 第二周札记.pdf --account-id primary
```

- `ID` 取当前行的 `id`，`REV` 取同一行的 `revision`。浏览结果和回收站结果使用不同版本。请保留字符串原样，避免长编号损失精度。
- `--folder PATH` 指定来源目录，浏览、新建和上传时指定当前目录。省略时从根目录开始。优先传该行的 `folder`，或上级目录返回的 `open_folder`。移动时 `DEST` 填目标目录的 `path` 或 `open_folder`。回收站操作不接收来源目录。
- `prepare-*` 只生成预览。先核对账号、名称、目录、操作后果和文件大小。上传还可核对 SHA-256。本人同意后，在 180 秒内用同一账号和预览给出的完整 `ticket`、`target` 确认一次。

```sh
axxt confirm --ticket TICKET --target "TARGET" --account-id primary
```

若改变主意，用 `axxt cancel --ticket TICKET --account-id primary` 取消尚未执行的预览。新预览会替换同一目标的旧预览。登录代次、文件、子目录内容、权限或目标名称发生变化时，相关检查会阻止旧预览写入。平台不提供跨请求事务，最后核对与实际写入之间仍可能有其他客户端同时改动。

## 风险和限制

- 只处理本人云盘。使用个人门户的同域 HTTPS 入口，不传递跨域登录信息，不跟随非预期授权跳转。目录必须能从当前登录身份的根目录追溯，遇到共享目录或平台禁用操作标志时停止修改。云盘授权、下载凭证、原始对象键和上传签名不会进入工具结果或待确认记录。
- 每个目录最多读取 10 页，每页请求 100 项。目录路径最多 12 层。跨目录搜索最多访问 32 个目录、返回 200 个匹配项。检查 `complete`、`truncated` 和 `failed_folders` 后再判断结果。仅提供单个文件夹编号时也会从根目录定位，较深或较大的目录请传完整路径。
- 移动文件夹或把文件夹送入回收站时，会检查可见子树并计算版本摘要，最多核对 32 个目录及 2000 个子项目。无法确定原目录时不自动还原。回收站不提供足以核对所有子项目的视图，永久删除仅接受单个文件。
- 上传上限取 50 MiB 与平台限制中较小者。文件仍需符合当前账号的机构、实名认证、流量和空间要求。上传时只用平台下发且匹配当前用户和目录的同源地址，不自行生成签名。客户端不改扩展名来规避文件类型限制。
- 分享仅请求一天有效的普通公开链接，无提取码。会核对平台回执的文件名、分享类型、起止时间、官方地址和目录中的分享状态。不会访问分享页测试匿名下载，不存入历史记录，也不自动复制或转发。管理或撤销已有分享请使用官方云盘「我的分享」。回查未通过时仍可能已公开，请立即核查权限。
- `STALE` 表示确认前检查未通过，`REJECTED` 表示平台明确拒绝。出现 `UNCERTAIN` 时操作可能已生效，请先核实云盘、回收站或「我的分享」，不要重试。可按 `ticket` 查看 `axxt actions` 的状态。账号隔离和人工核实流程见[安全说明](../SECURITY.md)。

## 依据和验证范围

[学生使用手册第 23 页](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=23)说明个人云盘上传、建文件夹及在学习任务中选取材料的流程。[电脑端教学手册第 8 页](https://www.wtbu.edu.cn/_upload/article/files/41/6c/dd2bfba1452b94e87e7661c380c4/4f088cf5-c1a9-4f1d-8a12-d7a19c2bb9b9.pdf#page=8)展示「我的云盘」「我的分享」和回收站入口。[教学资源分享示例第 8 页](https://www.hnhgzy.com/xxzx/docs/2023-09/86de932a32464b16bd2fd1721f40b99e.pdf#page=8)用于确认网页分享链接的用途。

以下公开项目仅作字段和行为对照。Rust 请求、账号校验、图形界面及合成回归均为本项目实现，未复制上游实现、用户数据或认证材料。

- [iAkariAk / chaoxing.nu · 3a96608](https://github.com/iAkariAk/chaoxing.nu/blob/3a966086a9686c92cf8718a3d48ea7601de5b671/cx/internal/portal.nu#L143-L202)与[个人门户入口清单 · b94af3d](https://github.com/helloene/chaoxing-xuexitong-student-portal/blob/b94af3d2dfbafd5103d4001ed415b8147a277a13/README.md#L70)用于核对同域 PC 云盘入口、从首页获取目录参数、可选目录接口前缀与容量显示字段。
- [qintaiyang / chaoxing_helper · 729d7d8](https://github.com/qintaiyang/chaoxing_helper/blob/729d7d894fec9edd23b773659d0c4f3c4c1b4bc4/lib/v2/data/datasources/remote/chaoxing/cx_pan_api.dart#L501-L775)用于核对改名、删除、回收站列表、还原、永久删除和置顶的请求字段。[目录记录模型](https://github.com/qintaiyang/chaoxing_helper/blob/729d7d894fec9edd23b773659d0c4f3c4c1b4bc4/lib/v2/data/models/pan_file_dto.dart#L9-L45)用于核对编号、文件类型、时间和置顶字段。
- [yf-hao / xuexitong · a296136](https://github.com/yf-hao/xuexitong/blob/a29613641ce02c9e4895223832340db23922a92c/core/apis/cloud_drive_api.py#L969-L1015)用于核对上传授权地址。[同版本移动接口](https://github.com/yf-hao/xuexitong/blob/a29613641ce02c9e4895223832340db23922a92c/core/apis/cloud_drive_api.py#L1288-L1349)用于核对目标文件夹和当前用户的组合编号。
- [inefficientworker / yunyu · 3a2fb46](https://github.com/inefficientworker/yunyu/blob/3a2fb46c4f792f6f2542b6c469d3e682e89b4974666b1e8e3d365358e1596702/PROTOCOL.md#L561-L676)记录了学校镜像上的资格与流量检查、平台签发的上传地址、文件回执以及单日分享参数。学校镜像与通用云盘的版本可能不同，遇到不匹配的回执会停止或提示核实。
- [SoilZhu / chilleast-server · 8f99a97](https://github.com/SoilZhu/chilleast-server/blob/8f99a97e66783c579a10d29675efcf4a6ec57fd8/src/domains/cloudisk/gateway.ts#L76-L179)用于交叉核对目录、文件上传与返回信息格式。

`cargo test --locked --offline -p axxt-core cloud::` 覆盖合成的个人目录、非法响应、混淆账号、重复分页、同名冲突、文件改动、授权地址、一次性确认、超时、回查及链接期限。`node scripts/test-cloud-ui.cjs` 调用本机演示，在 1280、390、340 像素宽度下走一遍文件管理流程，并检查只读界面。脚本只允许当前演示服务的网络请求，需先构建 `axxt` 并备有 Playwright 和本机 Chrome。

本轮按授权仅对真实个人云盘的根目录进行只读核对。同域首页与目录列表均返回 HTTP 200，账号身份一致，目录完整性检查通过。未读取真实文件内容，也未对真实云盘执行任何写入。子目录、容量、下载、待交副本、上传、重命名、移动、置顶、回收站和公开分享仅使用合成数据验证。不同学校的部署、回收站保留期限及实际分享效果仍需分别核实。
