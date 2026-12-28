# rh-mock

在本机模拟 RunningHub 的账户、AI 应用、模型、工作流、上传、任务查询和结果下载。示例使用测试密钥和独立的 `.rh/mock.sqlite3`，可直接在仓库根目录执行。

## 自动化测试

```bash
cargo test --workspace --locked --test rh_mock
```

测试自动启动本地服务，使用随机端口、临时配置和独立数据库。独立 `rh` 和 `dance-replacement rh` 共用[命令用例](tests/commands/mod.rs)，覆盖 RunningHub 命令、各级帮助、并发限制和失败记录。另有 `replace`、`fetch`、`douyin` 无效链接校验，以及 `rh-mock` 的启动选项测试。

使用默认的调试构建运行上述测试。`cargo test --workspace --locked` 还会运行底层接口测试和工作区其他测试。

## 终端一 · 启动服务

```bash
cargo run -p rh-mock
```

服务默认监听 `127.0.0.1:8788`。用 `cargo run -p rh-mock -- --port 0` 可以自动选择空闲端口。按 Ctrl+C 停止服务，内存中的任务随之清空。

## 终端二 · 跑通人物替换

从根目录的 `.dance-replacement.toml.example` 复制配置到 `.dance-replacement.toml`，填入下列配置。仅调试构建会读取 `test_api_origin` 和 `test_poll_delay_ms`，发布版始终连接正式服务。端口设为 `0` 时，用服务启动后打印的地址替换示例端口。

```toml
api_key = "local-test-key"
database_path = ".rh/mock.sqlite3"
test_api_origin = "http://127.0.0.1:8788"
test_poll_delay_ms = "0"
```

```bash
cargo run -- rh --json check
```

确认响应中有 `"api_type":"MOCK"`，再导入应用、上传样本并下载结果。`replace` 要求输出路径空闲，重复运行时请换一个文件名。

```bash
APP_ID=2079168949203304450
cargo run -- rh app list
cargo run -- rh registry import "$APP_ID"
cargo run -- replace "$APP_ID" crates/rh-mock/fixtures/sample.mp4 crates/rh-mock/fixtures/sample.png .rh/mock-result.mp4
cargo run -- rh registry history "$APP_ID"
```

也可以用独立的 `rh` 入口生成测试图片，或提交异步任务。

```bash
cargo run -p rh -- image --model 1 -p 'test'
cargo run -- rh app run "$APP_ID" --async
# 将下方 ID 替换为提交结果中的 task_id
cargo run -- rh task status '任务ID'
cargo run -- rh task fetch '任务ID'
```

## 模拟行为

- 每个任务首次查询返回 `RUNNING`，后续查询返回 `SUCCESS`。工作流输出接口对应状态码为 `804` 和 `0`。
- 用 `cargo run -p rh-mock -- --fail` 启动服务后，新任务第二次查询会返回 `FAILED`，工作流错误码为 `805`。
- 应用详情使用固定的 `275:video`、`39:image` 和 `52:prompt` 节点。服务读取上传内容后丢弃，下载返回固定测试样本。标准模型按内置目录返回 PNG、MP4 或文本，音频和 3D 端点返回 HTTP 501。
- 自动化测试可绑定 `127.0.0.1:0`，用 `rh_mock::serve(listener, fail)` 启动独立实例。参见 [集成测试](tests/server.rs)。

结束联调后关闭专用终端，并移除本地测试配置，避免后续误用模拟密钥和数据库。
