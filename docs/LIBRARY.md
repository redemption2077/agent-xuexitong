# 图书馆、讲座与阅读记录

在「图书馆 → 搜书」输入关键词，选择全部字段、书名或作者。也可展开「按分类查找」。同名书按书号区分，详情中可核对作者、出版社、出版日期、页数、内容提要和试读标记。公开检索无需学习通账号。检索词会发给超星读书，请勿输入个人信息或登录凭据。

在「图书馆 → 讲座」按栏目查看超星名师讲坛的首页推荐。这里也能看微专题的简介和集数。可按标题、主讲人、单位职称或简介筛选本栏。讲座筛选在运行服务的主机上完成。

## 读者可以做什么

| MCP 工具 | 使用方式 |
| --- | --- |
| `ax_library_catalog` | 读取超星读书当时显示的推荐和分类。 |
| `ax_book_search` | `query` 填关键词，`field` 可选 `all`、`name`、`author`，也可传分类编号 `category`。传 `published_first=true` 按出版日期排序。每页 10 条，用返回的 `next_page` 继续查询。站点的分页器限制在前 200 页，`truncated=true` 时应缩小条件。 |
| `ax_book_detail` | 使用完整 `book_id` 查询书目。若没有识别到公开试读入口，`trial` 为空。 |
| `ax_book_trial` | 用详情中的 `book_id` 和 `revision` 复核同一版书及其官方阅读入口。返回公开页 `reader_link`，实际阅读范围由超星决定。 |
| `ax_library_lectures` | 参数 `channel` 支持 `daily` 每日讲座、`classics` 名师解经典、`highlights` 视野新知、`capsules` 知识胶囊及 `topics` 微专题。可选 `query` 仅筛选当前推荐，`listed` 是本次栏目条数，`matched` 是命中数。 |
| `ax_lecture_entry` | 每日讲座中 `can_check_entry=true` 的条目可用。传该行 `id` 作为 `sid` 及原样的 `revision`。复核公开推荐和官方页面一致后显示时长、关键词、简介及公开导航字段。 |
| `ax_save_book` | 按详情中的书号和修订号再核对一次，加入本机书架。仅保存书目元数据。 |
| `ax_bookshelf` | 查看当前账号保存的书目、书签、最近 100 次手动记录的进度和还书清单。可用 `query` 搜书名、作者、书签备注或馆名。 |
| `ax_book_update` | 取书架中该书最新的 `revision`，带上 `book_id`。操作 `progress`、`bookmark`、`unbookmark` 都需要 `page`。书签可填 `note`。操作 `remove` 会删除本机书目及其书签和进度。 |
| `ax_library_loan` | 仅维护个人还书清单。`add` 填 `title`、`due_date` 和可选馆名 `library`。其余操作带上清单中的 `loan_id` 和最新 `revision`，可用 `adjust` 更正日期、`returned` 标记自己已经归还、`remove` 删除记录。应还日期按北京时间计算。 |

CLI 采用同一组参数，工具名前缀去掉 `ax_`，下划线改为连字符。多账号操作时每步传同一个 `--account-id`。

```sh
axxt library-catalog
axxt book-search --query 老子 --field name
axxt book-search --query 老子 --field name --page 2
axxt book-search --category 0204
axxt book-detail --book-id "$BOOK_ID"
axxt book-trial --book-id "$BOOK_ID" --revision "$DETAIL_REVISION"
axxt library-lectures --channel daily
axxt library-lectures --channel topics
axxt lecture-entry --sid "$SID" --revision "$LECTURE_REVISION"
```

用检索结果中的书号替换 `BOOK_ID`，用同一书目的详情修订号替换 `DETAIL_REVISION`。加入书架后，修改阅读记录时需改用书架内的本机修订号。记录更新时会核对版本并重读本机存档。最后一条命令里的编号和版本来自同一条标注免费入口的每日讲座。

## 权限与数据

- 图书检索、详情和入口核验只匿名请求固定的 HTTPS 公开站点，不发送学习通 Cookie，不跟随重定向。搜索结果中附带的目录页码只用于定位内容，不扩大阅读权限。无法识别的页面会报错，空结果页的相关推荐不计入命中。
- 点击「在超星试读」才核对并展示官方入口。网页端使用仅允许脚本的隔离阅读框，可另开标签或复制地址。原生客户端提供系统浏览器入口。外部浏览器可能使用它自己的登录状态。书页由超星控制，客户端不读取或保存阅读器内部地址、书页图片或受限正文。打开页面不会自动改变学习进度。
- 每日讲座只有在官网列表和页面都标注免费，且标题、编号和站点提供的公开导航标识一致时，才提供「在超星观看」。用户另行点击后打开官方页面。不会下载音视频、替用户开始播放或上报进度。其他栏目只显示公开推荐资料。
- 本机书架和还书清单需要当前账号已保存登录，按账号分别存进私有目录的 `library.json`。退出登录保留记录，移除最后一条记录后清除文件。本机记录不上传。服务器模式下“本机”指运行 Rust 服务的主机。只读服务不开放修改工具。
- 还书清单只记录用户输入。各校是否提供馆藏、当前借阅、预约或续借，取决于校馆系统和借阅证绑定。没有发起校馆借还、预约、续借、付费、文献传递或同步官方书架。

## 公开资料与验证

页面结构依据[超星读书首页](https://book.chaoxing.com/)、[中国哲学分类](https://book.chaoxing.com/search/keyword_/fenleiID_0204/field_01/sortName_/nPage_1/size_10.html)和[公开书目详情示例](https://book.chaoxing.com/ebook/detail_811992645723b26513d81b55e7affae0fa8c44c15.html)。另对照 [icexmoon/user-script 的公开检索入口](https://github.com/icexmoon/user-script/blob/7dbafad45d74019e3c2dd53cbdc4909658813c7c/scripts/douban-helper.js)，仅核实公开路由，未复制实现。关于机构权限与可用模块，参见[天津中医药大学图书馆的移动图书馆说明](https://lib.tjutcm.edu.cn/info/1180/1777.htm)、[超星移动图书馆平台用户使用手册](https://tsg.zjjc.edu.cn/p102/gmzy/20260310/63145.html)和[学习通移动图书馆使用说明](https://www.sxftc.edu.cn/tsg/info/1713/11612.htm)。

公开讲座来源为[超星名师讲坛首页](https://ssvideo.superlib.com/pc/home/index)及其展示的[每日讲座](https://ssvideo.superlib.com/data/home/pastLectures)、[经典](https://ssvideo.superlib.com/data/home/recommend/classics?cpage=1&pageSize=24)、[新知](https://ssvideo.superlib.com/data/home/recommend/module?pageSize=8)、[知识胶囊](https://ssvideo.superlib.com/data/home/capsules)和[微专题](https://ssvideo.superlib.com/data/home/microMajor)栏目。另参见[浙江师范大学图书馆的讲坛操作手册](https://lib.zjnu.edu.cn/_upload/article/files/db/c0/5d66608e49bc85992889c4dc167c/0593f47b-b8e8-4c48-811d-3e0461772b2e.pdf)。

[超星发现](https://www.zhizhen.com/)、[超星期刊导航](https://qikan.chaoxing.com/search/openmag)、移动期刊目录和讲坛全站搜索在本轮匿名访问时转向登录，均停止在跳转处。移动期刊入口参考 [RSSHub 公开路由说明](https://github.com/DIYgod/RSSHub/blob/a965ca054f39bee46397afca11ae9f1e0c35136b/lib/routes/chaoxing/qk.tsx)，未复用其实现或抓取文章。尚未接入期刊和报纸全文、跨库学术搜索或学校实时馆藏查询。

本轮在空账号目录实测匿名 Rust CLI，首页识别 22 个分类和 16 条推荐，按书名查《老子》返回 14 条、首页 10 条、第二页 4 条。另核对按出版日期排序、分类和零命中。抽查一本详情，公开页标注 447 页、试读 17 页，阅读入口通过核对。讲坛五个公开栏目分别返回 7、24、8、5、3 条，复核每日讲座首项得到官方标题、时长与关键词。上述数量随站点变化。另以公开页面样本离线核对分页、分类、书名检索、无结果推荐区和阅读器标记。未连接真实个人账号，未验证实际书页、视频播放、校馆借阅服务和真机浏览器跳转。

```sh
cargo test --locked --offline -p axxt-core library::tests
cargo build --locked --offline -p axxt
node scripts/test-library-ui.cjs
```

界面测试需环境已有 Playwright Core 和 Chrome。脚本只启动本地演示，拦截外部请求，覆盖桌面、窄屏和只读模式。阅读入口的链接、嵌入限制和错误地址另用不会发起导航的模拟数据检查。
