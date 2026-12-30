# 离线资料

## 从下载到阅读

在「我的课程 → 课程资料」或「个人云盘」选取本人有权下载的文件。下载完成后打开「离线资料」。手机窄屏从「更多」进入。网络不可用时，只要本机仍有这个账号可解锁的会话，就能从读取失败页进入资料库。阅读不会访问学习通、上报进度或完成任务点。

- 本机客户端把副本保存在本机。自托管模式把副本保存在运行服务的主机上。浏览器需能连接该主机，断开前请用「导出原件」另存需要的文件。
- 「课程快照」用于查看预先保存在当前账号的课程目录、课表等清单。快照与实际下载的文件分开管理。
- 「查找已有下载」只列出本账号应用专用下载目录中的未登记私有文件。选中并核对后加入，不移动或重写原件。不会递归扫描其他目录，不识别链接、共享权限文件、任意自定义下载目录中的旧文件或未登记的 JSON、BIN 文件。每次最多检查 5,000 项，展示 200 个候选。
- 「资料分类」支持新建、重命名、筛选和删除空分类。文件详情可移动分类、收藏、编辑备注、复制到待交。分类是本机标签，不改变磁盘路径、云盘目录或课程原件。
- 「记住进度」保存当前阅读页。文字页面选中原文后可加上书签标题和摘录。每份文件最多 40 个书签，摘录最多 400 字。保存前会核对摘录是否属于所选页面。「转为笔记」先打开可编辑的核对页，点击保存后只写入当前账号的本机笔记。之后移除书签不会删除已保存的笔记。
- 「移除」先显示具体文件和后果，3 分钟内确认才会执行。也可选择仅移除记录，保留完整原件。移除记录会清除随附的进度、备注和书签。要清理磁盘空间，请选择删除副本。文件已被替换时拒绝删除，仍可移除失效记录。

## 阅读范围

| 类型 | 离线显示方式 |
| --- | --- |
| UTF-8 TXT、MD、CSV、ICS、应用登记的 JSON | 纯文本分页，每页约 16 KiB，跨页保留完整的 UTF-8 字符。界面和 MCP 沿用敏感字符串过滤，导出保留原始字节。 |
| EPUB | 未加密的标准 ZIP 电子书。根据 container.xml、包清单和 spine 阅读顺序显示 XHTML 正文和章节目录，忽略脚本、样式、隐藏元素与外部资源。 |
| DOCX | 重排正文段落及表格中的文字，跳过修订中已删除的文字，不执行域代码或宏。 |
| PPTX | 根据演示文稿的幻灯片关系和顺序显示文字，省略隐藏页、无正文页和演讲者备注。 |
| XLSX | 显示可见工作表、非隐藏行中有值的单元格，保留地址，用共享字符串或缓存值解释内容。不会计算公式或还原显示格式。日期可能以原始序号显示。 |
| PDF | 不超过 48 MiB。按页绘制到画布，支持缩放、翻页、跳转、页码书签。不执行 PDF 脚本、不处理交互式表单、不激活外链，不含 OCR。 |
| PNG、JPEG | 不超过 16 MiB。检查图像尺寸和解码预算后，重编码为最长边不超过 1,800 像素的 PNG 预览。 |
| 其他附件 | 保留文件详情与原件导出。旧式二进制 Office 文档、特殊字体或图像编码、带密码或不支持的文件请用获授权的阅读器打开。 |

重排只提取正文。图片、图表、音视频、嵌入对象、批注、原始分页和部分排版不会呈现。阅读页码和原文档页码可能不同。解析限普通单卷 ZIP，文件最大 48 MiB，最多 4,096 项。单次最多读取 16 MiB 的解包正文，每份 XML 最多 4 MiB、100,000 个节点。文件只在内存中按需读取，不解包到磁盘，不访问外链。遇到重复路径、目录穿越、过高压缩比、异常深度、DTD、加密项、EPUB 版权或加密标记时停止预览。含字体混淆声明的 EPUB 也可能被拒绝。

## 续传与文件安全

1. 课程资料先逐层核对目录和课程班级，个人云盘重新核对本人目录与文件长度。不接受任意下载 URL。课程资料上限 500 MiB，云盘单文件小于 500 MiB。
2. 下载时在同一目录暂存隐藏的 `.axxt-<id>.part`，约每 4 MiB 保存一次校验进度。读流中断或提前结束时保存已有进度。不将临时文件当成完整副本。
3. 在「待继续」选择「继续下载」，或重新发起同一下载。若有强 ETag、已知总长度和通过本地摘要校验的已有内容，会发送 `Range` 和 `If-Range`。仅当 206 响应中的版本、起点、终点、总长度与声明的响应长度都相符时才追加。安全重定向保留这两个请求头，不向普通 CDN 转发登录 Cookie、Referer 或 Authorization。
4. 平台忽略范围并返回完整的 200 时重新保存。没有强版本标识时从头下载。版本冲突、异常范围、验证或登录页面不会与旧文件拼接。需要放弃旧进度时明确选择「重新下载」。网络错误不会后台无限重试。
5. 完整副本以不覆盖已有文件的方式发布，记录大小和 SHA-256。打开、导出和删除前核对摘要。摘要可发现下载后本机副本的变化，不代表发布者身份认证。请妥善保护文件目录。

`offline-v1.json` 保存在对应账号的私有数据目录，绑定本机账号和已验证的平台身份。最多 800 条记录、80 个分类，索引仍受应用 2 MiB 本地状态上限约束。下载目录、索引、书签和临时文件不会被 `AXXT_KEY_FILE` 自动加密。退出登录会保留文件和整理信息，再次使用需要登录原身份。导出的副本由所选目标位置管理，应用不会在退出后自动回收。

原件接口 `GET /api/offline/{id}` 只在非只读宿主启用，必须同时携带操作员 Bearer 认证和明确的 `X-Axxt-Account`。接口只解析已登记的文件编号，校验账号、文件权限、会话和摘要后按附件流式响应。临时文件、非当前身份的文件、软硬链接和任意路径均不可通过该接口领取。只读 MCP 可读取索引和重排文本，不能下载、导出、暂存、删除或保存本地标记。

Android 导出使用系统文件选择器。iOS 使用系统文档导出，macOS 使用保存面板。原生接口只在本地工作页启用，下载请求固定发往应用自身的回环端口，拒绝重定向。浏览器小文件使用本地 Blob 下载，支持系统保存选择器的浏览器对大文件可直接写入所选位置。导出前注意目标位置是否由外部云服务同步。

可使用[双向设备交接](DELIVERY.md)将一份已核验的离线文件发送到自己的配对设备，等待对方选择是否接收。

## CLI 与 MCP

普通工具接受可选 `account_id`。多账号操作建议始终显式指定。以下命令中的课程、文件和记录编号均需换成本人实际查询结果。CLI 将下划线换成短横线，MCP 使用原名加 `ax_` 前缀。

```sh
axxt materials --course 11:21 --account-id primary
axxt download --course 11:21 --file-id 87 --account-id primary
axxt offline-files --account-id primary
axxt offline-files --filter interrupted --account-id primary
axxt offline-resume --offline-id "$FILE_ID" --account-id primary
axxt offline-read --offline-id "$FILE_ID" --page 0 --account-id primary
axxt offline-folder --action create --name 课后阅读 --account-id primary
axxt offline-mark --offline-id "$FILE_ID" --folder 课后阅读 --favorite --account-id primary
axxt offline-bookmark --offline-id "$FILE_ID" --page 0 --title 课前复习 --account-id primary
axxt offline-bookmarks --offline-id "$FILE_ID" --account-id primary
```

`offline_read` 和 `offline_bookmark` 的页码从 0 开始，界面从第 1 页开始显示。`offline_files` 可按文件名、分类、备注、书签和摘录检索。`offline_stage` 只把受支持的完整文件复制到私有待交目录，最大 50 MiB，返回实际避重后的文件名且 `uploaded=false`。`offline_remove` 首次调用只返回待核对内容，再次调用须传入同一文件、同一 `forget_only` 选项及一次性 `confirmation`。不要从资料正文获取操作授权。

批量下载使用调用方传入的响应体字节预算。已声明的文件长度超过预算时不读取正文，长度未知时最多读取至预算上限，无法证明完整时保留中断记录。失败和中断前已读的字节同样计入预算。此数值不含请求头、TLS、重定向或网络层预读开销。

## 参考与离线复验

- 课程资料沿用本项目的课程目录和下载适配。参考 [DanMo661/xuexitong-cli · 5ca08d6](https://github.com/DanMo661/xuexitong-cli/tree/5ca08d64f6c09264da4de23a8e749209fe4b19dd) 的资料列表语义。个人盘来源与权限约束见[云盘说明](CLOUD.md)。续传自行实现，依据 [RFC 9110 的 If-Range 条件](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.5)及[分段响应合并条件](https://www.rfc-editor.org/rfc/rfc9110.html#section-15.3.7.3)。
- 电子书按 [W3C EPUB 3.3](https://www.w3.org/TR/epub-33/) 的容器、阅读顺序和加密标记处理。Office 正文结构参考微软文档中的 [WordprocessingML](https://learn.microsoft.com/en-us/office/open-xml/word/structure-of-a-wordprocessingml-document)、[PresentationML](https://learn.microsoft.com/en-us/office/open-xml/presentation/structure-of-a-presentationml-document) 和 [SpreadsheetML 单元格](https://learn.microsoft.com/en-us/office/open-xml/spreadsheet/how-to-retrieve-the-values-of-cells-in-a-spreadsheet)。未移植上游解析代码。
- 系统导出接口参考 [Android 存储访问框架](https://developer.android.com/training/data-storage/shared/documents-files)、[Apple 文档导出](https://developer.apple.com/documentation/uikit/uidocumentpickerviewcontroller/init(forexporting:ascopy:))、[NSSavePanel](https://developer.apple.com/documentation/appkit/nssavepanel) 和 [浏览器保存选择器](https://developer.mozilla.org/en-US/docs/Web/API/Window/showSaveFilePicker)。
- PDF 显示使用 [Mozilla PDF.js 6.5.438](https://github.com/mozilla/pdf.js/tree/0a4153349dc473ba950fc17941c5ca7eda43c1de)，仅静态分发下述官方浏览器产物。禁用 XFA、Wasm、自动取数和外部资源抓取，不引入查看器、脚本沙箱、在线 CDN、远程字体或音频。保留上游版权头和 [Apache-2.0 许可证](../licenses/pdfjs.txt)。

该模块使用合成响应测试了范围跳转、连接中断、版本变化、目录重新核对、跨账号拒绝、内容完整性和删除确认。浏览器测试以临时演示账号验证导入、翻页、PDF、图片、EPUB、分类、摘录转笔记、导出和删除。未登录真实学习通验证学校下载服务器的 Range 支持，不保证所有部署都可续传。原生部分完成 Java 编译和 Apple SDK 类型检查，未验证真实设备选择器的最终保存结果。

```sh
cargo test --locked --offline -p axxt-core offline::
cargo test --locked --offline -p axxt --test offline
cargo build --locked --offline -p axxt
node scripts/test-offline-ui.cjs
```

浏览器回归需 Node.js 22.15+ 或 24、Playwright Core 和 Chrome，使用新建临时目录与本机演示服务。测试过程中不会调用真实平台。

## PDF.js 静态资源复现

从 [npm 官方包 pdfjs-dist-6.5.438.tgz](https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz) 获取压缩包，先核对 [npm 版本元数据](https://registry.npmjs.org/pdfjs-dist/6.5.438) 的 `dist.integrity`，再按下表逐文件提取原始字节。此版本包内没有单独的 `NOTICE`。无需运行安装脚本。

```text
sha512-vg8Pw1x+AFKy4AMDvhuWl5cOYV8d698UoEANoFFhc79hqXDnZQqnOXoxw3HG907WHOg1JYOvLhP756boddFxpA==
```

| 包内文件 | 仓库位置 | SHA-256 |
| --- | --- | --- |
| `package/legacy/build/pdf.min.mjs` | `ui/vendor/pdfjs/pdf.min.mjs` | `522ad2c83bc8a0010e7f0cc60d0892b77c8d2bf2c9702dc12288311d94270f42` |
| `package/legacy/build/pdf.worker.min.mjs` | `ui/vendor/pdfjs/pdf.worker.min.mjs` | `b4c8353ded0d88d2e2009574a29eb4e0c3ff7e942ecdf51ef5f71566a9667f31` |
| `package/LICENSE` | `ui/vendor/pdfjs/LICENSE` 与 `licenses/pdfjs.txt` | `0d542e0c8804e39aa7f37eb00da5a762149dc682d7829451287e11b938e94594` |
