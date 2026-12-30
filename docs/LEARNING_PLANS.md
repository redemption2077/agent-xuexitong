# 课程学习任务、课程图谱和 AI 实践

在「我的课程」选择班级后，可以分别打开「学习任务」「课程图谱」和「AI 实践」。三项均使用当前班级与当前登录身份，客户端不会推算隐藏成绩或上报学习时长。

## 学习任务

用 `ax_study_plans` 传入 `course` 查看任务及各自的完成项数。再传任务的 `task_id` 可读取平台当前提供的计划项目、要求、开放时间、截止时间与本人完成记录。列表可能包含单独发布的作业、学习主题和其他内容。项目完成和教师定义的达标要求分开呈现。

- `all_items_finished` 只比较已知的完成数和总数。没有足够信息时保留为空。
- `qualification` 只展示可确认的达标文字。若平台仅返回数字，保留 `qualification_code`，不擅自解读。
- `complete=false` 表示详情中的可识别项目数量与列表计数不一致，或详情包含无法还原的项目。
- 学习主题明确提供课程关联时，可点击「核对关联章节」，或把该条目的 `ref` 传给 `ax_study_plan_chapter`。客户端重新读取任务并检查当前班级目录，只定位已开放章节。阅读、播放和测验仍需本人另行选择。

## 课程图谱

`ax_course_graph` 返回页面公开的课程概览、标签和一级知识点。可传 `query` 筛选一级名称。课程总数 `point_count` 与本次页面取得的一级数量 `first_level_count` 可以不同。展示的掌握率与完成率是本人和班级的课程级指标。页面没有给出的数值留空，零值保留。当前没有逐点掌握率、完整边关系或自动生成的知识网络。

## AI 实践

`ax_ai_practice` 根据课程活动列表中的 AI 实践条目显示标题、时间和类型。传对应 `activity_id` 可读取本人已公布的尝试次数、剩余次数、文件格式、分数与要求。请分别查看是否有作答记录、已有得分、是否达到分数条件。只有同时出现有效分数和要求时才提供比较结果。最终是否达标请以平台结论为准。

能明确定位学生实践页时，点击「核对官方实践入口」或以同一课程和活动调用 `ax_prepare_window`。预览中的 `practice=true` 表示可直接进入核实过的作品评阅页或情境对话页。确认时使用 `ax_confirm` 并原样传回预览的 `ticket` 和 `target`。正式打开页面可能记录访问时间。请本人在官方页面完成实际任务，再回来刷新记录。窗口打开不等于练习完成。无法核对链接、发布记录或活动时段时不提供直达操作。

## 验证和资料来源

运行 `axxt ui --demo`，进入「色彩与构成」。第一周任务演示从计划关联章节，第二周演示项目已全做完但未达标。图谱示例同时包含 0%、未公布和带小数的指标。两项 AI 实践用虚构记录区分零分和未作答。离线演示不打开真实站点，也不会发起 AI 对话或提交作业。

本轮仅核对公开资料与虚构响应，未使用真实账号联调。实际开放范围由课程和学校决定。可用 `cargo test --locked --offline -p axxt-core --lib -- work::plans work::graph work::practice` 复验，界面测试见 [test-work-ui.cjs](../scripts/test-work-ui.cjs)。

| 资料 | 对照的行为 |
| --- | --- |
| [超星泛雅智慧课程平台学生使用指南](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf#page=13) 与 [AI 实践模块教学说明](https://www.hrbipe.edu.cn/znty/info/1031/1061.htm) | 任务完成、达标、图谱及学生实践的界面含义 |
| [imfiiish / chaoxing · 11e8c09](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#L1851-L1864) | 任务列表与计数字段 |
| [Anchorite-no / dsh-zju-assistant · a339746](https://github.com/Anchorite-no/dsh-zju-assistant/blob/a3397461c63b577b3f960d75ee8c53760f596a27/core/zju/lib/chaoxing/homework.ts#L28-L74) 与 [zxkj2022 / yixue-chaoxing-assistant · df31da3](https://github.com/zxkj2022/yixue-chaoxing-assistant/blob/df31da3b623eb1ba3a4707ecbfffae2a293a3e71/src/tasks/discovery.js#L3-L26) | 计划明细的两种列表格式、本人入口和主题与章节的关联 |
| [GhostYEH / CampusMateAI · 2956fb5](https://github.com/GhostYEH/CampusMateAI/blob/2956fb5035a30b47d58cd9b3abbf6bab729bb23a/backend/app/services/chaoxing/ChaoxingClient.py#L1003-L1047) 及其[页面示例](https://github.com/GhostYEH/CampusMateAI/blob/2956fb5035a30b47d58cd9b3abbf6bab729bb23a/backend/tests/test_chaoxing_knowledge_graph.py) | 课程图谱页面、课程级指标和一级知识点 |
| [limingjing6666 / chaoxing-ai-task-helper · 5370552](https://github.com/limingjing6666/chaoxing-ai-task-helper/blob/5370552d50ed984165a2bcaaf20208e84b05dad6/plug-core/task-page-inject.js#L314-L461) 与 [zy2755 / AnonSchedule · 20608d8](https://github.com/zy2755/AnonSchedule/blob/20608d8dca160eb4c26ea912e41fb4093a40753a/app/src/main/java/com/anon/schedule/ui/mine/ChaoxingScreen.kt#L437-L478) | 活动类型 77、学生入口、练习记录和评分字段 |

仅对照页面行为与字段，未引入第三方实现、示例答卷或自动答题策略。
