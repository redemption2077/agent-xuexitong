# 我的学情

从首页「查成绩」选择一门课，或在「我的课程」选择「课程学情」。切换课程会重新读取数据。入口按当前账号和班级编号定位，不在浏览器里持久保存成绩。

| 学生功能 | 命令行 | MCP 工具 |
| --- | --- | --- |
| 已公布的综合成绩、分项、考核说明 | `axxt course-insights --course <课程键>` | `ax_course_insights` |
| 本人学习统计与任务完成记录 | `axxt learning-records --course <课程键> --page 1` | `ax_learning_records` |
| 课堂积分与活动参与率 | `axxt class-points --course <课程键>` | `ax_class_points` |
| 本人已公布成绩的得分率区间 | `axxt score-distribution --course <课程键> --category all` | `ax_score_distribution` |

`course` 优先选择 `courses` 返回的 `key`。同名课程存在多个班级时须指定唯一班级。所有查询可附加 `--account-id`。只读服务也能使用这四项。界面还可从「错题复习」跳转到同一课程的本人错题集。

## 怎样理解数据

**成绩构成** 显示平台提供的总分、分项权重、本人得分和班级均分。只有平台明确允许时才显示本人排名和总人数。`--no-details` 或 MCP 参数 `details=false` 可省略两次查询考核说明及作业权重的只读请求。平台不同区域的总分不一致时，`score` 留空并返回 `INCONSISTENT`。客户端不会将缺失的分数折算为零分，也不会按可见权重重算课程总分。

`score_access` 用于区分 `open`（页面已明确开放）、`hidden`（课程关闭展示）、`unknown`（未能识别开放标记）和 `denied`（成绩模块拒绝显示）。非开放状态不会尝试通过其他接口恢复分数。

**学习记录** 的第 1 页包含可用的任务点、作业、测验、签到、近期访问次数、分组任务等汇总。直播、在线课堂、自测、AI 实践等按课程模块开关读取。章节任务按平台分页，`next_page` 有值时可继续。记录会区分课程资源标注的时长、已学时长和完成时间。无法确认的完成状态留空。平台统计可能延迟更新。

**课堂积分** 分开显示平台累计积分、活动得分和参与率。积分对应的课程计分规则见考核说明。

**个人分数分布** 在本地将本人已公布的各项得分除以相应满分，按 60%、70%、80%、90% 四条界线分组。分母大于零且确实公布为 0 的记录会计入。未批阅、被遮挡、缺少满分的项目计入 `excluded`。可选择 `work`、`quiz`、`exam` 或 `all`。每次每类最多读取 8 页，每页申请 16 条。`next` 中的 `category` 和 `page` 用于继续查询对应类别。每次结果只统计该次返回的项目，不累计前一批。图中没有其他同学的成绩。未找到可核对的学生端全班分数段接口，因此不展示全班直方图。

## 权限与数据来源

只使用学生本人课程列表提供的课程、班级和个人标识。学习记录入口在 `stat2-ans.chaoxing.com`，`/study-data/index` 只允许跳往同域、同课程和同一学生的学情首页。后续查询使用首页提供的临时参数，仅读取预设模块。身份、课程、班级冲突或平台要求验证时立即停止。无需教师身份，不读取学生名单，不打开作答页，不触发学习进度或提醒上报。

- 成绩来自 `/stat2/study-data/score`、`/stat2/overall-score/stu-score` 与学生视图的成绩构成、本人排名和作业权重模块。首页未明确开放成绩时，保留成绩空值和限制提示。
- 学习汇总来自 `/stat2/study-data/` 下的具体模块，明细来自 `/stat2/task/s/index` 与 `/stat2/task/s/progress/detail`。签到、积分、部分课堂模块和成绩详情使用平台的只读表单查询。
- 本人分布使用 `/stat2/work-stastics/stu-works`、`/stat2/chapter-exam/s/tests/data`、`/stat2/exam-stastics/stu-exams`。只保留已发布分数与必要的题名、满分和状态，不返回批阅人、班级名单、客户端令牌或上游原始响应。
- `complete=false` 表示有其他页、部分模块不可用或未获授权。`errors` 标明失败模块。请勿把未知状态解释为零分、缺勤或没有学习记录。

## 验证及参考

`axxt ui --demo --read-only` 提供两个合成账号和一门未开放成绩的示例课程。`cargo test --locked --offline -p axxt-core --lib insights::` 覆盖账号隔离、权限、分项、总分冲突、分页、区间边界、隐藏分数和部分模块出错。`node scripts/test-insights-ui.cjs` 在 1280、390、340 像素宽度下检查只读界面、课程切换、错题联动和两个演示账号。以上流程使用离线合成数据。另经本人授权对学生学情首页做了一次只读抽查，确认能识别课程明确关闭成绩展示的情况，并停止继续查询分数。没有取得开放成绩的线上样本，其他模块的学校页面兼容性仍需实测。

- [哈尔滨工程大学学生使用手册](https://yjsy.hrbeu.edu.cn/_upload/article/files/ef/21/e708a4ea4358a9e3f4f7f7358446/305ca52a-5b39-4d3b-9524-a946e86fb705.pdf#page=3) 与 [徐州工程学院学习说明](https://jwc.xzit.edu.cn/_upload/article/files/59/c2/727147794a17acc64c1d9867e285/6643f72f-5f35-4abb-8e48-e9bc4fa24a09.pdf#page=6) 用于核对学生查看考核比例、当前成绩和学习记录的范围。
- [imfiiish/chaoxing · 11e8c09](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#5-学习统计stat2-仪表盘) 的公开协议说明及[统计字段](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/web/app.js#L1126-L1175) 用于核对学生端统计、综合成绩、分项权重、课程记录及分页。
- [Jane-o-O-o-O/xuexitong-skill · 9c25b76](https://github.com/Jane-o-O-o-O/xuexitong-skill/blob/9c25b763e2c405da307714583ef4cad4c8b84eda/xuexitong/scripts/chaoxing/student.py#L444-L499) 用于核对近期访问、签到和作业汇总字段。[Cooanyh/chaoxing-list · 55998a7](https://github.com/Cooanyh/chaoxing-list/blob/55998a75eba139b85f90392d1ae26afae393ce26/archive/chaoxing-list-2.3.0.user.js#L2580-L2639) 用于核对积分与 AI 实践统计。
- [superdaobo/mini-hbut · 88f5471](https://github.com/superdaobo/mini-hbut/blob/88f5471a020f053a0dfd8d31e8d4833a35c19862/apps/client/src-tauri/crates/mini-hbut-core/src/modules/online_learning/chaoxing_study.rs#L485-L506) 用于核对学生成绩页的总分与权重版式。以上来源均只对照公开字段和行为，没有复制实现、界面或个人记录。
