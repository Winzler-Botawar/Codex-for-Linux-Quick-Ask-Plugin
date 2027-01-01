# Quick Ask 本地中转服务

这是 Quick Ask 的第一版本地服务端，提供 DeepSeek 适配层、SSE 流式回答、图片上下文、窗口心跳和关闭销毁逻辑。请求正文只保存在进程内存中，服务重启会丢失临时内容。

当前版本已经提供邮箱加密码注册、登录、会话令牌、每账户 Relay API 密钥、预付余额和模型调用扣费。请求正文仍只保存在进程内存中，账户、会话、密钥、充值订单、余额流水和调用元数据保存在 SQLite。客户端和官网可以共用同一套账户与密钥接口。短信验证码不属于本服务的注册流程。

## 启动

```bash
cd server
cp .env.example .env
# 把 DEEPSEEK_MOCK 改为 false，并填入 DEEPSEEK_API_KEY 后使用真实模型
cargo run
```

默认监听 `http://127.0.0.1:8787`。

远程部署时必须使用绝对数据库路径并强制认证。

```dotenv
AUTH_REQUIRED=true
AUTH_DB_PATH=/var/lib/quick-ask/quick-ask-auth.db
EMAIL_CONFIRM_REQUIRED=true
PUBLIC_BASE_URL=https://api.quickask.app
SMTP_HOST=smtp.example.com
SMTP_PORT=587
SMTP_USERNAME=your-smtp-user
SMTP_PASSWORD=your-smtp-password
SMTP_FROM=Quick Ask <no-reply@example.com>
# 充值支付凭据只放在服务器环境变量中。未配置商户凭据时不会创建支付订单。
# WECHAT_PAY_APP_ID=...
# WECHAT_PAY_MCH_ID=...
# WECHAT_PAY_API_V3_KEY=...
# WECHAT_PAY_SERIAL_NO=...
# WECHAT_PAY_CERT_PATH=/etc/quick-ask/apiclient_cert.pem
# WECHAT_PAY_PRIVATE_KEY_PATH=/etc/quick-ask/apiclient_key.pem
# WECHAT_PAY_PLATFORM_SERIAL_NO=...
# WECHAT_PAY_PLATFORM_PUBLIC_KEY=...
# ALIPAY_APP_ID=...
# ALIPAY_PRIVATE_KEY=...
# ALIPAY_PUBLIC_KEY=...
# ALIPAY_ALIPAY_PUBLIC_KEY=...
# ALIPAY_APP_CERT_SN=...
# ALIPAY_ROOT_CERT_SN=...
```

注册或登录后，使用 `POST /v1/api-keys` 申请个人密钥。密钥只在创建响应中完整返回一次，后续只能查看前缀或撤销。桌面客户端的中转站配置使用账户会话自动连接，个人密钥管理保留在中转站网页。

客户端打开模型选择器时调用 `GET /v1/models` 同步服务器模型目录。返回值包含展示名称、说明、供应商、图片能力、上下文限制、币种、倍率和每百万 token 的输入输出价格。请求中的 `model` 只作为模型 ID，服务端会再次检查模型是否启用、图片能力和密钥权限，再路由到对应供应商适配器。当前目录默认提供一个 DeepSeek 模型，后续可以用 `MODEL_CATALOG_JSON` 增加模型定义。

官网使用同源 `/v1/` 接口并携带 `X-Quick-Ask-Web: 1`。登录或注册成功后，服务器只返回账户摘要，并用安全的 HttpOnly 会话 Cookie 保存登录凭证。刷新时 `GET /v1/auth/session` 查询原有会话，返回 200 和账户摘要或 204（未登录）。浏览器会话最长 30 天，刷新不会延长有效期。`POST /v1/auth/logout` 撤销会话并删除 Cookie。中转站密钥管理、用量和账户模型列表请求还须携带 `X-Quick-Ask-Account`，其值为当前账户 ID。部署时保留同源代理及 Origin 和 Sec-Fetch-Site 请求头。

官网首页使用 `website/index.html`，中转站首页使用 `website/relay.html`，分别部署到 `https://quickask.app/` 和 `https://api.quickask.app/`。两个站点的 `/v1/` 和 `/healthz` 均继续反向代理至 Relay。中转站页面通过 `credentials: "include"` 向官网请求会话摘要、密钥及用量，Cookie 仍限于官网主机。跨域请求必须保留 Origin、Sec-Fetch-Site、X-Quick-Ask-Web 和 X-Quick-Ask-Account 请求头。登录注册均在官网完成。

桌面端继续使用令牌接口，模型请求使用 `qak_live_` 密钥。服务器只保存密钥哈希，完整密钥只返回一次。

官网注册先调用 `POST /v1/auth/challenge`，提交 `{"channel":"email","address":"user@example.com","purpose":"register"}`。收到邮件后在原标签页填写 6 位验证码，连同 `challenge_id`、邮箱、密码一起提交到 `POST /v1/auth/register`，验证码通过后才创建账户并返回登录会话（201）。验证码保留前导零，10 分钟有效，60 秒可重发，重发成功后旧码失效，连续错误 5 次后须重新获取。验证状态只保存在服务进程内存，服务重启后需重新发送。单实例每分钟最多接受 10 次注册邮件发送请求。

为兼容旧版桌面客户端，开启 `EMAIL_CONFIRM_REQUIRED` 后，未传 `challenge_id` 和 `code` 的注册接口返回 `202`，服务端发送确认邮件。用户打开邮件中的 `/v1/auth/confirm` 链接后，再返回客户端登录。SMTP 密码只放在服务端环境变量中。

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
- `GET /v1/catalog` 公开列出已启用的模型名称、ID、图片能力和输入输出上限
- `GET /v1/usage` 用账户会话查看用量和日志，个人 API 密钥无权读取
- `GET /v1/models` 获取当前账户可用的模型目录
- `POST /v1/api-keys` 创建个人 Relay 密钥
- `GET /v1/api-keys` 查看个人密钥元数据
- `DELETE /v1/api-keys/{key_id}` 撤销个人密钥
- `GET /v1/balance` 查看账户 CNY 可用余额和冻结余额
- `POST /v1/billing/topups` 创建微信或支付宝充值订单，金额单位为分，必须携带 `Idempotency-Key`
- `GET /v1/billing/topups` 查看最近充值订单
- `GET /v1/billing/topups/{topup_id}` 查看充值订单状态
- `GET /v1/billing/topups/{topup_id}/checkout` 打开支付宝收银台或读取微信 Native 支付二维码信息
- `POST /v1/webhooks/payments/wechat` 和 `POST /v1/webhooks/payments/alipay` 接收经过验签的异步支付回调

窗口关闭和 24 小时 TTL 到期都会清除请求正文、图片、回答以及临时事件。服务只保留当前进程中的状态，重启后未完成请求无法恢复。

SSE 在发送 `completed`、`failed`、`cancelled` 或 `expired` 事件后会主动结束连接。客户端断线后可以带 `Last-Event-ID` 重新连接，并从临时事件缓存继续接收未读事件。

中转站按账户展示近 7 天或 30 天的调用趋势，日期按北京时间划分。调用结束后，服务将请求 ID、账户 ID、公开模型 ID、开始时间、耗时、状态以及输入和输出 Token 数写入 `relay_usage`。日志不保存密钥、问题、截图或回答。查询限定最近 30 天，每小时清理过期记录。升级前的请求没有历史记录。用量接口支持按模型、状态、起止时间过滤，每页 10 条，汇总覆盖全部匹配记录。

游乐场将用户输入的个人密钥用于单次请求，发送后清空密钥输入框。请求通过中转站同源接口发送，结束后主动清除临时会话。生产环境测试会产生上游调用。

DeepSeek 以 OpenAI 兼容格式返回用量时，服务会记录 `prompt_tokens`、`completion_tokens` 和可选的图片 token。已登录账户调用模型前会按模型目录中的最大输出额度冻结预估费用，成功后按上游实际 Token 结算并释放差额，失败、取消和超时会释放冻结金额。充值回调按支付平台事件编号幂等处理，重复回调不会重复入账。金额以模型目录的币种最小单位计价，例如 CNY 使用分。当前默认示例模型价格为 0，正式运营前应在 `MODEL_CATALOG_JSON` 中填写实际输入和输出价格。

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

供应商响应正文不会直接回传给客户端，避免把上游内部信息写入用户界面或日志。设置 `CORS_ALLOW_ORIGIN` 后，服务只允许指定的浏览器来源。公开运营前还需要评估限流、存储和计费。
