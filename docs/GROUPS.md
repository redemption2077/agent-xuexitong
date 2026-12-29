# 分组任务

在「课堂 → 分组」选择任务，可以分别查看本人和小组的提交记录、组长权限以及批阅状态。小组提交可能改变全组的最终答案，请先和组员核对。个人作答的任务按本人记录处理。

## 在离线演示中试用

运行 `axxt ui --demo`，打开「校园一角 · 合作海报」。演示账号是蓝调组组长。在「任务正文」填写配色说明，点击「核对提交小组任务」。可以选择「返回修改」，也可以确认后点「查看最新记录」核对小组和本人两行状态。演示只修改本次进程内的模拟数据，不登录或访问真实课程。

真实操作使用一个独立的官方任务页。只想查看时选「打开官方任务页」。附件和富文本请使用学习通官方客户端，Android 独立窗口不转发文件选择请求。选「只填入官方页面」会在空白编辑区写入正文，官方页面可能自动暂存。请在打开的窗口继续编辑。选「核对提交小组任务」并确认后，程序会打开任务页、填入正文、尝试点击一次可见的提交按钮，再从平台读取提交记录。这三项操作各自独立。请勿在其他设备同时编辑同一任务。

## 工具与确认

| MCP 工具 | 参数和结果 |
| --- | --- |
| `ax_classroom` | 指定 `category="groups"`。用返回的 `course.key` 和 `id` 定位活动 |
| `ax_group_task` | 传 `course` 和 `activity_id`。读取 `revision`、`grouped`、`group_name`、`is_leader`、`leader_only`、`team_submission`、`my_submission` 和 `graded`。未知值为 `null` |
| `ax_prepare_group_open` | 传课程、活动和最新 `revision`。要求 `can_open=true`。确认后只打开官方入口 |
| `ax_prepare_group_fill` | 另传 `text`。要求 `can_edit=true`。确认后只填入并核对编辑区内容，返回 `phase=filled`，未点击提交 |
| `ax_prepare_group_submit` | 与填入使用相同参数。核对完整正文、小组、账号和影响范围后，单独确认正式提交 |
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

不要把预览当作授权。请完整展示 `preview.effect`、账号和目标，经本人确认后使用本次预览的确认凭据。演示中的打开和填入由模拟控件完成，不会创建真实窗口或保存个人草稿。

## 核实结果

- `opened` 表示打开或填入，`verified=false`。手工提交后需重新查询 `group_task`。
- `verified` 需要在同一活动和小组回查到本人已交状态（当前识别为 3）、本人身份和与预览完全一致的本人正文。分组时还要求小组记录显示已提交。只看到全组已交、按钮变化、页面提示或非空提交时间均不足以核实本次正文。
- `stale` 表示目标、权限、页面或内容发生变化，或者不能安全识别控件。编辑区可能触发官方暂存，请在原窗口核对。
- `uncertain` 表示未能核实结果。请在官方窗口检查二次确认、附件、提交记录和组内编辑历史，勿重发。若平台只提供状态，需本人核对正文。本机历史不会因为关闭窗口自动升级为已核实。
- 组长权限不明、已有提交或编辑记录、批阅状态不明、已有草稿或附件、不能唯一定位空白正文区、现场核验、学校限制等情况均停止自动填写或点击。系统不强制覆盖共享答案。客户端会在填入前和点击前重新读取记录。平台未提供已验证的原子版本锁，无法排除另一位成员在最后一次检查与点击之间提交。

## 实现和验证范围

桌面使用可见的独立 Chromium 窗口，正文经子进程的私有标准输入管道传递，不放入命令行、页面地址或窗口状态文件。iOS 和 Android 使用与考试页面互斥的独立官方视图。跨端共用固定的[页面控件适配](../crates/core/src/classroom/group/driver.js)和 [Rust 核验逻辑](../crates/core/src/classroom/group/controller.rs)。仅支持能够标识账号、任务与小组且可唯一识别的普通文本框或可编辑正文区。纯文本最多 3000 字，不接收标签、控制字符或敏感链接凭据。附件、复杂笔记编辑器、需要二次确认的页面交由本人处理。

`can_edit` 只表示当前读取的任务符合权限和状态条件。具体页面能否操作还取决于学校的布局和版本。没有验证可直接写入的公开提交接口，客户端不自行拼装提交请求。未使用真实账号或真实课堂联调，当前证据来自模拟协议、私有浏览器中的合成文档以及离线演示界面。合成页面验证的是可见控件的行为，不能证明线上页面提供相同的字段、控件或可回查的纯文本正文。

在具备 Chrome 或 Chromium 的桌面执行以下命令可复查演示流程。界面测试需要本机已有 `playwright-core` 和 Chrome。

```sh
cargo test --locked -p axxt-core classroom::group -- --include-ignored
cargo build --locked -p axxt
node scripts/test-classroom-ui.cjs
```

## 公开资料

- 超星的[分组任务使用说明](https://mooc1.chaoxing.com/mooc-ans/course/portal/vbG6pL49hF1QxsZpNvMNow%3D%3D?edit=false&knowledgeId=639844268)和[分组及批阅流程](https://mooc1.chaoxing.com/mooc-ans/ztnodedetailcontroller/visitnodedetail?courseId=232640499&knowledgeId=710004407)说明了组长提交、分组和编辑记录的影响。
- [lifegpc 公开的页面跳转行为](https://github.com/lifegpc/fuckchaoxing/blob/f9ce7a3949e1754f5f38b578a5a099bbf7d8b738/js%28origin%29/notice.js#L348-L390)用于对照入口选择。分组与个人、新旧编辑器、作答与详情页组成八种入口。没有从外部参数接受任意页面地址。
- [Kelejun / XATUHelper](https://github.com/Kelejun/XATUHelper/blob/54e3f0f94173d2c883d7eba9301b7db9c3a9e122/XatuHelper/Services/ChaoxingService.swift#L642-L661)和 [fo0kie / homework-together](https://github.com/fo0kie/homework-together/blob/72fa00209988f65b41eea9e35e7e617cab89c5f8/extension/backend/adapters/chaoxing.js#L238-L254)用于核对本人和小组记录、批阅标志及提交历史的读取行为。

以上项目只作公开字段和行为对照，未复制上游实现、题库或测试数据。组长权限字段、正文回执字段和具体编辑控件须以实际页面为准。
