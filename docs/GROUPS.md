# 分组任务

在「课堂 → 分组」选择任务，可以分别查看本人和小组的提交记录、组长权限以及批阅状态。小组提交可能改变全组的最终答案，请先和组员核对。个人作答的任务按本人记录处理。

## 在离线演示中试用

运行 `axxt ui --demo`，打开「校园一角 · 合作海报」。演示账号是蓝调组组长。在「任务正文」填写配色说明，点击「核对提交小组任务」。可以选择「返回修改」，也可以确认后点「查看最新记录」核对小组和本人两行状态。演示只修改本次进程内的模拟数据，不登录或访问真实课程。

「写生练习 · 自选分组」演示尚未分组的状态。可以加入一个未满的小组，或者以教师允许的建组人身份创建小组。两者都只操作当前账号，不代选其他学生。成功后点击「查看最新记录」核对所属小组和身份。

## 草稿与附件

「保存本人草稿」只识别官方页面上可区分的暂存控件。要继续编辑，先刷新任务，在正文区核对载入的本人草稿。仅在平台明确给出本人身份、未交状态和一致的纯文本草稿时允许替换。预览同时列出原文和新正文。任一组员的共享草稿、富文本、已有附件、已提交或正在批阅的答案均受保护。

正式提交与只填入可以带一个当前账号的待交文件。可直接选择文件，也可从待交目录挑选。支持 8 MiB 以内的 PNG、JPEG、PDF、UTF-8 TXT、DOCX、PPTX 和 XLSX，按文件名、字节数、文件头和内容摘要核对。Office 文档只做容器文件头检查。选择文件会先在运行主机的当前账号暂存，取消预览或移除选择会保留副本。正文草稿不保存附件。请仅选择允许交给该小组和课程的内容。

真实操作在独立、可见的官方页面进行。仅打开不带入客户端编辑区的文字。确认带附件的操作后，选择文件可能立即触发平台上传。只填入会在官方编辑区核对文字和所选文件，不点击正式提交。需要二次确认、特殊笔记编辑器、多文件、超过上限的文件或无法识别的控件时，请本人在官方客户端处理。请勿同时在多台设备编辑。

大于 256 KiB 的附件按原始字节偏移依次传入同一页面的同一个文件控件。每段最多 256 KiB，8 MiB 正好 32 段。传输期间请保持该页在前台。分块阶段不触发选择文件事件，到齐后只选择一次。若页面已切换、控件被替换、传输中断或本次确认过期，程序不会重复点击。文件内容不写入窗口状态、命令行或操作日志。

## 工具与确认

| MCP 工具 | 参数和结果 |
| --- | --- |
| `ax_classroom` | 指定 `category="groups"`。用返回的 `course.key` 和 `id` 定位活动 |
| `ax_group_task` | 传 `course` 和 `activity_id`。读取 `revision`、`my_draft`、`group_choices`、`grouped`、`group_name`、`is_leader`、`leader_only`、`team_submission`、`my_submission` 和 `graded`。未知值为 `null` |
| `ax_prepare_group_open` | 传课程、活动和最新 `revision`。要求 `can_open=true`。确认后只打开官方入口 |
| `ax_prepare_group_fill` | 另传 `text` 和可选 `file`（仅文件名）。要求 `can_edit=true`。确认后只填入并核对编辑区内容，返回 `phase=filled`，未点击提交 |
| `ax_prepare_group_submit` | 与填入使用相同参数。核对完整正文、小组、账号和影响范围后，单独确认正式提交 |
| `ax_prepare_group_draft` | 核对 `text`，保存或修改本人纯文本草稿，不含附件 |
| `ax_prepare_group_join` | 传 `group_name`，只在本人未分组且官方页面中有唯一匹配的可用小组时尝试加入 |
| `ax_prepare_group_create` | 传 `group_name`，仅在平台明确允许建组且无需为其他人选择分组时进行 |
| `ax_confirm`、`ax_cancel`、`ax_actions` | 在同一账号下用原样的 `ticket` 和 `target` 确认一次，用 `ticket` 取消或查本机记录 |

只读查询和预览都不会启动浏览器。预览有效期为 90 秒，版本绑定账号、登录会话、课程班级、任务内容、小组身份、权限和作答记录。若同一账号、同一任务再次预览填写或提交，以新预览为准。仅打开任务页使用单独的预览，可用于核实上次结果。批量预览只支持正式提交工具，使用工具名 `prepare_group_submit`，同一批次禁止多个账号重复提交同一班级活动的同一小组答案。

通过 `axxt demo mcp` 在同一进程中验证时，先用以下参数调用 `ax_group_task`。

```json
{"account_id":"primary","course":"11:21","activity_id":"68"}
```

本人选择正式提交时，使用刚刚读取的版本生成预览。

```json
{
  "account_id": "primary",
  "course": "11:21",
  "activity_id": "68",
  "revision": "替换为同一账号刚刚读取的 revision",
  "text": "用橙色窗光衬托蓝灰色墙面。"
}
```

不要把预览当作授权。请完整展示 `preview.effect`、账号和目标，经本人确认后使用本次预览的确认凭据。演示打开与填入仅操作模拟控件，草稿、归组和提交回执只保留在演示进程中。模拟上传时不会把文件发送给学习通。

## 核实结果

- `opened` 表示打开或填入，`verified=false`。手工提交后需重新查询 `group_task`。
- 正式提交的 `verified` 需要在同一活动和小组回查到本人已交状态（当前识别为 3）、本人身份和与预览完全一致的本人正文。分组时还要求小组记录显示已提交。只看到全组已交、按钮变化、页面提示或非空提交时间均不足以核实本次正文。带附件提交还需本人记录返回唯一匹配的文件名、大小和 SHA-256。若平台只回显文件名，即使上传控件显示成功，也只返回待核实。
- 草稿、加入和创建分别回查本人未交正文、本人所在组、本人新组及组长身份。其 `phase` 分别为 `draft_saved`、`joined` 和 `created`，均不代表作答已提交。
- `stale` 表示目标、权限、页面或内容发生变化，或者不能安全识别控件。编辑区可能触发官方暂存，请在原窗口核对。
- `uncertain` 表示未能核实结果。请在官方窗口检查二次确认、附件、提交记录和组内编辑历史，勿重发。若平台只提供状态，需本人核对正文。本机历史不会因为关闭窗口自动升级为已核实。
- 组长权限不明、已有提交或编辑记录、批阅状态不明、已有未经核实的草稿或附件、不能唯一定位本人编辑区、现场核验、学校限制等情况均停止自动填写或点击。系统不强制覆盖共享答案。客户端会在填入前和点击前重新读取记录。平台未提供已验证的原子版本锁，无法排除另一位成员在最后一次检查与点击之间提交。

## 实现和验证范围

桌面使用可见的独立 Chromium 窗口，正文经子进程的私有标准输入管道传递，不放入命令行、页面地址或窗口状态文件。iOS 和 Android 使用与考试页面互斥的独立官方视图。跨端共用固定的[页面控件适配](../crates/core/src/classroom/group/driver.js)和 [Rust 核验逻辑](../crates/core/src/classroom/group/controller.rs)。绑定账号、任务与小组，普通编辑区、个人草稿和分组按钮必须可以唯一识别。纯文本最多 3000 字，不接收标签、控制字符或敏感链接凭据。附件只交给同一编辑区明确的文件选择控件。正式提交前再读取所选文件的全部字节。同名同大小的替换文件也会停止提交。阅读和组队不传文件。

`can_edit` 只表示当前读取的任务符合权限和状态条件。具体页面能否操作还取决于学校的布局和版本。未验证可直接写入的公开提交、草稿和组队接口，客户端不自行拼装写请求。可用分组、建组许可和本人草稿只从平台已返回的数据中读取。字段可能缺失，未明确允许建组时不提供创建入口。加入只按用户指定的唯一组名与可用的组号匹配，未操作邀请、移除组员、转让组长或退出小组。未使用真实账号或真实课堂联调，当前证据来自模拟协议、私有浏览器中的合成文档以及离线演示界面。合成页面验证的是可见控件的行为，不能证明线上页面提供相同的字段、控件或可回查的纯文本正文。

在具备 Chrome 或 Chromium 的桌面执行以下命令可复查演示流程。界面测试需要本机已有 `playwright-core` 和 Chrome。

```sh
cargo test --locked -p axxt-core classroom::group -- --include-ignored
cargo build --locked -p axxt
node scripts/test-classroom-ui.cjs
node scripts/test-group-editor-ui.cjs
node scripts/test-study-mcp.cjs
```

## 公开资料

- [学生使用指南（电脑端）第 55 至 56 页](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=55)说明分组任务、自选加入和截止前编辑的含义。[分组任务说明第 42 页](https://www.jvic.edu.cn/_upload/article/files/d9/cc/a2d88b9f4a95a5d5ce5f051d1110/dda41f11-fe17-46f6-b7ad-fe6543d7bd2e.pdf#page=42)展示了自选分组的名称、人数和加入按钮。[教师操作资料第 29 页](https://cdn.gzslits.com.cn/gzslitswww/file/167696259542557722.pdf#page=29)说明组长建组通常需要线下指定。这些资料不保证网页有可识别的草稿、建组或附件控件。
- 超星的[分组任务使用说明](https://mooc1.chaoxing.com/mooc-ans/course/portal/vbG6pL49hF1QxsZpNvMNow%3D%3D?edit=false&knowledgeId=639844268)和[分组及批阅流程](https://mooc1.chaoxing.com/mooc-ans/ztnodedetailcontroller/visitnodedetail?courseId=232640499&knowledgeId=710004407)说明了组长提交、分组和编辑记录的影响。
- [lifegpc 公开的页面跳转行为](https://github.com/lifegpc/fuckchaoxing/blob/f9ce7a3949e1754f5f38b578a5a099bbf7d8b738/js%28origin%29/notice.js#L348-L390)用于对照入口选择。分组与个人、新旧编辑器、作答与详情页组成八种入口。没有从外部参数接受任意页面地址。
- [Kelejun / XATUHelper](https://github.com/Kelejun/XATUHelper/blob/54e3f0f94173d2c883d7eba9301b7db9c3a9e122/XatuHelper/Services/ChaoxingService.swift#L642-L661)和 [fo0kie / homework-together](https://github.com/fo0kie/homework-together/blob/72fa00209988f65b41eea9e35e7e617cab89c5f8/extension/backend/adapters/chaoxing.js#L238-L254)用于核对本人和小组记录、批阅标志及提交历史的读取行为。

以上项目只作公开字段和行为对照，未复制上游实现、题库或测试数据。组长权限字段、正文回执字段和具体编辑控件须以实际页面为准。
