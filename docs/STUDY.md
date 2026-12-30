# 章节学习与窗口回查

进入「我的课程 → 学习窗口」选课和章节。手机也可在「更多」中进入。选择单项可播放视频或音频、阅读文档与图书、复习已完成的内容、查看选学材料。选择「按顺序学习」只处理明确待做的资源，遇到测验、直播、未知状态或其他互动会停下。章节测验和直播各自进入对应功能。打开前核对账号、课程、章节和清单，再确认一次。

桌面在独立的可见 Chromium 中打开官方页面。iOS 使用临时 WKWebView，Android 使用与本地界面分开的 WebView。移动端一次只允许一个官方窗口，登录、消息、考试、通知和学习不能同时占用浏览器。进入前先核对官方页面中的本人账号。在移动端，使用上方按钮返回客户端或查看官方页。学习页面保持在前台，若系统要求手势，请本人点播放。文档和图书需要本人阅读、翻页。即使平台刚打开就返回完成记录，窗口也会保留阅读页面。读完后回到客户端点「读完，继续」。弹题、人脸核验和平台限制由本人处理。

## 工具

工具在 MCP 中加 `ax_` 前缀，均可显式指定 `account_id`。打开窗口需同一账号新生成的预览，经本人核对后用 `confirm` 传入原样的 `ticket` 和 `target`。取消待确认预览可用 `cancel`。

| 工具 | 用途 |
| --- | --- |
| `chapters`、`tasks` | 传 `course`，任务点另传 `chapter_id`。返回页码 `page` 与页内下标 `card_index`，均从零开始 |
| `prepare_study` | 传课程、章节，可另传唯一 `job_id`。选学课件没有编号时同时传 `page` 和 `card_index`。不指定单项则预览待学清单 |
| `prepare_window` | 打开官方课程首页。提供 `activity_id` 时还会先复核活动名称。已识别的 AI 实践可直达官方作答或情境对话页。作答和提交由本人操作 |
| `window_list` | 当前账号、本次登录最近 30 个课程与学习窗口，返回 `window_id` |
| `window_status` | 按 `window_id` 读取本机播放、阅读、等待用户操作及上次核验结果 |
| `study_check` | 按 `window_id` 重新读取平台章节。核对页码、任务、名称、资源标识和平台状态，关闭窗口后也能查 |
| `study_next` | 仅在 `window_status` 返回 `awaiting_reader` 且本人读完时传 `window_id`、`current.job_id`。这只会继续已确认清单，不会上报学习时长 |
| `stop_window` | 请求关闭本人指定窗口。若返回 `stop_requested`，可在 `window_status` 确认最终状态 |
| `progress` | 分批查看课程总体进度。没有进度的课程单独标注，未计为完成 |

目录的 `units` 保留标题和没有小节的章，`items` 只列可定位小节，`unit_index` 从零开始。折叠目录仍可有小节。未识别的条目、重复编号或分页会令 `complete=false`。

任务清单的 `content_pages` 单列可见正文、图片和链接数量，和附件可能重叠。附件为空时仍可能有下一页。`coverage` 说明分页收尾依据，`complete` 只代表当前可读清单的覆盖情况。图片资源用 `resource` 标示。未给出任务标记时 `required=null`，历史编号不能证明完成，未给出播放进度也不能当成零。标为 `manual_preview` 的视频或文档可按 `page` 和 `card_index` 单独打开，客户端不触发播放，不计作已通过。

`badge` 记录目录标注，`pending_count` 表示明确的待完成个数。二者都不能说明课程权重或每项分值。任务附件有独立的 `jobid`，缺少通过标记时，客户端只对已识别的类型查询本人学习记录，最多八页。只有当前班级下章节号、任务号、附件号和类型唯一匹配，且记录明确完成，才补记 `passed` 与 `state_source=learning_records`。缺少记录不推断未做，核对出错见 `record_issue`。仅有 `property._jobid` 可作定位线索。

视频附件的 `play_time_ms` 是返回的播放位置，单位为毫秒。资源时长 `duration` 以秒为单位。累计观看时间取本人学习记录的 `watch_ms`。回到零位置或多次观看都不能推断完成状态。

播放时钟与平台完成记录分开。只有原先待做且回查同一任务已通过的编号会进入 `verified`。选择已完成或选学的单项时，仅定位官方课件，不自动播放或推进清单。平台仍可能记录访问。若任务已变化或记录延迟，先查官方页面与 `study_check`，勿重复启动。客户端不生成学习时长报告，不修改播放速率或跳转进度，也不代答弹题。

## 兼容范围与验证

优先读取页面的卡片总数，最多 32 页。无总数时按已知 `num` 规则逐页读取，遇到明确的可见空页标记时结束。空响应、重复页或缺失的后续页面按不完整处理。无总数且连续 7 页均非空时标记 `complete=false`，不会据此启动连续学习。平台更改页面布局、嵌入跨域媒体、要求专用客户端或有其他交互限制时，播放器数据可能无法读取。手机切后台或进程被系统终止时，回到前台核实本次记录。学习观察最长四小时。

离线演示仅以虚构的任务列表、窗口状态和回执验证交互，不启动真实课程、生成学习记录或播放媒体。演示课「色彩与构成」含「色彩基础」「水彩与声音」。后一章含两页，可测试音频、图书、文档、PPT、速课以及在直播前结束清单。单独打开「水彩入门图鉴」可体验模拟平台返回完成记录后继续阅读。以下检查覆盖 Rust 授权和账号隔离、私有浏览器合成页面、跨端原生路由规则与桌面和手机宽度的演示界面。这些离线检查无法验证真实学校的播放器和服务器回执。

本轮另用真实账号核对了指定课程的目录、任务点和已有进度，抽查官方文档及视频预览。预览前后没有新增已完成项。没有验证真实任务从待做到通过的过程。见[现场证据](qa/EVIDENCE.md#二主课与对照课)。

```sh
cargo test --locked --offline -p axxt-core windows:: -- --include-ignored
cargo test --locked --offline -p axxt-core native::tests
scripts/test-official-routes.sh
cargo build --locked --offline -p axxt
node scripts/test-study-ui.cjs
node scripts/test-study-mcp.cjs
```

路由测试使用 Swift、JDK 11 以上版本和 Python 3，浏览器测试使用本机 Chrome 和 Playwright Core。移动端只能查看本次登录范围内的窗口元数据，退出登录时清理本机窗口记录。端内协议不向页面、HTTP 或 MCP 提供任意脚本或浏览器地址。

## 公开资料

[Samueli924 / chaoxing 的章节和卡片读取](https://github.com/Samueli924/chaoxing/blob/f4c9b3979ba9ae6577a6ea302317817136254e75/api/base.py#L612-L655)用于核对课程、班级、章节和 `num` 分页字段。[C010s2 / cx-mcp 的章节功能说明](https://github.com/C010s2/cx-mcp/blob/03ebd958b673c75c76a705fc692b374e4587915a/README.md#L60-L70)用于对照任务清单、播放、测验和进度查询的含义。[公开页面字段示例](https://github.com/luoyanhan/chaoxing/blob/85b088108b4ecd4b717809e5cc69591cb46cd6df/chaoxing.py#L53-L62)用于对照 `changeDisplayContent` 的章节标识和顺序。以上只作公开字段及使用场景对照，未复制上游实现、题库、签名或进度上报逻辑。

[南京邮电大学同步课堂资料第 26 页](https://jwc.njupt.edu.cn/_upload/article/files/19/8b/c6e69d704dc598e1f0210630b64f/5a851356-2d8a-4a92-8ade-12ccf2a458a8.pdf#page=26)展示了学生输入邀请码进入同步课堂的方式。移动端只接受有限入口，详见[直播与回放](LIVECLASS.md)。
