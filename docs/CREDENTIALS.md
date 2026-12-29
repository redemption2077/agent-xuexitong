# 本机登录会话加密

默认安装继续读取原目录中的私有 JSON 会话。Unix 上数据目录应为 `0700`，文件应为 `0600`。不设置 `AXXT_KEY_FILE` 就不需要迁移。本文的转换操作只在本机运行，不访问学习通，也不会改变平台登录状态。

## 保护哪些数据

| 文件 | 启用加密后 |
|---|---|
| `rust-session.json` | 保护 Cookie、个人资料、登录代次和客户端标识 |
| `rust-qr-session.json` | 保护扫码挑战、确认状态及扫码期间取得的 Cookie |
| `login-qr.png` 或 `login-qr.jpg` | 为便于本机查看，图像仍是短时私有文件。客户端读取新二维码时会对照会话内的摘要。请勿转发、上传或在公共设备上展示 |
| 其他文件 | 账号别名与绑定摘要、操作记录、设备配对、服务管理密钥、下载和待交文件仍沿用原有保护措施 |

每次写入在内存中使用 `ring` 的 AES-256-GCM 和新的 96 位随机 nonce。账号编号、文件用途和格式版本都参与认证。把一个账号的密文复制到另一个账号，或把扫码文件替换为登录文件，都会导致校验失败。转换只替换所选账号的会话文件，保留原路径和登录代次。

同一实例的所有账号共用操作员指定的密钥。不同实例请分别生成密钥。请将密钥与数据卷分开保管并分别备份。具备同一用户权限且能读取密钥的程序仍能访问会话。加密不能发现同一账号的旧密文被整体恢复，也无法清除历史备份、快照或查看器缓存。关于其余数据请参阅[安全说明](../SECURITY.md)。

## 准备密钥

密钥文件应恰好包含 **32 字节随机二进制数据**，不使用口令、十六进制文本、Base64 或换行。使用绝对路径，放在源码、数据目录和下载目录之外。不要复用服务的 `access-key`。

在 macOS 或 Linux 上，用本机命令生成一次密钥。已有密钥时请直接配置原文件。下例中的 `&&` 确保只有创建成功后才会启用新路径。

```sh
axxt credentials init-key --output "$HOME/.config/axxt-secrets/session.key" &&
    export AXXT_KEY_FILE="$HOME/.config/axxt-secrets/session.key"
```

`init-key` 只生成一份独立密钥，不登录、不转换会话、不切换账号，也不接受 `--account-id`。它会用 `0700` 新建缺失的目录。已有的直接上级目录须归当前用户所有且权限为 `0700`。路径不能经过符号链接，也不能位于代码仓库、数据目录或下载目录。文件以 `0600` 创建。命令只报告是否创建成功，不返回密钥、文件路径或账号信息。若目标已存在，会停止并保留原文件。

环境变量只保存路径。不要把密钥本身写入环境、命令行、聊天、MCP 参数或仓库。自行提供的 Unix 密钥文件须归当前用户所有、无其他硬链接、无组或其他用户权限，建议 `0400` 或 `0600`。不接受符号链接。其他平台若不能验证私有目录，`init-key` 会停止，需自行准备受系统访问控制保护的文件。

## 启用与检查

CLI、桌面服务、自托管服务和 stdio MCP 都从启动环境取得密钥路径。请为访问同一数据目录的各进程配置相同的路径并重新启动。离线演示和使用内置私有目录的原生移动客户端不会自动加载桌面密钥。

**首次登录**时先运行 `axxt credentials status --account-id primary`。若 `mode` 为 `aes_256_gcm` 且 `session` 和 `qr` 均为 `absent`，即可按原流程登录，新会话会直接加密。

**已有会话**时，先按旧配置完成扫码或等二维码过期后执行对应账号的 `axxt status`。关闭仍在使用这些会话的客户端和服务。只设置环境变量不会自动改写任何会话。为每个已有登录的账号显式执行一次转换。

```sh
axxt credentials encrypt --account-id primary
axxt credentials status --account-id primary
```

其他账号请用 `axxt accounts` 中对应的本机编号替换 `primary`，详见[多账号与切换](ACCOUNTS.md)。省略 `--account-id` 时使用当前默认账号。转换不会切换默认账号。重复执行相同转换时，`changed` 为 `false`。

`credentials status` 只显示保存方式，不输出用户身份、密钥或路径。成功时 `mode` 为当前写入方式，`session` 和 `qr` 分别为已验证的本地存储格式，取值为 `aes_256_gcm`、`private_file` 或 `absent`。例如，以下结果表示登录会话已加密且没有待处理的扫码。

```json
{"ok":true,"data":{"mode":"aes_256_gcm","session":"aes_256_gcm","qr":"absent"}}
```

普通 `axxt status` 仍包含账号摘要，并在 `credentials` 中提供相同的保护信息。这里只检查本地文件，平台会话是否仍有效需另行核实。

## 恢复私有明文格式

先停止使用会话的服务，确认没有扫码进行中。保留原密钥配置，对每个已加密的账号运行 `decrypt`。确认全部成功后再移除密钥路径配置并重启各进程。

```sh
axxt credentials decrypt --account-id primary
# 其他已加密账号也应先逐一转换
unset AXXT_KEY_FILE
axxt credentials status --account-id primary
```

此时 `session` 应为 `private_file`。解密会把明文会话重新写入私有目录。保留原密钥，直到确认不再需要恢复任何加密备份。

## Docker secrets

在原项目目录中创建单独的 Compose 覆盖文件，例如 `compose.credentials.yaml`。将宿主机变量 `AXXT_SECRET_PATH` 指向密钥文件，容器只接收挂载路径。沿用原项目名和数据卷。

```yaml
services:
  axxt:
    environment:
      AXXT_KEY_FILE: /run/secrets/axxt_session
    secrets:
      - source: axxt_session
        target: axxt_session
        uid: "10001"
        gid: "10001"
        mode: 0400
secrets:
  axxt_session:
    file: ${AXXT_SECRET_PATH:?请设置宿主机密钥文件的绝对路径}
```

使用已构建的镜像，先在原实例停用期间检查实际挂载效果。已有会话需要逐账号执行上面的转换，可在同一个 `run` 命令中将 `status` 换为 `encrypt`。

```sh
export AXXT_SECRET_PATH="$AXXT_KEY_FILE"
docker compose -f compose.yaml -f compose.credentials.yaml run --rm --no-deps axxt credentials status --account-id primary
```

检查通过后，正常启动时也要同时指定这两个 Compose 文件。容器默认以 UID `10001` 运行。请确认挂载后的文件实际归容器用户所有，且仅此用户可读。有些文件挂载会保留宿主机权限。若挂载后变成其他属主或 `0444`，请调整密钥部署方式，避免放宽读取权限。详见[自托管说明](HOSTING.md)。

## 无法读取时

| 错误码 | 处理 |
|---|---|
| `UNSAFE_KEY_PATH` | 使用本人独占的私有目录，请检查绝对路径、上级目录权限与链接 |
| `CREDENTIAL_KEY_EXISTS` | 目标已存在。请保留原文件，确认是否应使用原密钥 |
| `KEY_DIRECTORY_SYNC_FAILED` | 文件已创建，但目录未能确认写入。请保留该文件，核查磁盘状态后再启用 |
| `CREDENTIAL_KEY_REQUIRED` | 恢复原密钥文件路径。新生成的密钥无法打开旧会话 |
| `INVALID_CREDENTIAL_KEY` | 核对绝对路径、文件位置、属主、权限和 32 字节长度 |
| `CREDENTIAL_MIGRATION_REQUIRED` | 已设置密钥但文件仍是明文。确认来源后显式迁移，或恢复原来的无密钥配置 |
| `CREDENTIAL_UNLOCK_FAILED` | 核对原密钥、账号编号和备份。不要覆盖现有文件 |
| `CREDENTIAL_QR_PENDING` | 使用原配置完成扫码，或等过期后按原配置执行该账号的 `axxt status` |
| `QR_IMAGE_CHANGED` | 图像与扫码会话不符，请停止扫码并重新申请 |
| `BUSY` | 该账号正在处理其他请求，待完成后再转换 |

若原密钥和备份均已遗失，无法恢复加密会话。保留原数据目录，在新的私有目录中重新登录。不要把原密钥或会话文件发给维护者。
