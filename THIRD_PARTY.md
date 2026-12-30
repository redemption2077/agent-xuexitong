# 来源与致谢

感谢以下作者公开项目和测试经验。下表记录本项目研究时核对的版本。出现在表中不代表原作者参与开发或背书。

| 项目与作者 | 参考主题 | 上游版本 |
| --- | --- | --- |
| [DanMo661 / xuexitong-cli](https://github.com/DanMo661/xuexitong-cli) · Wu Jiale | 只读课程接口、课表、作业预览、通知和资料 | [5ca08d6](https://github.com/DanMo661/xuexitong-cli/tree/5ca08d64f6c09264da4de23a8e749209fe4b19dd) |
| [C010s2 / cx-mcp](https://github.com/C010s2/cx-mcp) · n1ming | 章节与作业、附件、学习进度回查 | [03ebd95](https://github.com/C010s2/cx-mcp/tree/03ebd958b673c75c76a705fc692b374e4587915a) |
| [XueQian17654 / ChaoXingMessageMCP](https://github.com/XueQian17654/ChaoXingMessageMCP) · XueQian Wang | 课程会话、消息解码与上下文 | [9b708ea](https://github.com/XueQian17654/ChaoXingMessageMCP/tree/9b708eaaf95e2fa5e9022bb647e3f5750a9da1cb) |
| [yjp-jdp / chaoxing-mcp](https://github.com/yjp-jdp/chaoxing-mcp) | 扫码登录、作业草稿和附件 | [b9c5fbe](https://github.com/yjp-jdp/chaoxing-mcp/tree/b9c5fbec135971a325991f2f19ed32afa257eae0) |
| [ShizkMoon / xuexitong-submit](https://github.com/ShizkMoon/xuexitong-submit) | 选课歧义、漏答检查、提交后回查 | [57c0405](https://github.com/ShizkMoon/xuexitong-submit/tree/57c04059fe908ff07cd2b256b71735a2244920e0) |
| [HEDBS / chaoxing-sign](https://github.com/HEDBS/chaoxing-sign) | 签到类型与现场输入 | [6be3193](https://github.com/HEDBS/chaoxing-sign/tree/6be3193c66e9f05b8c4a7d316ad80629c2ee2b37) |
| [AneryCoft / course_helper](https://github.com/AneryCoft/course_helper) | 课堂互动功能及字段语义对照 | [d9dc834](https://github.com/AneryCoft/course_helper/tree/d9dc834962dd72fac09d2efb944bf8643bf7c84e)，GPL-3.0，未复用源码 |
| [yatori-dev / yatori-xxt](https://github.com/yatori-dev/yatori-xxt) | CLI 与 MCP 任务状态设计对照 | [6063d4e](https://github.com/yatori-dev/yatori-xxt/tree/6063d4ed709a112285ffbe8836243ba612ff5ab9) |
| [Samueli924 / chaoxing](https://github.com/Samueli924/chaoxing) | 课程与任务点读取、章节测验的数据流、失败状态与回归思路 | [f4c9b39](https://github.com/Samueli924/chaoxing/tree/f4c9b3979ba9ae6577a6ea302317817136254e75)，仅作对照 |

未声明允许再分发的代码不纳入仓库。GPL 项目只用于功能和公开协议字段对照。本项目 MIT 许可仅覆盖原创部分，不替代上游作者的版权和许可。

## 代码与适配

原作者的许可文件收录在 [licenses](licenses/)。本次重写将学习通适配、参数校验和状态管理移入 Rust。没有把上游仓库当作运行时子进程。

- [DanMo661 · MIT](licenses/DanMo661.txt) 提供课程、课表、待办、资料、通知等接口和解析思路。Rust 版以班级复合编号定位对象，补充分页完整性、课表时间、文件长度和受限跳转检查。
- [C010s2 · MIT](licenses/C010s2.txt) 提供章节卡片、测验、课程播放器、作业表单和附件的参考实现。本项目复核对象、题号、附件和平台状态，不含字体数据。
- [XueQian17654 · MIT](licenses/XueQian17654.txt) 提供消息字段映射和网页会话读取方法。保留网页上下文中的必要接口适配，使用 Rust 和 Prost 解析消息，限制到用户指定的会话。
- [yjp-jdp · MIT](licenses/yjp-jdp.txt) 提供扫码登录与草稿流程。客户端另行处理 Cookie 域、身份校验、私有文件和确认凭据。
- ShizkMoon 和 HEDBS 对应版本未见明确再分发许可，只对照功能和行为，未复制源码、测试用例或数据。
- [Samueli924 / chaoxing 的读取和章节测验流程](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/api/base.py) 用于理解任务点信息和提交反馈。没有直接移植源码或复用其题库。失败、空列表、未知状态和已确认完成分开记录。

## 独立考试

考试模块按用户可观察的页面行为独立实现，沿用本项目已有的身份核对、类型化工具和操作记录。参考资料用于确认页面布局与交互含义，未复制上游源码、脚本或题库。

- [上海师范大学超星教学平台学生手册](https://jwc.shnu.edu.cn/_upload/article/files/e8/8b/2076529e4144aae7839f161e04c9/1df9188f-eb8d-4002-ae9e-10858175615d.pdf) 与 [湖南人文科技学院电脑端考试操作手册](https://www.huhst.edu.cn/jxjyxy2025/info/1053/8327.htm) 用于核对题型、考试说明、保存与交卷。
- [Trashwbin / MultiAI-Answer-cx](https://github.com/Trashwbin/MultiAI-Answer-cx/tree/7e25f50a3df6a8e09a9fdab769c2b6e67d7c070b) 公开的网页考试交互说明用于核对单题页、整卷预览、显示顺序与结果页。
- [ZhaoJun233 / fuckCourse](https://github.com/ZhaoJun233/fuckCourse/blob/3c25144ce31e247056a2085790ac696eb834ebe0/docs/chaoxing-exams.md) 的考试流程文档与字段布局用于理解列表、封面、答题卡和暂存的区别。没有移植 GPL 实现，提交操作由官方页面处理。

## 课堂互动与考勤

课堂功能以公开学生端的操作和数据格式为参考，Rust 请求、校验、回查与虚构测试数据由本项目实现。未直接移植其他客户端的脚本、题库或自动化策略。对照资料只用于确定功能含义和接口兼容性，不代表所有学校都会返回相同字段。

- [超星课堂活动介绍](https://special.chaoxing.com/mobile/mooc/tocard/98553013?courseId=98551464)、[学习通 6.6.0 教师手册](https://jwc.hati.edu.cn/__local/9/86/02/E6FBC5B6B44787269E86E1520AE_7966AFAC_40A8FA.pdf#page=28)、[成都理工大学公开手册](https://wxc.cdut.edu.cn/chaoxinyd.pdf#page=11)、[学生手册](https://www.sdor.cn/_upload/article/files/a1/ad/2139b5424c518b948bb811c6aaf3/74349f28-bbc6-4c33-a19b-f0f2f2ed0d58.pdf#page=9)用于确认五种签到、动态码、课堂活动和题型。
- [imfiiish / chaoxing](https://github.com/imfiiish/chaoxing/blob/11e8c0932234068befe34698899b76145b1b4243/docs/API.md#L1724)的本人考勤记录与状态定义。[oines / xxt-sign-android](https://github.com/oines/xxt-sign-android/blob/8d253b6008874b655817f10cd3f556fa803a8f51/docs/签退机制.md)的签退编号及发布时间。[lihe-he / xuexitong](https://github.com/lihe-he/xuexitong/blob/d164be027bddbac3259f475d752d5d9db0b9b59b/cxsign/signer/photo.py)和 [huverse / SuperXD](https://github.com/huverse/SuperXD/blob/e477a0bf0204b13d935ce666cfc5dfb6966b3922/lib/toolbox/chaoxing/chaoxing_photo.dart)的云盘照片上传字段。
- [AneryCoft / course_helper](https://github.com/AneryCoft/course_helper/tree/d9dc834962dd72fac09d2efb944bf8643bf7c84e/lib/api)、[SnowyFRX / HFUTone](https://github.com/SnowyFRX/HFUTone/blob/65b39de6a563c511cfc699680811f314de910280/src/cxinteract.py)的活动类型、选人、评分、投票、问卷和随堂练习说明。[RRRRUDDDD / chaoxing-gui](https://github.com/RRRRUDDDD/chaoxing-gui/tree/2edf5632c205962b0e3465fba59443203f7d2931)、[mikubob / ChaoXingDeskTop](https://github.com/mikubob/ChaoXingDeskTop/blob/e88db85aa08badc7df81d8f26e24d1af231343b6/desktop/vendor/chaoxing/api/ACTIVITY_PROTOCOL.md)、[shirohapantsu / mcp-xxt](https://github.com/shirohapantsu/mcp-xxt/blob/c98f4deeb05a34617e0fa5aed7238989449873b9/skills/mcp-xxt/references/protocol.md)的学生侧题目、题图与选项限制及提交状态。
- [Kenxu2022 / CXUtils](https://github.com/Kenxu2022/CXUtils/tree/e03273dcc82d4519d2410b8b079a1c5d7d43f3ff)、[CXUtils_APP](https://github.com/Kenxu2022/CXUtils_APP/blob/d289e3711732615185931f7a680f431c2512bf86/lib/pages/home/buzzin_page.dart#L237-L249)对抢答人数和参与结果的说明。[apograss / nanyee](https://github.com/apograss/nanyee/blob/7bdcd5645023625b6f9dda1a798e4ae05e9fafbd/android/app/src/test/java/de/nanyee/app/XxtClassroomApiTest.kt#L39-L41)的空评分响应只是合成样例。
- [课堂讨论资料](docs/DISCUSSIONS.md)记录超星公开前端资源与 CXUtils、ChaoXingDeskTop、XATUHelper 的版本。[分组任务资料](docs/GROUPS.md)记录超星的操作说明与 lifegpc、Kelejun 和 fo0kie 等作者公开的跳转与回查行为。另参考了 [Marshmellond / XuexitongJob](https://github.com/Marshmellond/XuexitongJob/blob/97c5ab366ddb240ec0edc0032beff855291dcaf4/Xuexitong.py) 对课堂列表中分组任务与讨论的分类。

## 定位与地图

[coordtransform 0.4.0](https://github.com/athxx/coordtransform-rs) 用于本机坐标换算，见 [MIT 声明](licenses/coordtransform.txt)。该依赖内置的区域边界数据源于 © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright)，适用 [ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/)。坐标系含义参见[百度地图说明](https://lbsyun.baidu.com/docs/jsapi/jsapi4/guide/concept/coord)。

可选在线底图来自 © [OpenStreetMap contributors](https://www.openstreetmap.org/copyright)。图块服务适用[使用政策](https://operations.osmfoundation.org/policies/tiles/)，应用仅在用户开启时请求当前视口内的图块，不捆绑图块或批量离线下载。Apple 客户端使用 [Core Location](https://developer.apple.com/documentation/corelocation)，浏览器及 Android 客户端使用系统支持的网页定位。

## 工具链

MCP 使用 [官方 Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)。HTTP、HTML、SQLite 和移动端桥接等直接依赖见各 crate 的 Cargo.toml，完整版本见 [Cargo.lock](Cargo.lock)。这些依赖具有各自的许可证。Apple、Android 和浏览器系统组件不随源码再分发。

## 学生客户端扩展

各模块的文档列出所依据的学生手册、公开页面、协议参考项目与可核对的版本。上游各自保留原作者与许可证。仓库顶层 MIT 许可仅适用于本项目原创部分。

- [课程与公开课程广场](docs/ENROLLMENT.md)、[学习窗口](docs/STUDY.md)、[学习任务及课程图谱](docs/LEARNING_PLANS.md)、[直播、同步课堂与速课](docs/LIVECLASS.md)、[课堂表单](docs/CLASS_FORMS.md)、[扫码](docs/SCAN.md)。
- [作业和互评](docs/COURSEWORK.md)、[考试](docs/EXAMS.md)、[本机错题本](docs/REVIEW_SET.md)、[学情](docs/INSIGHTS.md)。
- [课程讨论区](docs/FORUM.md)、[学习小组](docs/COMMUNITY.md)、[消息](docs/MESSAGES.md)、[通知](docs/NOTICES.md)。
- [云盘](docs/CLOUD.md)、[笔记](docs/NOTES.md)、[摘录](docs/SHARE.md)、[离线阅读](docs/OFFLINE.md)、[图书和讲座](docs/LIBRARY.md)。

内置 Mozilla [PDF.js 6.5.438](https://github.com/mozilla/pdf.js) 的浏览器脚本和 worker，遵循 [Apache-2.0](licenses/pdfjs.txt)。文件来源和版本校验见离线阅读文档。ZIP 与 XML 读取使用 zip-rs 和 roxmltree，许可证汇总在 [Rust 依赖清单](licenses/RUST-DEPENDENCIES.txt)。课程广场离线演示中的无声介绍短片由 [本地绘制脚本](scripts/render-demo-trailer.cjs) 生成。
