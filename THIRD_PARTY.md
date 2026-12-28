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
| [Samueli924 / chaoxing](https://github.com/Samueli924/chaoxing) | 任务点处理的失败状态与回归思路 | 仅参考 |

未声明允许再分发的代码不纳入仓库。GPL 项目只用于功能和公开协议字段对照。本项目 MIT 许可仅覆盖原创部分，不替代上游作者的版权和许可。

## 代码与适配

随源码和 wheel 一起分发的许可文本位于 [licenses](src/agent_xuexitong/licenses/)。

- [DanMo661 MIT](src/agent_xuexitong/licenses/DanMo661.txt) · 从对应版本的 client.py 选取课程、课表、作业列表、资料、活动、通知、云盘等解析和读取方法，移至 _read/client.py。删除自动登录与写入、宽松选课、重试适配器和无约束路径，更新分页、去重、日历与空结果识别。
- [C010s2 MIT](src/agent_xuexitong/licenses/C010s2.txt) · 参考并移植作业表单、章节卡片、附件与课程播放器处理。未引入字体数据、伪装浏览器环境或模拟人类操作的代码。
- [XueQian17654 MIT](src/agent_xuexitong/licenses/XueQian17654.txt) · 参考课程会话、消息同步与消息字段映射，适配统一的临时浏览器上下文。
- [yjp-jdp MIT](src/agent_xuexitong/licenses/yjp-jdp.txt) · 参考扫码登录流程和草稿字段，改用按域保存的会话、受限跳转和独立的登录检查。
- ShizkMoon 与 HEDBS 的对应版本未见明确的再分发许可。仅对照公开功能和行为测试，未复制项目源码、测试用例或数据。
