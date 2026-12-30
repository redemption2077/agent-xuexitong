# 学生端功能对照

**截至 2026 年 12 月 30 日，日常查课、作答、互动和复习已有较完整的入口。遇到学校限定的考试环境、实时课堂、账号验证或校馆借阅，仍应保留官方学习通和学校指定的客户端。** 一个功能可能拆成查询、预览、确认、回查等多个工具。下表说明入口和实现方式，实际核实过的路径见[真实验收报告](qa/README.md)与[工具验证矩阵](qa/operations.csv)。

对照范围为学生在手机和电脑上实际要做的事，包括班级课程、选修课、学习空间和校馆服务。学校教务系统的排课、学籍、校级选课审批以及教师端操作不在范围内。以[超星发布的学习通产品说明](https://apps.apple.com/cn/app/%E5%AD%A6%E4%B9%A0%E9%80%9A/id977946724)、[超星选修课帮助中心](https://xxk.chaoxing.com/api/front/help/helPage)和高校公开的学生手册为基线。各校购买的模块、开课版本、教师设置和学生权限不同。旧版手册能证明存在过相应流程，不能证明所有账号今天都能使用。

## 怎样读这张表

| 标记 | 学生实际能做的事 |
| --- | --- |
| **原生** | 客户端通过平台接口或本人可访问的页面读取、操作和核实。界面可用不代表每所学校都已联调 |
| **窗口** | 客户端定位到官方页面，由该页面处理学习、答卷、提交等操作。表中注明哪些步骤仍由本人完成 |
| **本机** | 数据存于运行客户端的设备或自托管主机。切勿将本地标记、导出或复习记录当成平台记录 |
| **未接入** | 找不到可直接完成该项任务的专用入口。即使能从课程首页自行尝试，也不计作已接入 |

一行可同时包含几种方式。菜单位置以当前学生界面为准，窄屏的次级入口可在「更多」查找。MCP 列只列代表性工具。`ax_prepare_*` 一般先预览，核对账号、对象和内容后再用 `ax_confirm` 确认一次。`opened` 只说明打开了窗口，`accepted` 只说明平台受理。提交后应核对回执及本人记录，`uncertain` 时先检查平台，勿直接重发。

**最影响能否独立使用的环节**

1. **考试和现场验证。** 人脸、监考、第二机位、专用客户端和麦克风等要求仍以学校现场规定为准。进入考试或课堂可能开始计时。
2. **上课当下能否收到并参加活动。** 本机日历提醒、前台检查通知和平台后台实时推送各有不同。限时活动不要只等此客户端提醒。
3. **跨设备继续学习。** 课表、任务状态、平台笔记和云盘可重新读取。本机错题、提醒、书签、收藏和导出副本不会自动出现在另一台设备的官方账号里。
4. **学校或课程专有模块。** 遇到项目学习、校馆服务、独立答疑、课程 AI 插件或特殊题型，请按下表确认具体能力，不能由入口名称推断可完成全部步骤。

## 1. 账号、选课与课程管理

依据为[智慧课程学生指南第 4–8 页](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf#page=4)、[学习通学生手册第 6–7、22 页](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=6)、[尔雅选修课学生指南第 9–12 页](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=9)和[学生空间设置第 22–25 页](https://jiaowuchu.huayu.edu.cn/__local/9/78/F6/BBC8313A31DB054A16A536B1E8C_D79BB017_2164B7.pdf#page=22)。除手册特别注明的场景外，页码均取 PDF 的文件页序。

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 注册、登录、重新登录、退出 | 账户 · `ax_login_qr`、`ax_login_poll`、`ax_logout` | **原生 + 窗口**。支持扫码及可用环境下的网页登录。注册、短信、机构认证和找回密码由本人在官方流程处理 |
| 绑定学校或学号、切换默认单位、更换手机号、改密 | 个人资料 · `ax_profile_center`、`ax_prepare_profile_window` | **原生 + 窗口**。可核对本人绑定信息并打开账号管理。无直接修改机构身份、凭据或代收验证码的工具 |
| 头像、简介、隐私及登录记录 | 个人资料 · `ax_profile_avatar`、`ax_prepare_profile_avatar`、`ax_prepare_profile_bio`、`ax_profile_privacy`、`ax_prepare_profile_privacy` | **原生**。仅处理已识别的本人资料和平台返回的开关。登录记录只展示能核实的设备类别和日期。删除其他登录设备等需官方页面 |
| 区分多个账号、调整昵称或外观 | 账户、外观与阅读 · `ax_accounts`、`ax_account_switch`、`ax_account_rename` | **本机**。账号别名不改变平台姓名。外观设置不改变官方网页 |
| 查看老师已加入的课程和班级 | 我的课程、课程管理 · `ax_courses`、`ax_course_library`、`ax_course_info` | **原生**。按课程与班级组合键区分同名课，展示教师、班级和已开放信息 |
| 扫班级码、输邀请码加入 | 扫一扫、课程管理 · `ax_scan_invitation`、`ax_course_invitation`、`ax_prepare_course_join`、`ax_prepare_scan_join` | **原生**。先匹配本人收到的邀请，可能同时加入班级群。识别二维码不代表已经入班 |
| 查找公开课、查看期次和课程介绍 | 课程管理 → 课程广场 · `ax_course_categories`、`ax_course_square`、`ax_public_course` | **原生**。支持[学银在线公开目录](https://www.xueyinonline.com/mooc/courselist)和超星选修课等来源。课程简介、目录和公开短片按来源提供 |
| 正式报名公开课或选修课、领取证书 | 课程广场仅供浏览，参见[官方报名说明](https://xxk.chaoxing.com/api/front/help/helPage) | **未接入**。班级邀请、浏览公开课程和取得修课资格分别处理。没有统一的选修课报名和结课证书申领操作 |
| 课程分类、文件夹、置顶、归档 | 课程管理 · `ax_prepare_course_folder`、`ax_prepare_course_move`、`ax_prepare_course_pin`、`ax_prepare_course_archive` | **原生 + 本机**。移动、置顶和支持的文件夹变更写入平台。收起、恢复及 `ax_set_term` 的查询范围仅影响本机 |
| 退出班级、误退后找回原学习记录 | 课程管理 · `ax_prepare_course_leave` | **原生**支持符合条件的退出。[特定尔雅部署提供的退课找回](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=12)尚未接入，普通重新加班不保证恢复记录 |
| 联系客服、提交题目纠错、应用广场与自定义应用 | 工具箱 · `ax_guide` 仅检索本客户端功能 | **未接入**官方工单、课程题目纠错、应用市场与个人空间的应用安装管理。见[测验纠错说明](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=24)及[应用广场与服务](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=25) |

## 2. 找到当天任务，安排学习

依据为[滁州学院学生手册第 6–14 页](https://jwc.chzu.edu.cn/_upload/article/files/00/a7/ac2522a64bd48112ff0fd901f7ad/46270244-a380-40cc-b5e6-fa26bcef3d64.pdf#page=6)、[课堂活动与学习任务第 12–14 页](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf#page=12)、[校际联盟学生学习说明第 7–17 页](https://jwc.njupt.edu.cn/_upload/article/files/19/8b/c6e69d704dc598e1f0210630b64f/5a851356-2d8a-4a92-8ade-12ccf2a458a8.pdf#page=7)。

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 看今天的课、本周和下一节课 | 今天、日程与课表 · `ax_brief`、`ax_schedule`、`ax_export_calendar` | **原生 + 本机**。读取平台课表，可导出日历。学校单独发布的调课或临时通知未必反映在课表中 |
| 汇总作业、考试和课堂活动截止时间 | 日程与课表、作业 · `ax_agenda`、`ax_deadlines`、`ax_export_agenda` | **原生 + 本机**。可合并范围内的事项、查看冲突。遇到必须先开始作答才展示的截止时间，会保留待核实项 |
| 增改待办、重复日程、延后提醒、导入日历 | 日程与课表 · `ax_planner_save`、`ax_planner_mark`、`ax_planner_import`、`ax_planner_export` | **本机**。不会更新学习通个人日程或改变课程任务完成状态 |
| 找课程、章节、资料、通知和工具 | 搜索、工具箱 · `ax_search`、`ax_guide` | **原生 + 本机**。按选定来源查找并提示漏查范围。未打通学习通首页所有机构资源库和全文检索 |
| 查看老师发布的学习任务、计划、要求和达标情况 | 课程 → 学习任务 · `ax_study_plans` | **原生**。区分计划项是否完成、已完成项数、平台进度和达标结论。字段缺失保留未知，不从满进度推算达标 |
| 从学习任务进入章节 | 学习任务 → 核对关联章节 · `ax_study_plan_chapter`、`ax_tasks` | **原生**。仅定位能与当前班级开放章节核对的学习主题。任务内独立发布的作业可查看要求，不能保证都能在普通作业列表中作答 |
| 按课程和个人学习进度复盘 | 我的学情、课程 → 课程学情 · `ax_course_insights`、`ax_learning_records`、`ax_class_points`、`ax_progress` | **原生**。查询可见权重、个人得分、允许的排名与均分、参与率、访问趋势和任务点。课后小结与课堂完整报告未统一还原 |
| 查看分数分布 | 我的学情 · `ax_score_distribution` | **本机**。对本人能查到满分的项目分组，不能推断全班成绩分布或学校隐藏的排名 |


## 3. 章节、课程资源与阅读

参照[章节与资源切换](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf#page=8)、[尔雅视频、测验与阅读说明第 19–31 页](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=19)和[天津工业大学学生在线学习操作手册](https://jd.tiangong.edu.cn/2024/0307/c5859a92272/page.htm)。

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 查章节、任务点、开放状态、学习进度 | 课程 → 章节与任务点 · `ax_chapters`、`ax_tasks`、`ax_progress` | **原生**。目录保留空章和待做角标，正文与附件分别统计。只查某一门课时用 `ax_chapters`，`ax_progress` 会汇总多门课。未知状态不计为完成 |
| 看视频、听音频、读文档或图书 | 章节与任务点 → 学习窗口 · `ax_prepare_study` | **窗口**。在可见的官方页面操作，手机可能需本人点击播放。文档和图书需本人翻阅。特殊播放器、验证或互动题按原页要求处理 |
| 继续学习、停止、核实平台记录 | 学习窗口 · `ax_window_list`、`ax_window_status`、`ax_study_next`、`ax_stop_window`、`ax_study_check` | **窗口 + 原生**。读取窗口状态并另查同一任务是否完成。读完后再继续。没有独立的受限课程视频离线缓存和离线学时补报 |
| 视频内作答、弹题、边看边讨论或做章节笔记 | 章节原页、笔记与收藏 · `ax_prepare_study`、`ax_save_note` | **窗口 + 本机**。原页出现的互动由本人处理。本机记录不会自动绑定官方播放器时间点。未提供全套章节弹题、弹幕或语音笔记控件 |
| 浏览资料目录、搜索、下载课件 | 课程 → 课程资料、离线资料 · `ax_materials`、`ax_download`、`ax_offline_resume` | **原生 + 本机**。可列目录、查找、按权限下载和有条件续传。官方不提供下载时不可据此取得副本 |
| 在线预览、课程资料转存云盘 | 课程 → 课程资料、个人云盘 · `ax_download`、`ax_offline_stage`、`ax_prepare_drive_upload` | **本机 + 原生**。支持的文件可下载后查看、转到待交目录，再确认上传。与官方直接转存和受限专题在线学习有区别 |
| 阅读时长、访问次数与任务完成回查 | 我的学情 · `ax_learning_records`、`ax_study_check` | **原生**。展示平台已返回的数据。阅读时长可能延迟更新，本机文件打开、停留时间和播放结束都不足以确认获得学时 |

## 4. 课堂活动、考勤和在线听课

参照[南京邮电大学学生说明第 18–26 页](https://jwc.njupt.edu.cn/_upload/article/files/19/8b/c6e69d704dc598e1f0210630b64f/5a851356-2d8a-4a92-8ade-12ccf2a458a8.pdf#page=18)、[手机课堂互动第 16–17 页](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=16)、[学生在线听课指南第 4–6 页](https://jxkygzb.gingkoc.edu.cn/Upload/2025-09-11/0955587250.pdf#page=4)和[课堂互动与积分第 53–54 页](https://hituc.hit.edu.cn/_upload/article/files/01/1d/82aea12a48139b3e1e944847c186/62ad3ed1-96bf-4ae3-a256-fe943964f425.pdf#page=53)。

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 找正在进行的活动、历史与预告 | 课堂、课程 → 课堂活动 · `ax_classroom`、`ax_activities` | **原生**。按课程、类别或时段查找。列表人数和活动状态不能证明本人已经参与 |
| 普通、定时、手势、签到码、扫码签到及签退 | 课堂 → 活动详情 · `ax_checkin_info`、`ax_prepare_checkin`、`ax_attendance` | **原生**。按活动类型核对输入和本人记录。签退单独处理。动态码、现场要求或附加验证仍需本人处理 |
| 照片、位置与本人设备协作 | 课堂 → 签到、设备协作 · `ax_request_file`、`ax_request_location`、`ax_transfer_status` | **原生 + 本机**。支持用户提供的文件、点位或本人设备授权的单次输入。收到材料不代表现场核验通过。未替代官方人脸采集、活体校验或身份认证 |
| 扫班级、签到或听讲码 | 扫一扫 · `ax_scan`、`ax_scan_matches`、`ax_prepare_scan_lesson` | **本机 + 原生／窗口**。先识别类型，再校验课程或分享入口。相机能力取决于设备。无通用登录码转发、任意二维码执行或平台支付 |
| 抢答、选人、查看结果 | 课堂 → 抢答或选人 · `ax_buzz`、`ax_prepare_buzz`、`ax_pick` | **原生**。可报名一次，读取本人是否被选中和可见结果。不会替老师选人或给分。未实现完整抢答排行榜 |
| 投票、问卷、学生反馈、互动练习 | 课堂 → 对应活动 · `ax_poll`、`ax_prepare_poll`、`ax_class_form`、`ax_prepare_class_form` | **原生**。仅适配已识别的学生题目、量表和表单。匿名属性以平台为准。不能保证全班结果图、所有分支逻辑或各校反馈页可用 |
| 随堂练习与图片 | 课堂 → 随堂练习 · `ax_class_quiz`、`ax_classroom_image`、`ax_check_class_answers`、`ax_prepare_class_quiz` | **原生**。支持可识别的常规题型、逐题检查和回查。格式检查不产生平台成绩。复杂媒体或未识别控件仍需原页 |
| 评分、分项与评语 | 课堂 → 评分 · `ax_rating`、`ax_prepare_rating` | **原生**。按已公布评分标准和上限核对。与作业互评、课程评价分别处理 |
| 课堂主题讨论、回复同学、看主题图片 | 课堂 → 主题讨论 · `ax_discussion`、`ax_prepare_discussion`、`ax_classroom_image` | **原生**。默认只显示本人，按平台可见性展开本班回复，可实名回复主题或可见顶层发言。未实现词云、匿名发言、音视频或图片回复 |
| 查看白板、计时器、抽签和即时课堂通知 | 课堂列表 · `ax_activities` | **原生**只展示能识别的活动信息。**未接入**实时白板笔迹、抽签交互和全套课堂同步。列表存在不代表可操作 |
| 看直播、回放、速课、PPT 及同页资料 | 直播与回放 · `ax_live_classes`、`ax_live_class`、`ax_prepare_live_class` | **原生 + 窗口**。只在许可范围内定位观看页、原章节或活动列表。回放是否开放、时长和师生文字互动以官方页面为准 |
| 邀请码听讲、从消息打开同步课堂 | 直播与回放 → 打开分享、消息卡片 · `ax_prepare_shared_lesson` | **窗口**。核实教师分享的受支持入口，接收课件与声音由本人在官方页面完成。没有独立的连麦、举手、共享屏幕、投屏控制或直播聊天室 |
| 超星课堂、腾讯会议等外部教室 | 直播与回放 → 活动详情 · `ax_live_class` | **窗口**可定位课程活动或已识别入口。依赖专用客户端的入会、设备权限和音视频操作仍需本人完成 |

## 5. 作业、章节测验和互评

参照[手机作答与教师批语第 14–15 页](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=14)、[滁州学院作业与考试第 15–21 页](https://jwc.chzu.edu.cn/_upload/article/files/00/a7/ac2522a64bd48112ff0fd901f7ad/46270244-a380-40cc-b5e6-fa26bcef3d64.pdf#page=15)、[山东华宇工学院作业与互评第 12–13 页](https://jiaowuchu.huayu.edu.cn/__local/9/78/F6/BBC8313A31DB054A16A536B1E8C_D79BB017_2164B7.pdf#page=12)。细节见[作业与互评](COURSEWORK.md)。

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 区分未交、待批、已批、互评和分组作业 | 作业、课程 → 课程作业 · `ax_homework`、`ax_deadlines` | **原生**。分开列普通作业、互评和能识别的分组任务。查询要求时遇到需计时的作答入口会先停止 |
| 开始普通作业或章节测验 | 作业 → 进入作答页、章节与任务点 → 打开测验 · `ax_assignment`、`ax_quiz` | **原生**。可读取已显示的题目和本人草稿。记录开始时间、查看条件及重做资格由平台决定 |
| 选择、判断、填空、简答、材料小题和连线 | 作答页 · `ax_prepare_homework`、`ax_prepare_quiz` | **原生**。识别部分复合题结构、选项乱序、逐空输入和可核实的连线模板。排序、录音、特殊编辑器、复杂公式和特殊字体未完整覆盖 |
| 查看题图、下载教师附件、提交本人文件 | 作答页 → 题图、附件 · `ax_work_image`、`ax_assignment_file`、`ax_quiz_file`、`ax_drive_stage` | **原生 + 本机**。支持受信任的图片和文件、设备或云盘文件及离线资料。每题本次新增一份附件，草稿只保留能安全识别的原附件 |
| 暂存一部分、继续作答、检查漏题 | 作答页 → 预览草稿、预览提交 · `ax_prepare_homework`、`ax_prepare_quiz` | **原生**。显式确认暂存，可保留未改答案；正式提交需答全。没有与官方逐题自动保存完全相同的持续行为。换设备请先核对平台草稿 |
| 正式交卷、回看答案、批语和分数 | 作业 → 查看答卷与批阅、课程 → 作业成绩 · `ax_work_review`、`ax_grades`、`ax_quiz` | **原生**。区分已交状态和逐项答案核对。只看平台已公布的本人记录与讲评；补交、撤回、申请重做、多次作答历史和申诉未形成通用流程 |
| 查看分配到的待评答卷与评分标准 | 课程作业 → 作业互评 · `ax_peer_reviews`、`ax_peer_review` | **原生**。先查时段与匿名引用，再打开单份获授权的可见原文。材料本身仍可能含作者写入的信息 |
| 为同学的作业打分、写评语、核对结果 | 作业互评 → 核对互评 · `ax_prepare_peer_review` | **原生**。按已识别的满分、分项和必填要求逐份确认。多项须有完整表单。平台未回显同一份已评记录和对应分数、评语时不报核实成功 |
| 查看错题、分类再练、标记掌握 | 课程 → 错题集、错题本 · `ax_mistakes`、`ax_review_add`、`ax_review_practice`、`ax_review_rate` | **原生 + 本机**。可读平台错题，另可在本机收藏、练习、备注和安排复习。不会把本地作答写回平台，题目报错仍需官方客服 |

## 6. 独立考试、消息和自主学习

| 学生任务 | 当前界面与 MCP 入口 | 实际范围与缺口 |
| --- | --- | --- |
| 查考试与成绩 | 考试、我的学情 · `ax_exams`、`ax_exam_result` | **原生**。按卷名和唯一键查询。考试时段和个人交卷状态分别返回，列表未出分时可能已在结果页公布客观题成绩 |
| 进入、作答与交卷 | [独立考试](EXAMS.md) · `ax_prepare_exam_open`、`ax_exam_paper`、`ax_prepare_exam_save`、`ax_prepare_exam_submit` | **窗口**。实测一份桌面模拟卷。分区卷的填空和文字题需返回单题编辑并换页核对。真实图片上传、正式考试与监考环境未验 |
| 已交试卷回看 | `ax_prepare_exam_review`、`ax_exam_paper` | **窗口**。只读取已开放给本人的内容。客观题、本次及最终成绩按标签分别返回。不能由重考入口进入 |
| 通知与回执 | [通知](NOTICES.md) · `ax_notice_inbox`、`ax_notice_detail`、`ax_prepare_notice` | **原生 + 窗口 + 本机**。收件箱、筛选、附件、提醒、已读和回复。系统本机提醒与平台推送不同 |
| 消息与通讯录 | [消息](MESSAGES.md) · `ax_chats`、`ax_messages`、`ax_message_search`、`ax_prepare_message` | **原生 + 窗口**。会话检索、发文件、引用、撤回和部分群管理。音视频通话和持续后台推送未接入 |
| 论坛和小组 | [课程讨论区](FORUM.md)、[学习小组](COMMUNITY.md) · `ax_course_forum`、`ax_study_groups`、`ax_group_topic` | **原生**。课程主题、加入的小组、发帖与回复按各自权限处理。课程内完整项目制学习空间仍未接入 |
| 云盘与笔记 | [云盘](CLOUD.md)、[笔记](NOTES.md)、[摘录](SHARE.md) · `ax_drive`、`ax_cloud_notebooks`、`ax_save_note` | **原生 + 本机**。平台与本机数据分别标注。已有富文本云笔记的全量编辑和跨端自动同步不完整 |
| 离线与设备 | [课程快照](AGENT.md)、[离线资料](OFFLINE.md)、[双向传书](DELIVERY.md) | **本机**。明确保存后离线查找，文件交接双方同意后开始，精确定位仅供本次请求。配对不会同步平台登录 |
| 图书与讲座 | [图书馆](LIBRARY.md) · `ax_book_search`、`ax_book_trial`、`ax_library_lectures` | **原生 + 窗口 + 本机**。公开书目与讲座入口可用。学校馆藏预约、座位和续借仍需机构服务 |
| 官方 AI 助教和专用学习工具 | [学习任务和 AI 实践](LEARNING_PLANS.md) | **部分窗口 + 未接入**。可查看已适配的 AI 实践，进入官方页面自行完成。官方助教对话、查重、实验平台和深层图谱未完整接入 |

分模块依据见各行所链接文档，另可查阅[学生版智慧课程平台指南](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf)、[课程学习及直播说明](https://jd.tiangong.edu.cn/2024/0307/c5859a92272/page.htm)、[校馆移动服务说明](https://lib.tjutcm.edu.cn/info/1180/1777.htm)。
