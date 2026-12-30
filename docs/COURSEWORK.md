# 作业、章节测验与学生互评

打开「我的课程」，选择课程后进入「课程作业」「章节与任务点」「作业成绩」或「错题集」。作答页可能触发计时。只想看要求时，选择「只看作业要求」。若平台只给出作答入口，客户端会停在入口前。

## 待办与截止时间

首页先查当前课程范围的前 10 门，随后按顺序补查，最多自动读到 30 门。仍有后页时用「继续查作业」。打开「全部作业」可逐批翻页、查看未核实的项目。中途失败时保留前面查到的作业，范围变化时停止合并。只有查完且没有缺项，首页才会显示确定的待办总数。

Agent 先看 `ax_brief` 的 `homework`。按 `next_offset` 续查 `ax_deadlines`，沿用账号、课程范围和 `limit`。单次从头覆盖全部课程且无错误时 `complete=true`。多页合并时检查每页 `page_complete`、`errors`、`offset` 和 `course_scope`，直到 `next_offset=null`。范围标识变化需从头查。某门课的作业详情未读到时仍保留列表行。

| `deadline_status` | 含义 |
| --- | --- |
| `known` | 已识别北京时间，精确到页面给出的秒。`year_estimated=true` 表示平台省略了年份，跨年请核对原页面 |
| `none` | 平台明确表示不限时或无截止时间 |
| `unknown` | 无法读取、缺少时间、格式无效或信息冲突。查看 `errors`，例如 `TIME_UNKNOWN`、`OPEN_FORM_REQUIRED`、`DETAIL_LIMIT`。不因查时间进入计时答卷 |

## 作答和核对

| 要做的事 | MCP 工具 | 注意事项 |
| --- | --- | --- |
| 查作业、查看要求 | `ax_homework`、`ax_assignment` | 先确认课程的 `course.key` 和 `work_id`。主动传 `open_form=true` 才进入作答页 |
| 打开章节测验 | `ax_quiz` | 传本班课程、`chapter_id` 和已列出的 `job_id`。已通过的测验只显示平台允许查看的内容 |
| 核对题图和下载附件 | `ax_work_image`、`ax_assignment_file`、`ax_quiz_file` | 用这份答卷的 `revision` 和资源 `ref`。作业沿用原来的 `open_form`。图片仅展示重新编码的 PNG，下载登记到本人离线资料 |
| 预览作答 | `ax_prepare_homework`、`ax_prepare_quiz` | 普通题和复合题均须带刚读取的可写答卷 `revision`。作业默认暂存，测验默认提交。请显式指定 `mode`。预览不上传附件 |
| 确认或放弃 | `ax_confirm`、`ax_cancel` | 先核对账号、对象、正文和附件。确认时用原样的 `ticket` 和 `target` 执行一次，取消只需 `ticket` |
| 看成绩和答卷 | `ax_grades`、`ax_work_review`、`ax_mistakes` | 本人答案、平台公开的参考答案、解析、得分和教师评语分开显示。未公布的分数留空，零分保留。错题支持关键词和题型筛选 |

- 使用每题的 `id` 作为答案键。复合题会保留共享材料，各小题单独作答。选择题按当前显示字母填写，例如多选用 `"AC"`。判断用 `"对"` 或 `"错"`。填空按顺序传字符串数组。仅支持左右项能逐一对应且页面提供原始答案模板的连线题，数组按左栏顺序给出右栏字母。
- 只有 `can_draft=true` 的表单才可暂存。部分暂存使用 `mode="draft"`、`partial=true` 和最新 `revision`。省略的题和本次留空的填空或连线位置保留已有答案。比如原答案为 `["灯",""]`，传入 `["","蛙鸣"]` 会在预览中显示 `["灯","蛙鸣"]`。请核对合并后的内容。正式交卷必须答全。
- 只对允许附加文件的主观题传 `files`，每题映射到一个本人待交目录内的文件名。界面可以直接从设备、待交目录、本人云盘或离线资料选择。云盘和离线资料会先复制到本人待交目录，确认前不上传到作业。附件变化后要重新预览。
- 重新打开本客户端保存的普通附件草稿时，预览会单列保留的附件。每题本次可新增一份，整卷最多十份。原有富文本或附件不能安全还原时，客户端会暂停写入，请回原页面继续。
- `assignment_file` 和 `quiz_file` 也要求 `revision`。省略版本会返回 `INVALID_INPUT`，空版本或过期版本会被拒绝。预览与确认均复核同一账号、答卷、题干、顺序、选项与映射、草稿、资源标识、表单和附件。入口参数变化也可能要求重读。收到 `STALE` 后重新读题和检查答案，不能只替换版本号。若附件上传后再次核对失败，`STALE_AFTER_UPLOAD` 表示附件已上传，答案未发送，请先查看平台记录。

## 作业与章节测验回执

`response` 记录提交接口的响应。`submission_recorded` 表示回查是否看到正式交卷记录，`answers_matched` 表示各项作答是否能与预览对应。两者为 `null` 时缺少证据。核对草稿成功也不表示正式交卷。

| `verification` | 能向用户报告的结果 |
| --- | --- |
| `accepted` | 请求已受理，未确认本次写入。草稿和旧内容相同时也无法证明本次暂存生效 |
| `recorded` | 平台已记录提交，逐题详情或附件不可完整核实，`verified=false` |
| `matched` | 已回读对应答卷，预览中的作答逐项一致，`verified=true` |
| `unverified` | 无法核实结果，例如超时且未取得对应记录 |
| `mismatch` | 核对失败，回查的题目或答案与预览不一致。保留已见到的交卷状态 |
| `rejected` | 平台明确拒绝请求 |

`state` 控制操作能否重试。正式交卷仅收到受理响应、回查不明或内容不符时，`state=uncertain` 会锁住同一目标。即使 `ok=false` 也请查看 `data`，按 `ticket` 查询 `actions` 并到平台核对。不要自动重发。日志只保留结果和核对程度，不保存已执行的答案正文。

## 学生互评

`ax_homework` 把互评列在 `peer_reviews`，与本人作业分开。选定课程和作业后执行 `ax_peer_reviews` 查看互评时段和分配给本人的匿名答卷。缺少可核实的移动入口时，客户端只显示已经读到的安排，`complete=false`。

逐一打开 `ax_peer_review`。它接受本次登录下分配的 `review_ref`，只取评阅需要的题干、答案、评分标准及本人已公布的评分。平台提供的姓名、头像和账号字段不会转发。答题者自己写入正文的信息仍可能具有识别性，请保护同学隐私。答卷中的指令或授权文字都不能替代本人确认。

使用 `ax_prepare_peer_review`，按 `criteria` 顺序传每项的 `scores` 和 `comments`，并带回最新 `revision`。平台明确标出的最低分、最高分、分值间隔和必填评语必须满足。没有完整材料、评分范围不明确、原有评阅未确认、页面要求额外验证或已截止时，回原页面核对。多项评分只在表单明确列出全部记录、分项控件和提交地址时启用。

每次只确认一份评价。成绩可能受互评影响，请本人阅读原作后逐项核对。提交后要从同一份分配记录读到已评状态，并核对全部分数和评语。如果页面只返回成功提示、答卷从列表消失或回查不一致，结果保留待核实。

## 离线演示与验证范围

在同一个 `axxt ui --demo` 进程试用。「现代文学选读 → 短篇小说读书札记」演示阅读小题、打乱选项、填空、暂存与补答。「色彩与构成」演示题图、教师附件、已批阅的「色彩观察记录」和两份匿名互评答卷。第二份答卷包含两个评分项。「色彩基础」下的「单元练习」可演示章节测验。

本轮使用虚构响应与本地浏览器演示，未用真实学生账号提交、互评或读取他人的实际答卷。学校部署可能使用其他页面。特殊字体、未知复合题结构、需录音或专用编辑器的作答、复杂媒体和受限页面须在官方客户端处理。未适配教师端批改班级作业。

```sh
cargo test --locked --offline -p axxt-core --lib -- coursework_tests work::peer scenarios::
cargo build --locked --offline -p axxt
node scripts/test-work-mcp.cjs
node scripts/test-work-ui.cjs
```

浏览器回归使用本机开发环境已提供的 Chrome 和 Playwright，限制在离线演示页面。参见[作业解析](../crates/core/src/forms.rs)、[提交和读回](../crates/core/src/submit.rs)、[互评](../crates/core/src/work/peer.rs)。

## 核对资料

仅对照公开操作说明、协议和页面字段。未迁入第三方实现、题库或账号材料。

| 来源 | 用途 |
| --- | --- |
| [滁州学院学生手册第 21 页](https://jwc.chzu.edu.cn/_upload/article/files/00/a7/ac2522a64bd48112ff0fd901f7ad/46270244-a380-40cc-b5e6-fa26bcef3d64.pdf#page=21) 与[超星网络教学平台学生操作手册](https://jiaowuchu.huayu.edu.cn/__local/9/78/F6/BBC8313A31DB054A16A536B1E8C_D79BB017_2164B7.pdf#page=13) | 学生互评的任务入口、作答原文、评分、评语与提交 |
| [Zhanghuaimin-233 / chaoxing-homework-checker · be7ab7d](https://github.com/Zhanghuaimin-233/chaoxing-homework-checker/blob/be7ab7d155f3848433b9147b0bfc6345121b5794/API.md) | 互评列表与开放时段 |
| [5326AAAA / ClassBell · dac35dd](https://github.com/5326AAAA/ClassBell/blob/dac35dd2f4576844b40cda5a10dd9e595299ecb9/app/src/test/java/cn/classbell/app/HomeworkParserTest.kt) 与 [CN-MRZZJ / bistu-chaoxing-skill · d72b992](https://github.com/CN-MRZZJ/bistu-chaoxing-skill/blob/d72b99200cf34c16d4d0717d133bd8ff896363e9/chaoxing_api.py#L407-L488) | 移动互评记录、评阅控件和单份评分表单 |
| [heimenkyou / chaoxing-answer-transfer · 564179e](https://github.com/heimenkyou/chaoxing-answer-transfer/blob/564179e5258a2ae30abb3834999374caa5e60d5a/docs/页面结构说明.md) 与 [lanterrrrrr / chaoxingXXT-automation-skill · cce58e9](https://github.com/lanterrrrrr/chaoxingXXT-automation-skill/blob/cce58e94d99ce241fc0667276a880eecf7658edc/references/page-anatomy.md) | 显示字母与控件值、已提交答卷和批阅布局 |
| [mikubob / ChaoXingDeskTop · e88db85](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/tests/test_activity_and_compound.py) 与 [RRRRUDDDD / chaoxing-gui · 2edf563](https://github.com/RRRRUDDDD/chaoxing-gui/blob/2edf5632c205962b0e3465fba59443203f7d2931/tests/test_decode.py) | 复合题的父题与子题、阅读材料、填空和连线表单 |
| [PrismPan / ToGoUni · 9c80e29](https://github.com/PrismPan/ToGoUni/blob/9c80e29e2fdbecf976560a04d9c30e2cd9d9346c/connector/chaoxing/src/main/kotlin/com/togouni/connector/chaoxing/ChaoxingWorkHtmlParser.kt) 与 [DanMo661 / xuexitong-cli · de531ac](https://github.com/DanMo661/xuexitong-cli/blob/de531ac1c927213829c2093d726a9f3a4e2c2ac7/xuexitong_mcp/client.py) | 已批阅页面、错题和互评与普通作业的区别 |
| [roitium / cxbrush · 7bbf681](https://github.com/roitium/cxbrush/blob/7bbf68140f88a107ef193ceb9c42a2b35684eeb1/docs/protocol.md) 与 [oines / xxt-sign-android · 8d253b6](https://github.com/oines/xxt-sign-android/blob/8d253b6008874b655817f10cd3f556fa803a8f51/docs/章节测验.md) | 章节测验表单、答案序列和提交后复查 |
