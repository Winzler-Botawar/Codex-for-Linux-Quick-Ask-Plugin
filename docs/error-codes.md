# Quick Ask 稳定错误码

## 响应格式

所有 HTTP 错误使用统一 JSON 结构。

```json
{
  "error": {
    "code": "insufficient_balance",
    "message": "账户余额不足，请先充值",
    "retryable": false,
    "action": "top_up",
    "request_id": "req_01J..."
  }
}
```

字段要求如下。

- `code` 是稳定的机器可读标识，不随语言变化
- `message` 是面向用户的当前语言提示
- `retryable` 表示客户端是否可以自动重试
- `action` 给出客户端下一步动作
- `request_id` 在请求已经创建后必须返回
- 服务端可以返回 `Retry-After` 指示下一次重试时间

客户端不得根据 `message` 判断错误类型。

## HTTP 状态约定

| HTTP 状态 | 使用范围 |
| --- | --- |
| 400 | 请求格式、参数和图片问题 |
| 401 | 未登录或令牌无效 |
| 403 | 账户状态或权限不允许 |
| 404 | 请求、模型或资源不存在 |
| 409 | 幂等冲突、状态冲突 |
| 413 | 请求或图片超过技术限制 |
| 429 | 限流、余额并发锁或供应商限速 |
| 402 | 余额不足或支付未完成 |
| 422 | 业务参数无法处理 |
| 500 | 服务端内部错误 |
| 502 | 供应商错误或拒绝 |
| 503 | 服务暂时不可用 |
| 504 | 请求超时 |

## 认证和账户

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `authentication_required` | 401 | 否 | 引导登录 |
| `invalid_token` | 401 | 否 | 刷新令牌或重新登录 |
| `token_expired` | 401 | 是 | 使用刷新令牌 |
| `device_revoked` | 401 | 否 | 重新登录设备 |
| `account_rate_limited` | 429 | 是 | 等待 `Retry-After` |
| `account_frozen` | 403 | 否 | 联系客服或提交申诉 |
| `account_pending_review` | 403 | 否 | 完成审核材料 |
| `account_banned` | 403 | 否 | 查看封禁说明并申诉 |
| `account_deleted` | 403 | 否 | 联系客服处理账户事项 |
| `account_verification_required` | 403 | 否 | 完成本人验证 |
| `permission_denied` | 403 | 否 | 检查当前账户权限 |
| `invalid_credentials` | 401 | 否 | 检查邮箱和密码 |
| `account_exists` | 409 | 否 | 直接登录已有账户 |
| `session_required` | 401 | 否 | 使用账户登录令牌管理密钥 |
| `api_key_not_found` | 404 | 否 | 刷新密钥列表 |
| `api_key_expired` | 401 | 否 | 创建新的 Relay 密钥 |
| `invalid_scope` | 400 | 否 | 使用支持的密钥权限 |
| `insufficient_scope` | 403 | 否 | 使用具有对应权限的密钥 |
| `auth_unavailable` | 503 | 是 | 稍后重试 |
| `email_verification_required` | 403 | 否 | 先确认邮箱 |
| `invalid_confirmation_token` | 400 | 否 | 请求新的确认邮件 |
| `confirmation_token_expired` | 410 | 否 | 请求新的确认邮件 |
| `email_delivery_unavailable` | 503 | 是 | 稍后重试 |
| `email_delivery_failed` | 503 | 是 | 稍后重试 |

## 余额、支付和退款

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `insufficient_balance` | 402 | 否 | 前往充值 |
| `balance_reservation_failed` | 409 | 是 | 稍后重试或刷新余额 |
| `payment_required` | 402 | 否 | 完成支付 |
| `payment_pending` | 409 | 是 | 等待支付回调 |
| `payment_failed` | 422 | 否 | 更换支付方式 |
| `payment_callback_duplicate` | 409 | 否 | 显示原订单状态 |
| `payment_reconciliation_required` | 409 | 否 | 联系客服 |
| `refund_identity_required` | 403 | 否 | 提供本人证明 |
| `refund_pending` | 409 | 否 | 查看退款进度 |
| `refund_not_available` | 422 | 否 | 联系客服核对余额或订单 |

## 请求和会话

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `invalid_request` | 400 | 否 | 检查请求参数 |
| `request_not_found` | 404 | 否 | 刷新请求列表 |
| `request_state_conflict` | 409 | 否 | 刷新当前请求状态 |
| `request_cancelled` | 409 | 否 | 结束当前请求 |
| `cancel_already_completed` | 409 | 否 | 显示已有回答 |
| `request_timeout` | 504 | 是 | 重新发起请求 |
| `request_content_deleted` | 410 | 否 | 新建请求 |
| `reconnect_window_expired` | 410 | 否 | 新建请求 |
| `result_unavailable` | 410 | 否 | 新建请求 |
| `concurrency_limit_reached` | 429 | 是 | 等待现有请求结束 |
| `queue_full` | 503 | 是 | 稍后重试 |

## 图片和内容载荷

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `payload_too_large` | 413 | 否 | 减少文字或图片数量 |
| `image_too_large` | 413 | 否 | 压缩图片后重试 |
| `image_dimensions_too_large` | 413 | 否 | 缩小图片后重试 |
| `image_format_unsupported` | 415 | 否 | 使用 PNG、JPEG 或 WEBP |
| `image_decode_failed` | 422 | 否 | 重新截取或选择图片 |
| `context_too_long` | 413 | 否 | 减少上下文 |
| `prompt_rejected` | 422 | 否 | 修改提问内容 |

默认技术限制是单张 20 MiB、单张最长边 8192 像素、单次请求总载荷 32 MiB。服务端可以通过能力接口返回实际限制。

## 模型和供应商

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `model_unavailable` | 503 | 是 | 选择其他可用 GPT 模型 |
| `model_not_found` | 404 | 否 | 刷新模型列表后重新选择 |
| `model_not_allowed` | 403 | 否 | 选择服务端允许的模型 |
| `model_image_unsupported` | 415 | 否 | 选择支持图片的模型 |
| `max_output_tokens_exceeded` | 400 | 否 | 降低输出长度或选择其他模型 |
| `provider_auth_failed` | 502 | 否 | 联系服务支持 |
| `provider_rate_limited` | 429 | 是 | 按 `Retry-After` 重试 |
| `provider_rejected` | 502 | 否 | 显示供应商拒绝原因摘要 |
| `provider_overloaded` | 503 | 是 | 稍后重试 |
| `provider_payload_rejected` | 502 | 否 | 检查图片或上下文 |
| `provider_usage_unavailable` | 502 | 否 | 显示结算待处理状态 |
| `provider_stream_interrupted` | 502 | 是 | 使用同一 `request_id` 重连 |

## 客户端和服务端

| 错误码 | HTTP | 可重试 | 客户端动作 |
| --- | --- | --- | --- |
| `unsupported_client_version` | 426 | 否 | 更新客户端 |
| `capability_unavailable` | 503 | 是 | 稍后重试或刷新能力 |
| `local_tool_not_found` | 404 | 否 | 选择其他模型来源 |
| `local_tool_not_supported` | 422 | 否 | 更新或更换本机工具 |
| `local_tool_auth_required` | 401 | 否 | 在本机工具中完成登录 |
| `server_overloaded` | 503 | 是 | 稍后重试 |
| `internal_error` | 500 | 是 | 携带 `request_id` 联系客服 |

## 事件流错误

窗口未关闭且请求内容仍在临时 TTL 内时，客户端使用相同的 `request_id` 和 `Last-Event-ID` 重连。默认最长重连窗口为 24 小时，客户端在窗口打开期间每 60 秒发送一次心跳。24 小时是绝对上限，心跳不会延长它。窗口关闭后返回 `request_content_deleted`，超过 24 小时返回 `reconnect_window_expired`。服务器重启造成临时内容丢失时返回 `result_unavailable`。

取消成功后，服务端发送 `request.cancelled` 事件。若供应商已经完成生成，服务端发送 `cancel_already_completed` 并保留已完成结果，具体是否展示由客户端决定。
