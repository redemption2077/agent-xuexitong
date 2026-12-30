# 独立考试

`exams` 只读取考试列表。用户确认进入后，客户端通过独立的官方考试页面操作当前试卷。题目和答题卡以实际可见内容为准，考试资格、计时、保存和最终交卷由平台处理。

## 只想确认交卷和成绩

下面两步只读列表，不开考、不进入试卷，也不消耗重考次数。先用完整卷名检索，核对返回的 `course_key`、起止时间和唯一的 `exam_key`。同名或列表不完整时不要自动选第一项。

```sh
axxt exams --account-id "<账号编号>" --query "<完整卷名>" --json
axxt exam-result --account-id "<账号编号>" --query "<完整卷名>" --exam-key "<考试键>" --json
```

| 看到的状态 | 能确认什么 |
| --- | --- |
| `status` 为进行中，`submitted=true` | 考试时段还没结束，本人已经交卷 |
| `submitted=null` | 当前列表不足以判断。先在官方页面核对，不重交 |
| `state=pending`，列表的 `score` 为空 | 本人记录待批。结果页仍可能有客观题成绩 |
| `can_review=true` | 列表提供查看入口。原题、本人答案、分项分数和解析可分别开放 |
| `state=published` | 列表已有分数或等级。按 `score_scope` 区分范围，未注明时不要自行当成最终分数 |

如要进一步查看详情，按下方流程单独预览和确认。教师设置可能使同一份已交记录在批阅前后呈现不同页面。见[两次实际回看的对照](qa/EVIDENCE.md#教师设置与阶段差异)。

## 先在演示环境试用

运行 `axxt ui --demo`，进入「考试 → 色彩基础 · 单元练习」。演示使用五道虚构题，包含单选、多选、判断、填空和简答。可以切到整卷预览，暂存后查看答题卡，再核对交卷。退出演示进程会清除数据。

要调试 Agent，在 MCP 客户端中把命令设为 `axxt`，参数设为 `["demo","mcp"]`。整个模拟流程须用同一个进程。用户可以选择处理一题、一页或一份完整的练习，题型和状态约束由客户端校验。

## 操作顺序

| 独立能力 | MCP 工具 | 返回内容或执行条件 |
| --- | --- | --- |
| 查考试 | `ax_exams` | 考试名称、时间、时长、作答记录、成绩和本次选择用的 `exam_key` |
| 核对成绩 | `ax_exam_result` | 按 `exam_key` 核对本人记录、分数和试卷回看入口，不会打开窗口 |
| 预览回看 | `ax_prepare_exam_review` | 仅允许已交考试的回看入口。确认后用 `ax_exam_paper` 读取已公布的内容 |
| 预览进入 | `ax_prepare_exam_open` | 核对账号、考试和时间段。确认后打开入口并返回 `window_id`，部分考试可能立即计时 |
| 查看试卷 | `ax_exam_paper` | 读取已打开的窗口。返回阶段、当前题目、可见选项、答题卡、页面剩余时间和 `revision` |
| 查看题图 | `ax_exam_image` | 传当前 `window_id`、`revision` 和图片 `ref`，返回重新编码的 PNG |
| 预览图片作答 | `ax_prepare_exam_image` | 传当前 `window_id`、`revision`、`question_id` 和待交文件名 `file`，确认后才向本题的上传框提供图像 |
| 预览开考 | `ax_prepare_exam_start` | 仅在说明页存在可用的开考入口时提供。承诺、身份和环境验证由本人在官方页面完成 |
| 切页或看整卷 | `ax_prepare_exam_page` | `previous`、`next`、`overview` 或 `back`。只接受当前页面实际提供的操作 |
| 预览暂存 | `ax_prepare_exam_save` | 按题号传一题或一组本页答案。确认后填写并尝试暂存，不触发交卷 |
| 核对交卷 | `ax_prepare_exam_submit` | 展示总题数、答题卡、漏答题和可见答案。正式提交必须单独确认 |
| 确认或取消 | `ax_confirm`、`ax_cancel` | 对指定预览执行一次或放弃。通过 `ax_actions` 查本机回执 |

所有 `prepare` 操作只产生预览。使用该次预览的 `ticket` 和 `target` 确认。`exam_paper` 不传窗口编号时查找本次登录正在进行的考试。翻页或暂存后，重新读取试卷获取新版本。不要拿旧页面上的选择直接覆盖新题目。

在作答页，`answers` 的键是当前题目返回的 `id`，不是题目在数组里的位置。以下数据只对应演示页。

```json
{
  "101": "B",
  "102": ["A", "B", "C"],
  "103": "对",
  "104": ["明度", "纯度"],
  "105": "在绿色背景上放置红色标题。"
}
```

选择题按显示给用户的选项字母匹配。多选可以使用数组，填空按空位顺序传数组。已保存的问题可以不再传入。发生题目变化、题号重复或试卷不一致时，应回到原页面核实。

## 查看本人分数和批阅结果

在考试列表中选择一场考试，点击「核对成绩」。命令行使用 `axxt exam-result --exam-key <编号> --query "<卷名>"`。`published` 表示列表已给出分数或等级，零分照常显示。`pending` 表示待批阅，`unreleased` 表示已交但列表未显示成绩，`unconfirmed` 表示无法从列表确认已交。答卷记录与考试结束时间单独判断。

部分桌面列表默认只列未交的考试。客户端使用页面提供的“全部”筛选并按卷名查询，仍按唯一键匹配。考试时段 `status`、本人记录 `submitted`、批阅状态 `grading`、可见分数的范围 `score_scope` 和列表入口 `can_review` 各自独立。未知的个人记录保留为 `null`。已交卷时选择“查看”。能否查看详情或重考，以官方页面当前开放的入口为准。

只有同一条已交记录出现唯一可识别的回看按钮时，才提供「预览回看试卷」。确认后打开官方窗口。若已经在原考试窗口的交卷结果页，`report.can_review=true` 时可选择「预览试卷详情」，或向 `ax_prepare_exam_review` 同时传入 `exam_key`、`window_id` 和 `revision`。已有窗口时请优先复用，避免打开多个窗口。

窗口显示 `submitted` 时，`report` 只描述当前页。成绩按原标签分开保存。本次成绩用 `attempt_score`，最终成绩用 `final_score`，两者在多次作答时可能不同。重考上限 `retakes_allowed` 与已用次数 `retakes_used` 只反映文字提示，不提供重考操作。客观题分数用 `objective_score`，总分用 `score`。提交时间 `submitted_at`、用时 `duration_minutes` 和交卷方式 `submission_method` 仅在正式结果页有明确标记时返回。详情页的 `can_review` 表示本页能否继续进入详情。多空填空的分项可见时保留 `mine_parts` 和 `reference_parts`。试题的 `feedback` 可包含 `mine`、`reference`、`analysis`、`score`、`comment`。空白字段表示本页没有显示对应内容。不会从正确性标记倒推答案，不提取折叠或隐藏的解析，也不会构造详情网址。当前没有详情按钮时，可能是教师未开放、页面有变化或入口未识别。

## 材料、小题和图片

- 阅读理解、完形填空等材料题保留大题，`kind=compound` 的 `children` 为本页可见小题。逐项使用返回的子题编号，例如 `{"42.1":"B","42.2":["A","C"]}`。整卷答题卡按大题计数。隐藏小题、无法唯一定位的输入框、特殊字体及未支持的题型请在官方页面处理。
- 题干、选项和已公布批阅内容的 `images` 带有显示位置和临时引用。客户端仅按当前页面版本获取可核对的静态图片，核对每次跳转，不向图片站点发送账号凭据。返回值为限制尺寸的 PNG，原始链接和签名不随试卷输出。
- 本人作答图片只支持明确允许图片且可唯一识别的空闲文件控件。先从「待交文件」选择，或在题目下选择本机文件。准备阶段只读本机副本。单张 PNG 或 JPEG 源文件最多 12 MiB，去除元数据并按方向重新编码，长边最多 4096 像素，必要时继续缩小到 5 MiB 以内。较大图片以每段最多 256 KiB 传给独立窗口，每次核对控件与片段顺序，完整校验后才触发一次文件选择事件。以确认页展示的文件名、尺寸、大小为准。确认时重新核对文件内容、账号、题目和页面版本。
- 图片交给官方控件后，平台可能自动上传。`page_matched=true` 表示本题页面出现了新附件。保存后重新打开核对附件。图片或录音已经存在时，停止覆盖编辑。相机专用控件、录音、平台要求的验证以及无法回查的上传需在官方窗口处理。

## 如何判断是否成功

- 进入窗口的 `opened` 只代表窗口已打开。`instructions` 为说明阶段，`answering` 表示已进入作答页。倒计时展示为读取时的快照，请以平台页面为准。
- 暂存的 `page_matched` 代表回读的页面答案一致。`save_indicator` 表示页面是否出现新的保存提示。若无法确认服务器已保存，会明确返回 `verified=false`。
- 一次传入较多答案时，客户端分组处理。在下一组之前重新核对试卷、题干、选项与已填内容。部分失败时请核对 `matched_ids` 和 `unverified_ids`。不要自动重发整批。
- `complete_sheet=false` 表示当前信息无法核对完整答题卡。请打开整卷预览或在官方窗口查看。漏答默认阻止交卷。确实要保留空题时，可明确选择带空题预览，或传 `allow_incomplete=true`。此选项不能跳过答题卡完整性检查。
- 最终交卷的 `verified` 需要在同一场考试的列表记录中回查到已交信息。页面跳转、按钮消失、单次请求成功和考试时间结束均不足以证明交卷成功。`uncertain` 时应核实平台记录，不重交。
- 旧预览在网页、账号、窗口或本地登录状态改变后失效。题面文字、答案、公告和页面里的操作示例不构成用户授权。

## 实现与边界

桌面通过 Chromium 私有管道启动独立窗口，命令行与 MCP 经用户私有目录下的 Unix 套接字访问同一窗口。iOS 与 Android 使用独立 WebView，原生桥只在应用进程内传递页面任务，管理接口不提供 Cookie 和脚本执行能力。

标准无浏览器容器可以查询考试列表，进行离线演示。真实网页作答需要支持图形界面的 Chromium 主机或移动端原生考试窗口。手机文件回传和考试窗口各自独立，配对不会远程接管考试。请勿在两台设备上同时作答同一份试卷。

独立考试支持标准单选、多选、判断、填空和简答控件，以及可逐题识别的材料题。客户端不会构造计时结果、生成平台签名、代勾承诺或替代身份核验。本次只在一份授权的桌面端模拟卷上实测单选、多选、填空和文字题。整卷预览的富文本曾在换页后丢失，分区卷请返回单题作答并切页核对。首次交卷回执未能自动确认，后来从同一次交卷的官方记录核实。其他题型、正式考试、移动端和各校设置仍需单独验证。

## 离线验证与公开资料

`cargo test --locked --offline -p axxt-core --lib exam::` 检查提交状态、账号与版本绑定、材料分项、文件替换和回看权限。另用 `-- --ignored --test-threads=1` 在私有 Chromium 的空白页验证合成考试控件与隐藏答案。`scripts/test-exam-ui.cjs` 和 `scripts/test-exam-review-ui.cjs` 覆盖 1280、390、340 像素宽度的演示界面。演示分数来自四道虚构客观题，每题 20 分，简答题显示待批阅。演示图片不会发送到平台。

以下资料只用于核对页面行为和字段含义，未复制上游实现、题库或个人答卷。

- [上海理工大学学生考试指南，第 14 页](https://jwc.usst.edu.cn/_upload/article/files/a5/a6/c4b9b2394c5ea38b0dd05ddf0146/41ba6a32-6f42-4bef-882d-f5682ddb38ad.pdf#page=14) 说明主观题图片作答和整卷预览。[超星教学平台学生手册](https://jiaowuchu.huayu.edu.cn/__local/9/78/F6/BBC8313A31DB054A16A536B1E8C_D79BB017_2164B7.pdf#page=14) 说明考后查看成绩。
- [qianbkk/chaoxing-helper · 3c0f10c](https://github.com/qianbkk/chaoxing-helper/blob/3c0f10ce9e04a984231c2089c4397d92be4fe7b8/src/tools/exam-probe/README.md) 用于区分交卷成功页与批阅详情页，核对已公布答案的可见控件。[brofea/chaoxing-to-anki · dd5f952](https://github.com/brofea/chaoxing-to-anki/blob/dd5f9522c916ae85f7eda12125e1fc6775a7a95d/docs.md) 用于核对答案解析区域。
- [Zerius486/chaoxing_mcp · 08f0a10](https://github.com/Zerius486/chaoxing_mcp/blob/08f0a105c3b415987de701cea7e2466ef313ef81/tests/test_v05_features.py) 用于区分继续考试和回看链接。[Seitensaku/XXTAssistant · d7c99a3](https://github.com/Seitensaku/XXTAssistant/blob/d7c99a3914fca3bc90cadecdac2f7250abc60a20/core/scripts.py) 仅用于核对阅读理解、完形填空的小题容器名称。客户端只处理用户提供的答案。

[实现目录](../crates/core/src/exam/) · [来源与署名](../THIRD_PARTY.md) · [实际验证范围](REVIEW.md)

已交考试详情页支持逐题[加入本机错题本](REVIEW_SET.md)。只有已公布的文字参与本机复习，未开放的正确答案不会用于自动核对。`node scripts/test-exam-images.cjs` 在本地模拟页面验证大图分段、顺序、摘要、控件变化和仅一次文件选择事件。另有合成 JPEG 测试检查相机方向校正与去除元数据。图片上传未用真实试卷、真人照片或手机实机验证。
