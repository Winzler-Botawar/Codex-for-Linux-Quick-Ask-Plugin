# Quick Ask 本地中转服务

这是 Quick Ask 的第一版本地服务端，提供 DeepSeek 适配层、SSE 流式回答、图片上下文、窗口心跳和关闭销毁逻辑。请求正文只保存在进程内存中，服务重启会丢失临时内容。

当前版本只用于本机联调，默认没有账户认证、余额扣费、支付和数据库持久化。不要把监听地址改成公网地址，也不要直接用于正式运营。

## 启动

```bash
cd server
cp .env.example .env
# 把 DEEPSEEK_MOCK 改为 false，并填入 DEEPSEEK_API_KEY 后使用真实模型
cargo run
```

默认监听 `http://127.0.0.1:8787`。

完成 release 构建后，可以安装为当前用户的 systemd 服务。服务只监听本机地址，适合桌面联调。

```bash
cd ..
bash scripts/build.sh
bash scripts/install-server-service.sh
systemctl --user status quick-ask-server.service
```

修改 `.env` 后执行以下命令重启服务，让新配置生效。

```bash
systemctl --user restart quick-ask-server.service
```

没有 API 密钥时，`DEEPSEEK_MOCK=true` 会返回本地模拟流，便于先联调客户端。正式环境应设置 `DEEPSEEK_MOCK=false`，让缺少密钥时直接返回模型不可用。

## 核心接口

- `POST /v1/quick-ask` 创建请求
- `GET /v1/quick-ask/{request_id}/events` 通过 SSE 接收流式回答
- `POST /v1/quick-ask/{request_id}/heartbeat` 保活
- `POST /v1/quick-ask/{request_id}/cancel` 取消生成但保留窗口内容
- `DELETE /v1/quick-ask/{request_id}` 关闭窗口并销毁正文、图片和回答
- `GET /v1/quick-ask/{request_id}` 查询状态
- `GET /v1/capabilities` 查看默认限制

窗口关闭和 24 小时 TTL 到期都会清除请求正文、图片、回答以及临时事件。服务只保留当前进程中的状态，重启后未完成请求无法恢复。

SSE 在发送 `completed`、`failed`、`cancelled` 或 `expired` 事件后会主动结束连接。客户端断线后可以带 `Last-Event-ID` 重新连接，并从临时事件缓存继续接收未读事件。

DeepSeek 以 OpenAI 兼容格式返回用量时，服务会记录 `prompt_tokens`、`completion_tokens` 和可选的图片 token。当前本地版本只记录 token，`billed_amount` 仍为 `0`，余额冻结和实际结算会在远程账户服务阶段接入。

## 稳定错误码

服务端返回的错误体统一放在 `error` 字段中，包含 `code`、`message`、`retryable` 和 `action`。

| code | 含义 | 建议动作 |
| --- | --- | --- |
| `invalid_request` | 请求内容为空或格式错误 | `none` |
| `image_format_unsupported` | 图片格式不受支持 | `none` |
| `image_too_large` | 图片超过当前上限 | `retry` |
| `provider_auth_failed` | DeepSeek 密钥缺失、无效或无权限 | `configure` |
| `provider_timeout` | DeepSeek 请求超时 | `retry` |
| `provider_rate_limited` | DeepSeek 限流 | `retry` |
| `model_unavailable` | 模型不存在或不可用 | `choose_model` |
| `provider_rejected` | 供应商拒绝请求 | `check_request` |
| `provider_unavailable` | 供应商暂时不可用 | `retry` |
| `provider_stream_error` | 流式连接中断 | `retry` |

供应商响应正文不会直接回传给客户端，避免把上游内部信息写入用户界面或日志。设置 `CORS_ALLOW_ORIGIN` 后，服务只允许指定的浏览器来源。此服务仍是本机联调版本，公网部署前需要加入认证、请求归属校验、Redis、数据库、限流和计费。
