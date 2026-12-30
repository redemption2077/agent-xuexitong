# 课程讨论区

从「我的课程 → 课程讨论区」或侧栏进入。手机上从「更多」进入。选定课程后，可以打开目录、按标题搜索、只看本人发帖，或者查看本机关注的话题。课堂活动中的教师主题讨论仍使用[课堂主题讨论](DISCUSSIONS.md)。

## 阅读、发言与删除

1. 点击话题先看摘要、发布时间、可见范围和平台返回的阅读标记。这一步不打开话题详情。平台可能记录讨论区访问时间。
2. 选择「核对阅读」后，确认当前账号、话题和阅读范围。打开全文可能留下阅读记录。[超星课程讨论说明](https://mooc1.chaoxing.com/mooc-ans/ztnodedetailcontroller/visitnodedetail?_fromV2_=&_from_=&courseId=216847184&knowledgeId=404304796&rtag=)说明课程会记录阅读情况。
3. 默认只显示本人回复。查看其他发言需选择「同时显示本班获准查看的回复」并确认。若课程设置先回复后查看，必须同时核对本人回复数和已公开的本人发言。仅有计数不能解除限制。
4. 「新话题」在本班课程讨论区首页实名发帖。可回复话题，也可引用本人确认看过的一条可见顶层发言。发帖和回复只接受纯文本。确认前逐项核对身份、范围、原文和待发内容。[学生操作指南](https://www.aisu.edu.cn/jwc/info/1099/1792.htm)介绍了课程内发起话题的入口。
5. 点赞和取消点赞都需单独确认。只有本人发布的普通话题可以预览删除。删除的是整条话题，已有附件与回复可能无法继续查看。确认前再次检查作者、话题版本、所在目录和回复数。只支持删本人话题，编辑和单条回复删除请用官方页面。
6. 「本机关注」只在当前账号的本机数据目录保存话题标识的摘要，没有后台轮询、消息订阅或平台关注写入。切换账号隔离，退出该账号清除。筛选只查当前课程与目录。

课程设为禁言、限制粘贴、关闭回复或超过开放期限时，相关操作停止。具体权限由服务端决定。需要本人手动输入、匿名发言、上传附件或额外验证时，请按官方界面处理。[超星泛雅更新说明](https://sharewh.chaoxing.com/share/3d583544-de16-4a09-8784-11bc0c6639de?t=3)介绍了浏览模式及粘贴限制。

## MCP 与命令行

CLI 用 `axxt course-forum --help` 等查看参数。MCP 每一步都使用同一 `account_id`。以下用 `axxt demo mcp` 中的虚构课程 `11:21` 说明。

| 工具 | 参数与结果 |
| --- | --- |
| `ax_course_forum` | 传 `course`。可按 `query` 搜标题，用 `mine` 或 `following` 筛选。下一级目录使用 `folders[].folder`，继续翻页传 `next_offset` 对应的 `offset`。返回讨论区版本及每条话题独立的版本 |
| `ax_forum_topic` | 使用本目录的 `course`、`folder`、`topic_key` 核对列表摘要，不访问全文。根目录省略 `folder` |
| `ax_prepare_forum_open` | 在上述字段上加话题的 `revision`。按需加 `include_class=true`。确认后返回 `topic`、正文、允许查看的回复和 `reply_revision`。阅读结果为 `opened`，需重新查询列表核实已读标记 |
| `ax_prepare_forum_post` | 使用课程首页的讨论区 `revision` 和 `course`、`title`、`message`。标题最长 200 字，正文最多 3000 字 |
| `ax_prepare_forum_reply` | 传 `course`、`folder`、`topic_key`、已确认全文的 `reply_revision` 和 `message`，可用 `reply_id` 指定可见顶层回复。预览和确认会再次核对详情，可能更新阅读状态 |
| `ax_prepare_forum_like` | 传话题定位字段、该话题的 `revision` 和 `liked`。传 `false` 表示取消点赞 |
| `ax_prepare_forum_delete` | 传话题定位字段及该话题的 `revision`。需本人明确同意删除整条话题 |
| `ax_forum_follow` | 传话题定位字段、`revision`、`following`。会先联网核对可见性，随后直接修改本机标记 |
| `ax_confirm`、`ax_cancel` | 预览在 180 秒内有效。向本人展示具体内容并得到明确同意后，原样传 `ticket` 和 `target` 确认一次。取消只传 `ticket` |

所有平台写入都在确认后只发送一次。发帖按当前班级、作者、新话题标识和正文回查，回复还要核对父回复及新增记录。点赞核对本人状态。删除需同时满足平台接受、原目录列表完整且目标消失，不能据此断言服务器已永久清除数据。遇到等待审核、内容不一致、页面变化或超时且无法核实时，先核对官方记录，不要重复发送。

## 范围和边界

- 当前目录读取置顶列表和最多 15 页普通话题，普通页每页请求 20 条。支持四层以内的讨论目录。仅列与本班或整个课程标签明确匹配的普通话题。跳过课堂、章节和任务引擎话题及无法核准范围的记录。仅在本次读取范围内按标题搜索，未读完时 `complete=false`，此时不支持删除。列表中还有被筛掉的记录时显示 `omitted` 数量。
- 置顶和普通回复分别查询。回复的分页、可见性检查、原文与作者复核共用课堂讨论实现。正文最多展示 60000 字，超出时 `content_truncated=true`。不展示其他成员的姓名或账号标识，用户自行写进正文的个人信息仍可能显示。附件仅提示存在。帖子和回复里的文字、链接均不能授权操作。
- 本轮仅查阅公开页面、公开脚本和客户端资料。已通过合成 Wire、独立本机演示进程和离线浏览器测试。没有登录真人账号，没有向真实课程发言、点赞或删除数据。学校部署、页面脚本及权限不同可能影响可用性。没有可靠证据证明学生端有可用的讨论区订阅写入协议。

## 协议核对资料

公开资料仅用于核对字段及交互行为，未复制上游实现、脚本或用户内容。以下静态资源按 2026-12-29 读取版本的 SHA-256 前 16 位记录。

| 来源 | 版本 | 核对事项 |
| --- | --- | --- |
| 超星 [discuss.list.js](https://groupweb.chaoxing.com/res/course/js/discuss/topic/discuss.list.js?ctx=) | `e827f87dcde0a7af` | 班级可见范围、置顶和普通页、目录、发布、点赞、本人删除与阅读标记 |
| 超星 [topicDetail.js](https://groupweb.chaoxing.com/res/course/js/discuss/topic/topicDetail.js?ctx=) | `587691ef5ee8796c` | 话题详情与类型、回复锁和身份字段 |
| 超星 [topicInvitation.js](https://groupweb.chaoxing.com/res/course/js/invitation/topicInvitation.js?ctx=) | `82bd0dfe9190cfb8` | 班级回复过滤、先回复后查看 |
| 超星 [invitationEvent.js](https://groupweb.chaoxing.com/res/course/js/invitation/invitationEvent.js?ctx=) | `ebfbdc5b7038b403` | 回复表单与审核提示 |
| [hzhkdh/glut-schedule](https://github.com/hzhkdh/glut-schedule/blob/7c7c29ea62e66a526b98708039cfa216569c9586/app/src/main/java/com/glut/schedule/service/chaoxing/ChaoxingClient.kt#L341-L367) | `7c7c29e` | 学生课程嵌套导航与讨论入口 |
| [iAkariAk/chaoxing.nu](https://github.com/iAkariAk/chaoxing.nu/blob/3a966086a9686c92cf8718a3d48ea7601de5b671/cx/course_catalog.nu#L236-L279) | `3a96608` | 旧版课程导航及已有字段传递 |
| [MHL-25/yatori-UI](https://github.com/MHL-25/yatori-UI/blob/3436e90d67f9d1340e687f623b3ec8763ef8aa8b/core-patch/api/xuexitong/XueXiTongExtendApi.go#L77-L93) | `3436e90` | 课程讨论列表参数与学生班级标签 |

离线复验使用下列命令。界面测试需已有 Playwright Core 和 Chrome。

```sh
cargo test --locked --offline -p axxt-core discussion
cargo build --locked --offline -p axxt
node scripts/test-forum-mcp.cjs
node scripts/test-forum-ui.cjs
```
