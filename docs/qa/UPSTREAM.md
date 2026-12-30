# 上游交叉审计与任务筛选逻辑

**最值得采用的判断是“先列资源，再辨认任务，最后用本人记录核实完成”。** 本轮三门课给出了反例。只看目录图标，可能把无任务点的小节也算成完成。只看 `job`，会漏掉已完成且不再带该字段的文档。只看 `_jobid`，又会把普通资料算成任务。任务权重取决于平台另行开放的评分信息。

本页对应 [验收结论](README.md) 和 [逐文件来源表](upstream.csv)。只读上游源代码、历史和问题记录。没有运行第三方客户端、复制登录资料或接入它们的后台上报逻辑。下面的差异只适用于所列版本。

## 一、采集、筛选、执行、回查

| 参照物 | 如何获取、筛选和组织操作 | 哪些判断适合本项目 |
| --- | --- | --- |
| [Samueli924/chaoxing f4c9b39 的目录解析](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/api/decode.py#L111-L155)、[附件筛选](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/api/decode.py#L220-L268)、[主调度](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/main.py#L453-L526) | 按课和班级去重，取章节号、任务数、解锁与已完成标志。逐章取卡片，跳过明确通过的项，单独保留缺 `job` 的作业。按类型执行，再合并子任务结果。 | 复用分层和分类思路。不能直接拿任务数缺失时的默认 1 做统计。[取卡入口](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/api/base.py#L612-L655)部分失败会返回空集合，主调度遍历不到失败项时仍可返回成功。本项目把空内容、读取失败、重复页分开。 |
| [C010s2/cx-mcp 03ebd95](https://github.com/C010s2/cx-mcp/blob/03ebd958b673c75c76a705fc692b374e4587915a/chapters.mjs#L67-L82)、[筛选与刷新](https://github.com/C010s2/cx-mcp/blob/03ebd958b673c75c76a705fc692b374e4587915a/chapters.mjs#L158-L230) | 目录缺旧式锚点时用 `toOld`，导出任务卡与附件，再根据 `job` 和 `isPassed` 生成待办。复查仍按同一套规则判断。 | 目录回退可用，但只保留有入口的行会漏掉空章。把没有活动标记视作通过，对仅有旧编号的资料缺乏依据。 |
| [yatori-dev/yatori-xxt 6063d4e](https://github.com/yatori-dev/yatori-xxt/blob/6063d4ed709a112285ffbe8836243ba612ff5ab9/internal/course/point_status.go#L23-L73)、[点数测试](https://github.com/yatori-dev/yatori-xxt/blob/6063d4ed709a112285ffbe8836243ba612ff5ab9/internal/course/point_status_test.go#L48-L86) | 分开读取节点列表和状态映射，校验节点覆盖。显式总数过小时比较完成数加未完成数，防止缺分母时误判。 | 使用覆盖检查，保留平台原始分母。若数据相互矛盾，就报告缺口，不擅自补足课程总数。 |
| [MHL-25/yatori-UI 3436e90](https://github.com/MHL-25/yatori-UI/blob/3436e90d67f9d1340e687f623b3ec8763ef8aa8b/internal/studyplan/studyplan.go#L45-L107) | 对特定层级与有任务的节点生成计划，区分时间锁、顺序锁、关闭和已完成。 | 锁定与完成分开。该层级筛选会丢失本轮空章和无任务正文。受限或已过期不等于可以补做。 |
| [oines/xxt-sign-android 8d253b6 的课程核查](https://github.com/oines/xxt-sign-android/blob/8d253b6008874b655817f10cd3f556fa803a8f51/app/src/main/java/com/xxt/sign/study/CourseAuditor.kt#L43-L117)、[分页终止条件](https://github.com/oines/xxt-sign-android/blob/8d253b6008874b655817f10cd3f556fa803a8f51/app/src/main/java/com/xxt/sign/study/PageSweep.kt#L12-L34) | 用平台总量作对照，逐卡核对需要扫描的章节，限制连续无新增的页面数和最大页数。 | 借鉴有界分页与平台对账。注释强调有任务数量才可信，但该处条件直接使用 `finished`，需结合上游生成条件理解。我们的演练为每个有地址的小节保留正文统计，重复页和上限触发不完整标记。 |
| [roitium/cxbrush 7bbf681](https://github.com/roitium/cxbrush/blob/7bbf68140f88a107ef193ceb9c42a2b35684eeb1/internal/cx/course.go#L445-L457)、[非视频分支](https://github.com/roitium/cxbrush/blob/7bbf68140f88a107ef193ceb9c42a2b35684eeb1/internal/cx/course.go#L511-L591)、[计划生成](https://github.com/roitium/cxbrush/blob/7bbf68140f88a107ef193ceb9c42a2b35684eeb1/internal/cx/study.go#L311-L394) | 先逐章扫描，再按媒体、文档、阅读、直播、作业分类。缺显式标记时会参考任务编号，有的分支把存在编号且标记不活动视为完成。 | 区分扫描错误和执行状态值得保留。不可把顶层任务编号、资源句柄与真实回执合成一个布尔值。 |
| [RRRRUDDDD/chaoxing-gui 2edf563](https://github.com/RRRRUDDDD/chaoxing-gui/blob/2edf5632c205962b0e3465fba59443203f7d2931/api/study_runner.py#L996-L1024) 至 [a1b4749](https://github.com/RRRRUDDDD/chaoxing-gui/blob/a1b4749e0573f96749ecb0e05c96aab3ebcb73be/api/study_runner.py#L1864-L1906) | 在章节已完成时，新版进一步过滤无任务标记的测验和残留可选卡片，保留独立任务结果。 | 适于减少不必要的打开。对历史审计而言，跳过处理不能抹掉资源或充当个人交卷证明。 |
| [Pybsama/Caochaoxing d7e0bdd](https://github.com/Pybsama/Caochaoxing/blob/d7e0bdd6b93b416104f5757dfe5f3264fc5aa797/Sources/ChaoxingCore/Services/ChaoxingCourseStudyService.swift#L922-L956)、[测试](https://github.com/Pybsama/Caochaoxing/blob/d7e0bdd6b93b416104f5757dfe5f3264fc5aa797/Tests/ChaoxingCoreTests/ChaoxingCourseStudyServiceTests.swift) | 不同媒体和非媒体卡片分别解释已通过标记，非媒体缺标记时仍参考任务编号。 | 保留类型特例。不能把一个版本的资料卡判据推广到另一种媒体。 |
| [mikubob/ChaoXingDeskTop e88db85](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/tests/test_ordered_chapters.py#L24-L65)、[测验恢复测试](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/tests/test_quiz_recovery.py) | 回归用例把需要本人处理的测验和后续章节关联，避免单纯按下一节已经解锁继续。 | 一个章节的待办不应污染其他课程，也不能因入口出现就越过未解决互动。 |
| [Fr0zennnnnnnn/mooc-pilot 510065b](https://github.com/Fr0zennnnnnnn/mooc-pilot/blob/510065be4942a27fcef5729dea269676a0412d2e/engine/api/decode.py#L111-L157)、[ZhaoJun233/fuckCourse 3c25144](https://github.com/ZhaoJun233/fuckCourse/blob/3c25144ce31e247056a2085790ac696eb834ebe0/chaoxing/api/decode.py#L220-L254) | 部分目录、缺字段处理与前述 Python 工程高度相似。 | 同一种假设出现多次仍需独立平台证据。本次没有按仓库数量给判断投票。 |

### 已经落实到 Rust 的顺序

1. [课程选择](../../crates/core/src/courses.rs)用本人可见课程确认课与班级。名称可用来检索。进行不可逆操作时还要绑定唯一标识、本人和当前版本。
2. [目录](../../crates/core/src/chapters/directory.rs)保留无地址标题、顺序和层级，分别记录明确的待做数量和完成标志。遇到归属冲突或未处理分页，读到的部分可展示，操作被阻止。
3. [卡片](../../crates/core/src/chapters.rs)按页读取，只解析既定字段。[正文](../../crates/core/src/chapters/content.rs)和附件各自统计，不相加。没有附件也可能有教材正文。旧版分页参数的取值次序另与 [luoyanhan/chaoxing 85b0881](https://github.com/luoyanhan/chaoxing/blob/85b088108b4ecd4b717809e5cc69591cb46cd6df/chaoxing.py#L53-L62) 核对。
4. 有顶层任务号但缺少通过标记时，[个人学习记录](../../crates/core/src/insights/records.rs)按当前选课关系读取。只对已支持的类型和最多八页记录做[精确关联](../../crates/core/src/chapters/receipts.rs)。即使叫同一个名字，任务号、小节号、附件号有一个不符也不补记完成。身份或权限改变时停止。缺失保留未知。
5. [选择和预览](../../crates/core/src/windows.rs)按明确待做顺序筛选，遇到互动或状态不明项就停。可核实位置的非任务课件允许本人单项预览。[窗口](../../crates/core/src/windows/player.rs)只使用可见官方控件，读取到时钟或页面不构成平台完成证明。[回查](../../crates/core/src/windows/records.rs)单独查同一资源，且仅把从待做变为通过的任务加入 `verified`。

**分值边界**　真实主课有三处数字，旁边的文字说明对应待完成个数，三者相加与官方任务总数一致。另一门课的“已完成”小节标记数甚至大于全课任务总数。还有一门课的已完成视频播放位置为零。三门的成绩模块均未开放，无法由这些观测反推每项分数、权重、累计学习时长或是否过期。

## 二、交叉核对其他模块

| 参照物 | 直接核对内容 | 对本项目的结论 |
| --- | --- | --- |
| [DanMo661/xuexitong-cli 5ca08d6](https://github.com/DanMo661/xuexitong-cli/blob/5ca08d64f6c09264da4de23a8e749209fe4b19dd/xuexitong_mcp/client.py#L105-L138) 与 [de531ac](https://github.com/DanMo661/xuexitong-cli/blob/de531ac1c927213829c2093d726a9f3a4e2c2ac7/xuexitong_mcp/client.py#L105-L138) | 课程、班级、选课身份联合去重，区分老师与学校的相邻字段。核对了新版的[作业扫描缓存、暂停恢复和跳转测试](https://github.com/DanMo661/xuexitong-cli/blob/de531ac1c927213829c2093d726a9f3a4e2c2ac7/tests/test_homework_scan.py#L87-L166)。 | [互评和分页问题 #9](https://github.com/DanMo661/xuexitong-cli/issues/9) 与 [18d310b](https://github.com/DanMo661/xuexitong-cli/commit/18d310b) 说明作业清单可能混入另一种行。真实课程匹配成功不能证明作业清单完整。 |
| [yjp-jdp/chaoxing-mcp b9c5fbe](https://github.com/yjp-jdp/chaoxing-mcp/blob/b9c5fbec135971a325991f2f19ed32afa257eae0/src/client.mjs#L188-L247) 与 [暂存入口](https://github.com/yjp-jdp/chaoxing-mcp/blob/b9c5fbec135971a325991f2f19ed32afa257eae0/src/client.mjs#L384-L439) | 分页读取、作业状态过滤、各课程错误分离、预演与草稿。非预期响应可能中断某一页。 | 保留细分失败，不把草稿接口当正式交卷依据。未在真实作业上试写。 |
| [XueQian17654/ChaoXingMessageMCP 9b708ea](https://github.com/XueQian17654/ChaoXingMessageMCP/blob/9b708eaaf95e2fa5e9022bb647e3f5750a9da1cb/src/decode.mjs#L81-L141)、[增量同步](https://github.com/XueQian17654/ChaoXingMessageMCP/blob/9b708eaaf95e2fa5e9022bb647e3f5750a9da1cb/src/sync.mjs#L62-L139) | 正文、会话、附件和最后消息位置分别处理。 | 消息协议属于另一条数据链，课堂列表和附件测试都不能证明真实聊天、已读或发送。 |
| [mikubob 的课堂代码](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/vendor/chaoxing/api/activity.py#L218-L253) 和 [AneryCoft/course_helper d9dc834](https://github.com/AneryCoft/course_helper/blob/d9dc834962dd72fac09d2efb944bf8643bf7c84e/lib/pages/actives/vote.dart#L63-L92) | 后者以有无参与对象提示，前者还核对本人、活动和记录状态。[复合表单测试](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/tests/test_activity_and_compound.py#L34-L144) 另覆盖答题数量限制和混杂元数据。 | 本轮五次投票都是本人记录明确、原选项未回显。与缺答案推断未参与的做法冲突。`userStatus` 在该课全部列表项上相同，不能充当个人回执。 |
| [PrismPan/ToGoUni 9c80e29](https://github.com/PrismPan/ToGoUni/blob/9c80e29e2fdbecf976560a04d9c30e2cd9d9346c/connector/chaoxing/src/main/kotlin/com/togouni/connector/chaoxing/ChaoxingWorkHtmlParser.kt#L190-L247) 至默认分支 `52fae6f` | 区分暂存与提交结果，多个响应格式以及需要网页处理的分支。此次比对的解析文件未变，分支其他文件有变动。 | 识别响应只证明请求得到答复。本项目的回查须另找同一条记录。没有借用作业协议推定考试协议。 |
| [5326AAAA/ClassBell dac35dd](https://github.com/5326AAAA/ClassBell/blob/dac35dd2f4576844b40cda5a10dd9e595299ecb9/app/src/main/java/cn/classbell/app/HomeworkPagination.kt#L18-L57) 与 [跨页回归](https://github.com/5326AAAA/ClassBell/blob/dac35dd2f4576844b40cda5a10dd9e595299ecb9/app/src/test/java/cn/classbell/app/HomeworkPaginationTest.kt#L31-L90) | 同时校验当前位置、最大题数和单题标识，回归包括从末题打开的情况。 | 页序不能替代题目身份。本次分区卷每组从首题重新编号，实际以题目标识、分区、组内序号和窗口版本绑定。 |
| [ShizkMoon/xuexitong-submit 57c0405](https://github.com/ShizkMoon/xuexitong-submit/blob/57c04059fe908ff07cd2b256b71735a2244920e0/tests/test_reliability.py#L177-L269) | 分开测试允许不完整的暂存、正式操作缺项、非法选项和未知响应。 | 只作为回归设计依据，不能替代本项目的一次交卷证明。 |
| [HEDBS/chaoxing-sign 6be3193](https://github.com/HEDBS/chaoxing-sign/blob/6be3193c66e9f05b8c4a7d316ad80629c2ee2b37/chaoxing_sign.py#L96-L163)、[imfiiish/chaoxing 11e8c09](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#L1724-L1742) | 现场输入与个人签到登记表使用不同字段。 | 本次只核对已结束活动和本人登记，教师代签单列，缺失状态保留待核实，没有测试位置或签到写入。 |
| [qianbkk/chaoxing-helper 3c0f10c](https://github.com/qianbkk/chaoxing-helper/blob/3c0f10ce9e04a984231c2089c4397d92be4fe7b8/src/modules/examstate.v1.13.9.js#L56-L78)、[Zerius486/chaoxing_mcp 08f0a10](https://github.com/Zerius486/chaoxing_mcp/blob/08f0a105c3b415987de701cea7e2466ef313ef81/src/chaoxing_mcp/parsers/exams.py#L105-L164) | 对照答卷与考试编号别名、独立状态和回看链接。[手机单题说明](https://github.com/ZhaoJun233/fuckCourse/blob/3c25144ce31e247056a2085790ac696eb834ebe0/docs/chaoxing-exams.md#L23-L29) 自身也限定了验证范围。 | 这些来源都不足以证明当前桌面考试能自动开考并交卷。十列表头、统一查询、双层跳转和教师分开开放分数的规则由本轮实测约束。 |
| [Trashwbin/MultiAI-Answer-cx 7e25f50](https://github.com/Trashwbin/MultiAI-Answer-cx/blob/7e25f50a3df6a8e09a9fdab769c2b6e67d7c070b/src/content/extractor/option-parser.ts#L5-L20)、[富文本处理](https://github.com/Trashwbin/MultiAI-Answer-cx/blob/7e25f50a3df6a8e09a9fdab769c2b6e67d7c070b/src/content/auto-fill/fill-qa.ts#L26-L64) | 区分显示字母与存储标识，编辑器内文与保存字段是不同层。 | 实机观察到改动预览富文本后换页丢失。修复限制到单题入口，保留换页回读，未直接修改官方隐藏答案或调用非公开提交。 |

### 历史问题如何影响判断

- [Samueli924 #656](https://github.com/Samueli924/chaoxing/issues/656) 和 [修复 #657](https://github.com/Samueli924/chaoxing/pull/657) 记录了章节看似完成却遗漏作业的风险。[对应上游测试](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/tests/test_work_card_parse.py) 正好覆盖缺 `job` 的作业。还核对了 [#629](https://github.com/Samueli924/chaoxing/issues/629) 和 [同课不同班 #658](https://github.com/Samueli924/chaoxing/issues/658)。问题单是检查线索，不能代替现场复现。
- [mikubob 7f31e1c](https://github.com/mikubob/ChaoXingDeskTop/commit/7f31e1c) 处理测验提交状态与逐章解锁。已查看本人参与记录、分组题与测验恢复的回归，未将本地缓存中的成功标志作为平台回执。
- [rmcp 3.17.0 的结构化返回](https://github.com/modelcontextprotocol/rust-sdk/blob/e447c074e8391165a9dc4e4c6ce27768cb9f3696/crates/rmcp/src/model.rs#L4429-L4438) 同时填充文本和结构化内容。项目 [MCP 封装](../../crates/axxt/src/mcp.rs) 使用这一接口，能解释本次测得的传输重复。另核对了 [coordtransform 0.4.0](https://github.com/athxx/coordtransform-rs/blob/16f8ab4edc5adfa59c47d5ae236bc0c6a5a6ab6f/src/lib.rs#L450-L505) 的本地区域判断。两个依赖的版本来自 `Cargo.lock`，提交来自安装包自身的版本元数据。未取用户位置。

## 三、检查边界

按验收前的 `THIRD_PARTY.md` 和模块文档收集显式固定版本。核对了 69 个仓库、70 个版本与 142 个文件条目，包括源文件 96、测试或样例 22、协议或说明 24。对 67 个仓库定位了源文件，ClapEcho233 的对应引用是端点笔记，lanterrrrrr 的对应引用是操作与页面结构资料，两者按文档记录。两个 Rust 依赖另列于上文。

每个项目取固定版本、检查时默认分支头和至多 60 条近期提交。修正一个超出文件长度的章节引用后，原文档中 102 处固定文件链接的路径和已给出的行号均能对应。所列文件有 7 项在默认分支发生过变化，另有 14 项所在仓库版本变化但文件相同。详见 [上游版本表](upstream.csv)。这些计数指向路径和版本，深读集中在上表，不代表逐行审计了所有上游仓库。

测试中没有让第三方项目持有真实会话。没有采用它们的后台学习上报、自动交互、题库或验证处理。引入的是本项目自行编写的解析约束、失败判据和脱敏回归。已有第三方许可和署名见 [THIRD_PARTY.md](../../THIRD_PARTY.md)。
