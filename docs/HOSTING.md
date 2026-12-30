# 自托管与远程 MCP

每个实例面向一位操作员，允许添加多个本人获授权的学习通账号。持有管理密钥即可操作该实例内所有账号。为不同用户分别部署实例、数据卷与访问密钥。即使主机持续在线，任务策略、循环执行和提醒仍由用户自己的 Agent 提供。

## Docker Compose

在仓库根目录执行下面的命令。首次构建从 Rust 官方镜像编译程序，运行镜像不包含编译工具或浏览器。

```sh
docker compose up --build -d --wait
docker compose ps
docker compose exec axxt axxt health
docker compose exec axxt axxt access-key
```

最后一个命令显示本实例的完整管理密钥。只在本人终端查看，不要贴进聊天或仓库。访问 [本机界面](http://127.0.0.1:6176)，输入密钥，在界面中获取二维码并自行扫码。容器内 CLI 的扫码图片路径属于容器，使用界面可直接显示图片。

如果手上是打包好的 Linux 静态版，按主机架构选择 `aarch64` 或 `x86_64`，将包解压到独立目录，在解压目录中执行相同命令。这个目录使用随包的静态二进制和 `FROM scratch`，无需联网拉取基础镜像。可以用 `./rootfs/usr/local/bin/axxt --version` 核对版本。

Compose 将 6176 端口只映射到宿主机回环地址，容器使用 UID 10001、只读根文件系统和单独数据卷。`docker compose down` 保留数据卷。不要使用 `down -v`，除非确实需要删除此实例的持久数据。

## 直接运行二进制

```sh
axxt serve
```

另开一个终端运行 `axxt access-key` 取得同一个用户目录下的密钥。仅供查询时改为 `axxt serve --read-only`。通过 `axxt health` 检查默认的本机 6176 服务。使用自定义端口时，在相应端口访问 `/health`。

## 从个人电脑访问 VPS

仅需自己在电脑操作时，可以使用 SSH 转发，不用开放公网端口。

```sh
ssh -N -L 6176:127.0.0.1:6176 user@server
```

Agent 的 Streamable HTTP MCP 地址为 `http://127.0.0.1:6176/mcp`。将密钥放在客户端支持的秘密存储中，以 `Authorization: Bearer <key>` 传递。不要把密钥放在请求地址、网页脚本或提交到仓库的配置里。

## 使用 HTTPS 域名

远端手机协作需要手机能够访问主机。为部署主机配置专门的 HTTPS 反向代理，保留浏览器发送的 Host、Origin 和 Authorization。禁止转发未加密的外网请求，禁止记录认证头、请求正文和二维码。用实际域名替换示例，地址只包含协议、域名及可选端口。

```sh
AXXT_PUBLIC_ORIGIN=https://xuexitong.example.org docker compose up --build -d
```

例如，已有 Caddy 服务时可以在独立站点转发到容器映射的本机端口。

```caddy
xuexitong.example.org {
    reverse_proxy 127.0.0.1:6176
}
```

用户界面在 `/`，MCP 在 `/mcp`，设备协作使用 `/link/`。代理需要允许上传最多 50 MiB 的文件。设置公开地址本身不会申请证书、配置域名或启动反向代理。没有自建 HTTPS 入口时，继续使用 SSH 转发或本机局域网配对。

## 运行数据

- 默认桌面目录为 `~/.config/agent-xuexitong-rs`，下载目录为 `~/Downloads/Agent-Xuexitong`。
- 容器内主账号对应 `/data/account` 和 `/data/downloads`。其他账号单独保存在 `/data/account/profiles/<id>`，各有 `downloads` 目录。取出主账号附件可使用 `docker compose cp axxt:/data/downloads/. ./downloads` 取出主动下载的文件。
- 自定义目录需分别指定 `AXXT_HOME` 和 `AXXT_DOWNLOADS`，使用当前用户独占的绝对路径。Unix 目录权限应为 0700，私有文件应为 0600。
- 控制密钥存储在私有目录的 `operator.json`。若需轮换，先停服务，在该实例的私有目录移除这一份密钥文件，然后重启。旧密钥随原服务停止而失效。学习通会话和手机配对需分别管理。

登录会话可用[独立密钥文件](CREDENTIALS.md)加密。该指南包含 Docker secrets 示例。启用时保管好数据卷之外的密钥，并对每个已有账号单独迁移。自托管主机需要位置输入时，可在浏览器使用本机定位或地图选点，也可[请求配对手机提供一次位置](DEVICES.md)。

无浏览器的服务环境可以使用课程、资料、作业、测验和课堂等结构化接口。独立课程窗口、真实网页考试和网页会话需要有可见图形界面的 Chromium 主机。考试也可以在具备原生考试窗口的手机端独立操作。标准无浏览器容器可查看考试和分组任务概要，真实开考与分组任务编辑需要桌面或移动端的独立官方页面。
