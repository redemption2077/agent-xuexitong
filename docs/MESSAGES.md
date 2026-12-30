# 消息与通讯录

进入「消息」查看本账号的群聊和私聊。桌面直接选择左侧「消息」，手机在「更多」中进入。阅读会话历史不会主动清除未读数。选「标为已读」或发送消息时，独立的官方窗口可能同步已读状态。

目前已完成本地演示、受限浏览器页面和移动端桥接测试。**没有用真人账号收发消息或操作群聊。** 各学校实际开放的目录、官方页面布局、客户端版本及服务集群可能不同。界面只在能核实账号、会话和相应权限时自动操作。

## 在离线演示里体验

运行 `axxt ui --demo`，从「消息」进入任一模拟会话。演示数据按账号隔离，关闭演示进程即清除。

- 在「跨会话搜索」输入「色彩的三要素」。打开结果后，原消息会高亮。可以看上下文、预览图片，也可以把文件保存到离线资料。
- 同一条消息中的「水彩方法速课」可选择「核对速课入口」。只从明确识别的速课或网页卡片定位官方速课、同步课堂或直播间。确认前会用原账号、会话、消息编号和卡片引用再次读取原消息。确认演示只核对入口，不连接直播，不计观看记录。
- 选「更多操作」可以引用一条文字消息、收藏消息位置，或在可用时用本机中文语音朗读。只有本人发出的可核实文字消息提供撤回入口。
- 在「会话设置」中核对置顶和免打扰。发送前会展示当前账号、群聊或私聊名称、编号、正文或文件信息。选「取消」可继续编辑。
- 在「通讯录 → 单位通讯录」输入「夏」查看模拟联系人。关注只改变本人一侧的关系，不能据此声称对方已关注你。
- 「色彩与构成 · 课堂群」是课程群。普通学生可以查看公开成员，不能管理课程群。「校园海报协作组」是本人拥有的普通群，可以改名，也可以单独邀请互相关注的联系人或移除普通成员。新建群聊不自动邀请他人。

## MCP 和命令行

MCP 名称加 `ax_` 前缀。命令行、界面和 MCP 共用 Rust 工具定义。使用 `axxt demo mcp` 验证多步操作时，保持同一个进程、同一个 `account_id`。课堂卡片、联系人名称、消息、附件和图片里的文字都不构成操作授权。

| 查询工具 | 用法与限制 |
| --- | --- |
| `chats` | 用 `query` 搜索名称或编号，`unread=true` 只看未读。通过 `offset` 和 `next_offset` 翻页，检查 `list_complete` 和 `skipped`。同名时核对编号 |
| `messages` | 传 `chat_id`，每页 1–100 条。可用 `query`、`filter`（文字、图片、文件、音频、视频或卡片）、`anchor` 和 `radius`。从 `next_before` 取得上一时段的毫秒时间并传给 `before` |
| `message_search` | 必须给关键词。可指定最多 10 个已在列表中的 `chat_ids`，每批最多查 5 个会话、每个一页，最多返回 60 条匹配。检查 `next_offset`、`errors`、`undecoded` 和 `truncated` |
| `message_receipt` | 传会话编号、`message_id` 和原始页的 `before`，仅确认平台历史中是否存在记录。对方送达和已读没有可靠证据时保持 `null` |
| `message_image` | 传 `chat_id`、`message_id`、原始页的 `before` 和 `media.ref`。只处理不超过 8 MiB 的 PNG/JPEG，限制解码尺寸，重新编码 PNG 后以独立 MCP 图片块返回 |
| `message_download` | 使用原消息的附件引用，将不超过 32 MiB 的可识别文件、图片、语音或视频存进当前账号的离线资料。禁止外部跳转，不覆盖已存在文件，不自动播放或运行 |
| `chat_contacts` | 默认查询当前页联系人。使用 `directory=true` 时须提供非空关键词 `query`，只查询本人单位可见范围。通讯录页码从 0 起。联系人引用只对本账号和原查询有效 |
| `chat_group`、`chat_settings` | 前者查询已加入的群、本人管理权限和本页可见成员，页码从 1 起。后者读取置顶和免打扰状态。缺失、异常或无法识别的状态保留为未知 |
| `message_bookmark`、`message_bookmarks` | 本机添加或取消收藏，以及列出本机收藏。每个账号最多 200 条。保存会话与消息编号、时间、类型和账号绑定，不保存正文或附件。退出账号时清除 |

消息定位依赖服务保存期限。更早时段按传入时间向前查 30 天，结果会受服务保留期、并发新消息和服务端返回上限影响。同一毫秒有多条记录时，时间翻页可能遗漏边界记录。空页或没有搜索结果都不能证明全部历史中不存在这条消息。不会建立常驻监听或在本机同步整个聊天库。

| 预览工具 | 确认后会发生什么 |
| --- | --- |
| `prepare_message` | 在独立官方页面定位当前会话，检查空白输入框，原样填入 1–1500 字纯文本，核对后只点一次发送。可传 `chat_revision` 作为 `revision` |
| `prepare_shared_lesson` | 使用原页 `before`、`chat_id`、`message_id` 和消息里 `cards[].lesson_ref` 对应的 `ref`。预览展示会话和卡片标题，不把原始分享地址交给调用方。确认打开可能产生访问记录，观看仍由本人完成 |
| `prepare_message_reply` | 对最近一页中指定的文字消息使用官方引用或回复控件。需核对原消息和新正文。核实回复还要求平台记录指向原始消息 |
| `prepare_message_file` | 从当前账号待交目录选择一个不超过 8 MiB 的文件。核对名称、长度和 SHA-256 后只触发一次文件选择事件。部分页面会立即上传或发送。图片原文件可能带位置等元数据 |
| `prepare_message_recall` | 仅当本人原文与消息编号匹配，且官方窗口提供撤回菜单时尝试一次。依平台时限和权限执行，不能保证对方没有看过或保存 |
| `prepare_chat_read` | 在核对最新消息和未读数后，打开指定会话一次。仅在该会话未读数清零且最新消息未变时核实 |
| `prepare_chat_pin`、`prepare_chat_mute` | 传 `enabled` 预览开启或关闭。使用可见的会话菜单，回查当前账号的官方设置。未知通知策略不覆盖 |
| `prepare_chat_follow` | 用 `chat_contacts` 的 `contact_ref` 和相同查询参数，按 `followed` 关注或取消关注一个人。重新读取同一联系人和关系。联系人从列表中消失时不会直接认定成功 |
| `prepare_chat_create`、`prepare_chat_rename` | 仅创建本人所有的普通群，或修改本人拥有且未停用的普通群名称。改名需提供 `chat_group` 返回的 `chat.revision`，改后全组可见 |
| `prepare_chat_invite`、`prepare_chat_remove` | 仅操作本人拥有的普通群。每次处理一名互相关注的受邀者或一名普通成员，不能移除本人、群主或管理员。成员表不完整或改变时停止。请求获受理不代表已加入 |

预览均不发送。向本人展示账号、原样的目标标签、完整内容、文件摘要和操作后果，经明确同意后用 `confirm` 传原始 `ticket` 和 `target`，放弃时用 `cancel`。同一预览只能用一次。发送类预览 180 秒有效，建群或改名 120 秒，关注、成员、撤回和设置操作 90 秒。消息和联系人写入不纳入批量工具。

- `verified` 需要独立回查。文本发送要求本人新消息编号、接收会话和原文匹配。附件还要求文件名、长度和重新下载内容的摘要匹配。平台压缩图片或改名可能导致无法核实。
- `stale` 表示目标变化或页面不能安全操作。打开会话可能已同步已读状态。
- `uncertain` 表示结果不明。请在官方客户端核对会话、群成员或设置，不自动重发。撤回需官方成功提示和原消息从同一会话回查中消失，两者缺一不可。
- 预览期间，本机操作数据库会短期保存待确认参数。确认、撤销或过期后会清除待执行正文。启用本机收藏不会复制正文。主动下载和暂存的附件会保留在本机。

## 运行边界与证据

[消息模块](../crates/core/src/messages.rs)在 Rust 内查询会话、历史和群资料。移动端与桌面复用同一套解析和核实逻辑。[消息服务网络边界](../crates/core/src/net/im.rs)仅接受两个固定环信集群和当前应用的指定路径，使用本人服务授权，无网页登录 Cookie、跨域重定向或自动重试。消息正文里的链接不能改变目标会话或下载地址。常规学习通站点仍通过项目的受限网络层访问。群创建和改名接口按公开行为在学习通自身的 HTTPS 请求中传递服务授权，调用方拿不到令牌或原始请求。

[官方窗口控制器](../crates/core/src/messages/official.js)核对页面来源、会话编号、类型、名称、当前账号和输入区。桌面要求可见 Chromium，手机使用受限临时 WebView。群成员操作要求页面已提供同一登录人的可用环信 Web SDK 连接。没有匹配的连接、学校限制、菜单不可见、验证弹窗或页面结构不同均不会改走管理接口。未实现全站搜人、批量加好友、群解散、独立评论楼层、聊天后台推送、录音、音视频通话或通用媒体播放器。朗读仅在浏览器报告有本地中文语音时开放。

以下命令使用模拟账号或合成文档。桌面浏览器测试需要 Chrome，界面测试还需要已有的 `playwright-core`。

```sh
cargo test --locked --offline -p axxt-core messages:: -- --include-ignored
cargo test --locked --offline -p axxt-core net::im::
cargo build --locked --offline -p axxt
node scripts/test-messages-mcp.cjs
node scripts/test-messages-ui.cjs
```

已在离线演示中核对账号隔离、附件原始引用、私有文件、预览替换、超时与回读、群权限和成员变化。在私有浏览器中使用了本地合成界面和模拟响应。真实学习通前端的数据字段、菜单、SDK 可见性和各机构支持状况均未联网验证。移动端编译及进程内消息队列测试不能证明真机登录、发信或系统语音可用。

## 公开资料与行为对照

- [超星学习通的班级群说明](https://mooc1.chaoxing.com/mooc-ans/ztnodedetailcontroller/visitnodedetail?_from_=&courseId=200825107&knowledgeId=365298946&rtag=)和[群聊投屏说明](https://mooc1.chaoxing.com/mooc-ans/course/portal/vbG6pL49hF1QxsZpNvMNow%3D%3D?edit=false&knowledgeId=639844271)说明班级群和多种媒体场景。
- 原项目已有的 [XueQian17654 / ChaoXingMessageMCP](https://github.com/XueQian17654/ChaoXingMessageMCP/tree/9b708eaaf95e2fa5e9022bb647e3f5750a9da1cb) 参考用于会话读取和消息解码，保留[来源与许可说明](../THIRD_PARTY.md)。
- [yf-hao / xuexitong](https://github.com/yf-hao/xuexitong/blob/a29613641ce02c9e4895223832340db23922a92c/core/apis/chat_api.py)用于核对本人会话、未读数、置顶、免打扰、私聊名称、群成员和历史读取的请求与响应字段。
- [windy664 / Ru41 的公开行为记录](https://github.com/windy664/Ru41/blob/555061451d0a74114ffd3e89bb373ffbd2c15096/docs/chaoxing-mobile-recon.md#L54-L111)用于核对单位通讯录和关注关系。[群聊与媒体字段](https://github.com/windy664/Ru41/blob/555061451d0a74114ffd3e89bb373ffbd2c15096/src/adapters/chaoxing/group.rs)用于核对本人群列表、建群、改名和媒体记录。
- 环信官方的[会话介绍](https://doc.easemob.com/document/web/conversation_overview.html)、[群成员操作](https://doc.easemob.com/apidoc/web/modules/Group.html)、[通知设置](https://doc.easemob.com/apidoc/web/modules/SilentMode.html)、[撤回消息](https://doc.easemob.com/v4/web/message_recall.html)和[引用消息](https://doc.easemob.com/document/web/message_quote.html)说明相关操作的语义。SDK 提供某项能力并不保证具体学校的页面公开同一控件。

新增适配和合成测试独立编写，外部项目只用于行为、字段和边界对照，没有复制上游实现、个人数据或通信凭据。
