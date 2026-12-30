# 桌面、手机和配对

## 桌面端

- 调用 `axxt ui` 会在随机回环端口运行界面，并打开本机浏览器。`axxt ui --demo` 使用虚构数据。`--print-url` 只用于在本人终端查看临时地址，链接包含临时凭据。
- Apple Silicon 可使用 `scripts/build-macos.sh` 构建独立 App。需要 macOS、Xcode 和 Rust。产物在 `dist/macos`，包含 Rust 可执行文件。默认仅作本机签名，未作 Developer ID 公证。
- 桌面独立学习窗口和消息使用 Chrome、Chromium 或 Edge。应用使用临时用户资料与私有管道，不接入日常浏览器。非默认安装位置可用 `AXXT_CHROME` 指定本机可执行文件绝对路径。

## 手机上如何使用

**独立客户端** 在手机上运行 Rust 核心，使用应用私有目录，可直接查看课程和处理任务。只有一部手机时，可点「网页登录」在独立的官方页面自行登录，也可从电脑主机进入扫码流程，再将手机用作辅助设备。配对不会将登录状态同步给手机。

**辅助设备** 只展示与主机的连接和待处理请求，手机不需要登录学习通。未登录时点击「作为辅助设备」，已登录时从「设备协作」切换。随时可切回独立界面。

### 移动端验证范围

本轮验证了 iOS ARM64 模拟器和 Android ARM64 模拟器上的安装、冷启动和空白登录页。Android 使用 16 KiB 内存页，软件渲染时出现过画面重叠，宿主 GPU 渲染时显示正常。移动端未导入个人会话，学校登录、考试页面和真机权限仍需单独验证。详见[工程复核](qa/TESTING.md#交付检查)。

### 独立考试窗口

确认进入考试后，手机单独打开官方网页。上方按钮可在试卷和客户端间切换。在官方页面完成必要的个人确认。返回客户端后重新读取即可核对当前题目。关闭客户端或系统终止后台进程可能影响作答，考试倒计时可能仍会继续。手机辅助模式可以接收文件、照片和定位请求，考试由独立客户端处理。课程、考试、分组等官方窗口互斥。关闭前请核对当前的学习或作答状态。双向收发文件见[设备交接](DELIVERY.md)。

### 位置和常用地点

在「课堂 → 常用地点」输入坐标、使用本机定位或在地图上选点。地点单独保存在当前账号下。同一台主机上其他账号需要分别添加。网页使用系统支持的前台定位，通常要求 HTTPS 或回环地址。Mac 与 iOS 在首次主动定位时可能请求系统权限。Android 只申请使用中的粗略或精确位置，不申请后台定位。

用 `ax_request_location` 指定课堂和活动。不传设备编号时，在当前账号的「设备协作」页响应请求。要让已配对手机提供位置，再传入 `device_id`。本人核对后，手机回传一次位置，主机可以在 90 秒内用这个请求编号预览并确认签到。查看[课堂操作说明](CLASSROOM.md)了解手动坐标、常用地点和额外现场要求。

### 局域网步骤

1. 先切换到要配对的账号，在电脑上打开「设备协作 → 添加设备」，核对当前 Wi-Fi 对应的私有 IPv4 地址和端口。若 VPN 影响自动识别，可以手动填写。默认使用 6177。
2. 生成一次性配对码。另一个设备选择「扫描或粘贴配对码」，拍照、选取二维码图片或粘贴链接。核对主机地址后确认。不要把配对码发给其他人。
3. 在主机选择设备和所需文件，也可由 Agent 调用 `ax_devices`、`ax_request_file`。在手机上点「刷新请求」，核对用途，选择并确认一份文件或照片。
4. 主机通过 `ax_transfer_status` 查看状态。`received` 表示文件已进入主机的待交目录。用 `ax_inbox` 找到文件名。文件回传本身不会提交作业。
5. 主机可撤销设备或未使用的配对码。手机可解除连接。若主机离线，在主机端也要撤销对应设备。

服务重启后，希望保持原先的局域网地址可用，可显式指定同一地址启动。

```sh
axxt serve --lan 192.168.1.20:6177
```

请换成本机实际地址。主机只在开启局域网协作后监听对应接口。局域网采用 HTTPS，配对码携带该主机证书。证书或地址改变后请重新配对。配对绑定生成时的主机账号。旧配对对应主账号，连接其他账号时请更新两端。配对码有效 3 分钟，每份文件请求有效 15 分钟。手机需要在前台刷新。校园网络隔离、系统休眠和局域网授权都可能影响连接。

公网服务器请参考[自托管说明](HOSTING.md)，使用受信任的 HTTPS 地址。自托管控制密钥不能作为配对码使用。

## 构建移动端

构建脚本只负责产物，不会安装到设备或更改开发者账号。三个客户端的打包脚本都调用 `scripts/build-release-rust.sh`，把 Rust 诊断字符串中的本机源码路径替换为构建路径。可用 `scripts/test-release-paths.sh` 离线核对。默认输出到 `dist/`。可用 `AXXT_OUT` 指定其他绝对目录。

### Android ARM64

需要 Rust、JDK 17 或更新版本、Android SDK、NDK、zip。脚本走 SDK 命令行打包，默认使用 Build Tools 36.0.0 和 android-37.0 平台。可通过 `ANDROID_BUILD_TOOLS` 和 `ANDROID_PLATFORM` 覆盖。

```sh
rustup target add aarch64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/30.0.16248370"
export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
scripts/build-android.sh
```

测试包支持 ARM64，最低 API 26。默认在输出目录生成本地测试签名，禁止用测试密钥做正式发行。已有测试包升级时需保留同一签名。不要共享密钥文件。

### iOS

在安装 Xcode 的 Apple Silicon Mac 上构建。

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
scripts/build-ios.sh simulator
scripts/build-ios.sh device
```

模拟器版为 ARM64 Simulator 应用。真机产物是未签名的 IPA，需使用自己的 Apple 开发者签名和匹配的描述文件。未签名 IPA 不能直接在普通 iPhone 上安装。最低系统为 iOS 16。
