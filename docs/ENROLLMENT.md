# 学生课程管理与课程广场

从「我的课程 → 课程管理」可以查找班级、整理文件夹、置顶、用邀请码加入课程或申请退课。点进一门课的「课程信息与管理」可查看教师、学校、班级人数、起止日期、任务点进度和本学期范围。平台没有提供的数据会标成未知。

**本机归档只收起课程卡片。** 它不会退课、改变成绩、停止统计待办或替全班结课。要找回收起的课程，请在「课程管理 → 本机归档」选中课程，然后选择「从归档恢复」。退出本机登录会清除这项显示偏好。平台显示的已结束、已归档状态单独列出，学生客户端不修改班级设置。

## 先用离线演示

启动 `axxt ui --demo`。示例账号各自有独立的课程状态。可在「邀请码加课」输入演示码 `24681357`，核对「摄影基础」和班级编号 `17:27`。放弃预览不会加入，确认后可在课程管理中再次查看。演示中的「高等数学」未开放退课。

在「课程广场」搜索「建筑」，打开「建筑里的几何」，可以切换期次、展开公开目录并播放一段本地合成的无声介绍短片。演示使用虚构目录，不会请求学银或真实视频。

## 查课与整理

使用 [多账号](ACCOUNTS.md) 时先调用 `axxt accounts`，后续单账号操作固定使用同一个 `--account-id`。下列学生操作使用真实服务，示例班级编号请替换为本人查询到的 `key`。

```sh
axxt course-library --account-id primary
axxt course-library --account-id primary --query "数学"
axxt course-info --account-id primary --course "11:21"
axxt course-library --account-id primary --folder-id "-1"
```

`key` 由课程编号和班级编号组成，同一门课的不同班级分别显示。个人清单可能同时含文件夹、其他角色或已结束的课程。客户端只将可核对的学生关系用于操作。若移动端清单无法识别，可尝试读取网页版可见课程。遇到身份异常、平台验证或访问限制时会停止。`complete=false` 表示清单可能不完整，不能据此认定某门课不存在。

| 需要做的事 | 预览工具 | 核对要点 |
| --- | --- | --- |
| 在学习通新建课程文件夹 | `prepare_course_folder` | 只填 `name`，1 至 32 个字符 |
| 重命名学习通文件夹 | `prepare_course_folder` | 带现有 `folder_id` 和新 `name`，不能改名「未分类」 |
| 移动课程 | `prepare_course_move` | 提供完整 `course` 和目标 `folder_id`，`-1` 表示移回未分类 |
| 置顶或取消置顶 | `prepare_course_pin` | 提供 `course` 和目标 `pinned` |
| 本机归档或恢复 | `prepare_course_archive` | 提供 `course` 和目标 `archived`，预览及回执会标明 `scope=local` |

这些工具先生成预览。核对本人账号、班级、原值和目标，确认后用原样返回的 `ticket` 与 `target` 执行一次 `confirm`。放弃可调用 `cancel`。每张预览有效 5 分钟，重新生成同一目标的预览会替换旧票据。普通界面会完成这套流程。Agent 使用 `ax_` 前缀，命令行使用连字符，完整参数见[工具参考](COMMANDS.md)。

```sh
axxt prepare-course-pin --account-id primary --course "11:21" --pinned
axxt prepare-course-pin --account-id primary --course "12:22" --no-pinned
```

## 邀请码与退课

- **邀请码入班**。只使用本人收到的班级邀请码。界面先显示课程、教师、班级和编号。Agent 可用 `ax_course_invitation` 只读核对，再把同一个 `code` 和返回的 `revision` 传给 `ax_prepare_course_join`。确认时重新读取入班页，核对课程与班级，使用平台当次返回的入班参数。可能同时加入班级群。应用邀请、任意链接、身份验证或权限不足的入口不会自动处理。
- **保护邀请码**。优先使用本机界面。命令行参数可能留在历史记录中，Agent 客户端也可能保存工具输入。服务端预览和回执不回显原码或平台临时参数。为支持跨进程确认，待确认的预览正文在该账号私有操作库中暂存原码。确认、取消、替换或过期清理时移除正文。登录会话加密不覆盖这个数据库。
- **退课可能清除学习记录和成绩**。仅在本人明确要求退出这个班级并了解后果时使用。获取 `course_info` 后，需向 `prepare_course_leave` 传入完整 `course`、最新 `revision` 和 `acknowledge_loss=true`。还要在独立预览中再次确认。学生关系、退课权限、网页对应卡片上的退课入口必须能够核实。只想隐藏课程时使用本机归档。
- **回查**。入班、移动、置顶和文件夹变更通过重新读取课程清单核对。退课还要求平台明确成功、学生清单与原文件夹网页版均不再列出该班，其他原有班级仍在。超时、缺少回执或结果冲突时可能返回 `uncertain`。请先查 `actions` 和官方记录，勿重复执行。若误退，请先联系任课教师核实能否恢复，重新加课未必能恢复原记录。
- **学期范围**。加课和退课都不会代改本人选择的学期范围。若已退出的班级原先在所选范围内，请用「选择本学期」更新。上述课程管理仅面向学生的学习通课程关系，不操作教务选课系统。

## 公开课程广场

从登录页或「课程管理 → 课程广场」打开。公开查询使用独立的匿名请求，不发送学习通 Cookie，不读取私有课程或学生评论。关键词会发送至所选公开站点，请勿填写个人资料或邀请码。

```sh
axxt course-categories
axxt course-square
axxt course-square --category-id 1 --kind mooc
axxt course-square --query "数学" --page 2
axxt course-square --source english --query "art"
axxt course-square --source elective --query "数学"
axxt public-course --course-id 266157097
```

学银在线支持按课程层次、学科或类型浏览，也支持单独使用关键词检索。类型有全部 `all`、学银慕课 `mooc`、国家级金课 `national` 和省级金课 `provincial`。英文检索需要关键词，超星选修课使用独立目录。返回的 `next_page` 为空表示当前没有可继续请求的页码。

学银课程的 `course_id` 可用于读取公开简介、主讲人、教材、期次、公开章节名称及介绍短片可用性。目录有长度与章节数量上限，部分模块未能读取时返回 `issues`。超星选修课只显示公开列表提供的资料，`elective_id` 不可代作学银编号。两种公开编号都不能代替本人已加入课程的班级 `key`。

**浏览和试听不会报名或计入学习进度。** 仅处理官方匿名课程封面正常提供的介绍短片。点击播放后，主机重新读取公开课页并签发短期本机播放地址，不向 Agent 返回上游媒体地址。来源不匹配、需要身份验证或上游地址过期时，不会尝试其他清晰度、下载链接或受限章节。学银公开报名仍需本人到官方课程页核对资格与条件，本功能没有代办选课、承诺学分或开通付费资源。

## 验证边界

- 使用空白私有目录运行实际命令行，匿名验证了学银在线的层次和学科目录、分类浏览、中文检索与翻页、空结果、英文检索、两种详情布局的公开简介和章节目录，以及超星选修课的检索和翻页。仅核对了公开页面提供的短片来源格式，未在这组测试中下载真实媒体。
- 学生账号管理、入班、退课、文件夹和置顶的写入及异常回查使用合成响应。未用真人账号执行这些变更。平台版本、学校权限和课程状态可能导致功能不可用。
- 可运行 `cargo test --locked --offline -p axxt-core enrollment::` 检查解析、身份绑定、权限变化、确认重放、未知回执和隔离。已具备 Chrome 和 Playwright Core 的开发环境中，构建 `axxt` 后运行 `node scripts/test-enrollment-ui.cjs`，覆盖桌面、窄屏、只读、匿名页面和本机合成短片播放。

## 公开依据

以下材料用于核对可见交互、请求字段及响应含义。客户端实现和合成测试由本项目独立编写，未引入外部客户端、反编译源码、登录程序或签名算法。

- [学生版智慧课程平台使用指南，第 7 页](https://jwc.hati.edu.cn/__local/D/A8/CB/0C62E2FC3703966F24A63F170CF_ED4194F3_52352A.pdf#page=7)介绍电脑端邀请码入口。[西藏民族大学学生手册，第 22 页](https://www3.xzmu.edu.cn/jwc/userfiles/file/44e94ba7-f33f-47df-abba-a0f2fd9604d9.pdf#page=22)说明学生分类与移动。[西华大学使用说明，第 22 页](https://xhjwc.xhu.edu.cn/_upload/article/files/a5/c4/6048615e4d76a4ff57d82080cbe3/a15dbb56-d2cb-4bf3-912d-d4f600ccdf24.pdf#page=22)展示置顶、移动和退出。[安庆职业技术学院选课说明，第 2 页](https://www.aqvtc.edu.cn/_upload/article/files/18/cd/8e47236245bf92288dff607f5ba5/6f99af92-8b47-4355-ae87-2cf0f802d3b3.pdf#page=2)说明退课对成绩的影响。
- [imfiiish / chaoxing，11e8c09](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#L255)与 [nmnmcc / openedu，10ff153](https://github.com/nmnmcc/openedu/blob/10ff153e0e96ac7ed1712cf191fda90d203ddc6e/src/services/providers/chaoxing/interfaces/courses.ts)用于识别学生班级关系、课程字段和置顶标记。[YaoZA233 / HunauBox，69f2bad](https://github.com/YaoZA233/HunauBox/blob/69f2bad154897ed4f70598742a23b5d64b66cd36/docs/chaoxing_courses.md)提供文件夹和任务点进度字段。[Han-maker-wp 的合成课程卡片，03c7086](https://github.com/Han-maker-wp/xuexitong-cli-skill/blob/03c7086ade7c229ae549a41db8700d635e9c480c/cli/tests/fixtures/courselist.html)用于核对网页退课控件。
- [superdaobo / mini-hbut，88f5471](https://github.com/superdaobo/mini-hbut/blob/88f5471a020f053a0dfd8d31e8d4833a35c19862/docs/chaoxing-protocol.md#L65)说明邀请码中间页、入班参数与回执。仅采用正常学生会话可访问的 HTTPS 路径。
- [ClapEcho233 / BugaoshanSwift，2c70bdb](https://github.com/ClapEcho233/BugaoshanSwift/blob/2c70bdb8b1be86cc2862be3f1402fdba972132d2/docs/notes/xxt-ios-reverse/01-endpoints.md)记录个人课程整理的路径名。[qintaiyang 的公开接口表，25ec614](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_api/API_DOCUMENTATION.md#L1157)与同版本[学生关系类型及移动字段](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/sources/com/chaoxing/mobile/resource/C21097f.java#L1176)、[退课及置顶参数](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/sources/com/chaoxing/mobile/C21883s.java#L2646)、[文件夹字段](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/sources/com/chaoxing/mobile/resource/CourseFolderCreatorActivity.java#L230)用于交叉核对参数。接口名称本身不足以判断退课或归档含义。
- 匿名目录与详情参考[学银在线课程目录](https://www.xueyinonline.com/mooc/courselist)、[中文检索](https://www.xueyinonline.com/searchapi/sarchresult?searchword=%E6%95%B0%E5%AD%A6&searchLang=zh-CN)、[公开详情页](https://www.xueyinonline.com/detail/266157097)、[另一版公开详情](https://www.xueyinonline.com/detail/264325193)、[公开页面加载的课程模块](https://www.xueyinonline.com/js/course/detail.js)和[超星选修课目录](https://xxk.chaoxing.com/api/front/course/getCourses?cateId=)。[超星选修课帮助](https://xxk.chaoxing.com/api/front/help/helPage)说明不同单位的报名入口与资格限制。
