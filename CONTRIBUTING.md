# 开发与验证

使用 Python 3.11 或更新版本。请在独立虚拟环境中工作，默认测试不需要学习通账号。

```bash
python3 -m venv .dev
source .dev/bin/activate
python -m pip install -e ".[dev,browser]"
python -m pytest -q -m "not browser"
python -m ruff check src tests tools
python -m ruff format --check src tests tools
python -m mypy
python tools/reference.py --check
python -m build
```

有 Chrome 或 Edge 时可以运行 `python -m pytest -q`，也可先安装 `python -m playwright install chromium`。浏览器用例只使用临时上下文和本地虚构网页，请求由测试代码拦截。测试禁止 Python 客户端进行真实网络连接。

## 扩展接口

- 在对应业务模块中用 `@command` 声明操作，参数写明类型和默认值。需要有效登录时第一个参数为 `client`。新增模块还需加入 `registry.load_commands`。
- 新的远端写入必须明确标记为预览或确认。预览绑定稳定编号，复核页面和文件后只能执行一次。网络异常时保留不确定状态，不能根据 HTTP 成功或本地任务结束就宣布完成。
- 请为缺失字段、重名、状态变化、过期、部分失败、网络中断和重复请求添加测试。测试材料必须使用虚构值。禁止提交账号配置、二维码或来自真实课程的 HTML。
- 修改参数后运行 `python tools/reference.py` 更新命令表。引入上游代码前先检查许可和来源，将版本、改动与许可文本记录在 THIRD_PARTY.md。
- 仓库以 MIT 发布原创代码，请只贡献有权提交的内容。
