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
| [AneryCoft / course_helper](https://github.com/AneryCoft/course_helper) | 课堂互动功能及字段语义对照 | GPL-3.0，未复用源码 |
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

## 工具链

MCP 使用 [官方 Rust SDK](https://github.com/modelcontextprotocol/rust-sdk)。HTTP、HTML、SQLite 和移动端桥接等直接依赖见各 crate 的 Cargo.toml，完整版本见 [Cargo.lock](Cargo.lock)。这些依赖具有各自的许可证。Apple、Android 和浏览器系统组件不随源码再分发。
