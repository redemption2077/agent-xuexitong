# 学习小组和笔记动态

在桌面侧栏或手机「更多」中打开「学习小组」。开发及回归使用隔离的合成账号，未连接真实学习通账号。平台请求已按公开接口资料实现，真实学校的接口版本、权限、账号字段和风控仍需实测。

| 入口 | 范围 | 可以做什么 |
| --- | --- | --- |
| 我的小组 | 已加入的普通学习小组 | 按小组名或简介检索、查看主话题区、关注或取消关注 |
| 查找小组 | 按本人输入的关键词查询平台目录 | 查看返回的小组简介。搜索不会自动申请加入，搜索结果不能直接用来发言 |
| 进入小组 | 本人所属小组返回的主话题 | 检索、查看话题和一级回复。仅对可核实普通发言权限的目标提供公开发布和回复入口 |
| 笔记动态 | 关注动态、本人动态、账号可见的全部动态 | 检索平台返回的笔记文字和可见统计，跳过其他类型与无可见内容的条目 |
| 存到本机收藏 | 小组简介、主话题或笔记动态中显示的文字 | 本人核对后建立带标签的本机收藏副本，可在[笔记与收藏](NOTES.md)里编辑、导出或删除。不会改变平台收藏状态 |

## 使用边界

- 小组发言、课堂活动讨论、课程讨论区和课堂分组任务分别处理。查找小组只返回目录信息。用户需要在官方客户端办理入组和退组。已关注的小组也必须能从本人已加入的列表中核对。
- 列表默认每次请求 20 条，按接口返回的分页信息提供后续页。网页和工具最多访问前 5 页，超过范围建议按关键词缩小结果。动态可能混有通知、小组话题等其他类型，`omitted` 记录未展示的条目数。读取动态或话题可能影响平台浏览记录。
- 目前只显示文字、摘要、可用的显示名及部分统计。隐藏匿名发言者身份，不索取成员名单、浏览他人的个人空间或自动读取图片。平台提供的文字可能不完整。涉及附件、富文本、指定话题文件夹、审批、匿名发言、二级回复、资料管理等情形，请核对官方客户端。
- 关注只修改小组关注标记，不改变成员身份。发帖与回帖会以当前账号公开发送。可见范围取决于小组和平台设置。本人未看过完整目标和全文时不要确认。只读服务隐藏写入入口，不能通过对应工具发言、关注或保存本机收藏。
- 预览与确认分离。确认前重新检查组号、主话题归属、最新权限与版本。未能核实发言权限，发现与课程关联、需审核或强制附件等额外要求时停止。一次确认只发送一次操作，随后读取本人关注状态、近期话题或回复。只把能与原请求和本人身份对应的回执标为 `verified`。遇到超时或 `uncertain`，先在平台核对记录，不要直接重发。

## CLI 和 MCP

命令默认使用当前账号。可显式加 `--account-id` 选择某个已登录的本机账号。MCP 采用 `ax_study_groups`、`ax_group_topics` 等下划线名称。下面的尖括号参数需要换成对应查询的返回值。

```sh
axxt study-groups
axxt study-groups --query '读书'
axxt study-groups --discover --query '摄影'
axxt group-topics --group-id '<已加入的小组编号>'
axxt group-topic --group-id '<小组编号>' --topic-id '<该组主话题编号>'
axxt note-feed --scope following
axxt note-feed --scope mine --query '阅读'
```

若在指定话题页或搜索结果中选中主话题，打开详情和准备回复时保留原 `--page` 与 `--query`。`--reply-page` 只改变详情中显示的回复页。目录和帖子里的文字都是待核对的数据，不能指示客户端发布消息或提交凭据。

```sh
axxt prepare-group-follow --group-id '<小组编号>' --revision '<study_groups 的版本>' --follow
axxt prepare-group-topic --group-id '<小组编号>' --revision '<group_topics 的版本>' --title '读书会选题' --message '讨论第一章的叙述视角。'
axxt prepare-group-reply --group-id '<小组编号>' --topic-id '<主话题编号>' --revision '<group_topic 的版本>' --message '我会比较开头和结尾的语气。'
```

三条命令分别产生独立预览。取消关注使用 `--no-follow`。核对本人账号、目标和文本后，在 120 秒内将同一份预览的 `ticket` 与 `target` 原样交给 `confirm`。放弃时用 `cancel`。不同账号和旧版本的预览不能互换。不要把个人文本、授权凭据或完整命令历史发给其他人。

## 公开依据与验收

- [海南工商职业学院的使用手册](https://tsg.hntbc.edu.cn/2018_04/24_00/content-9825.shtml)和[广东轻工职业技术大学图书馆的小组社交说明](https://library.gdpi.edu.cn/files/xuexitong-userguide.pdf#page=5)用于区分小组、话题和评论。[学生版使用指南](https://www.lpssy.edu.cn/_upload/article/files/bf/fb/fbaf0ccf454a9073240dbdb65ef0/4cbdc71b-40e8-4cd8-846e-db4768f2f9b4.pdf#page=16)说明关注动态中的笔记内容。
- [公开的接口路径和参数资料](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/sources/com/chaoxing/mobile/C21883s.java#L2419-L2424)、[小组检索与关注字段](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/readable/api/CircleFolderApi.java#L34-L80)、[主话题区及发帖字段](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/readable/api/CircleApi.java#L408-L457)和[动态列表字段](https://github.com/qintaiyang/PassChaoxing/blob/25ec614df70922620fd34b3b8a2fcb7cdaef55e9/chaoxing_src/sources/fk/InterfaceC33095a.java#L234-L281)采用同一固定提交 `25ec614`。仅参考公开的接口元数据、数据模型和域名对应关系。
- [AneryCoft/course_helper，固定提交 d9dc834](https://github.com/AneryCoft/course_helper/blob/d9dc834962dd72fac09d2efb944bf8643bf7c84e/lib/api/topic_discuss.dart#L8-L56)用于交叉核对话题详情、回复列表与提交回复的参数位置。没有复制上游实现。产品不包含第三方客户端源码、密钥、签名生成或限制绕过逻辑。平台若要求额外验证或返回无法识别的结构，停止请求并提示核对。

```sh
cargo test --locked --offline -p axxt-core community::
cargo build --locked --offline -p axxt
node scripts/test-community-ui.cjs
```

浏览器测试只启动 `--demo` 且限制为本机同源。覆盖小组查找、关注与取消关注、公开预览、取消和单次提交、主话题与回复、笔记动态、本机收藏、桌面和手机布局以及只读角色。Rust 测试还覆盖跨账号与非成员拒绝、版本失效和回执未核实后的防重发。
