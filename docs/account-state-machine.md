# 账户状态机

本文定义公开版 Quick Ask 服务的账户状态、状态转换和各状态下的操作权限。账户状态只控制账户能力，不包含用户的提问内容、图片或回答。

## 状态

| 状态 | 含义 | 默认是否自动恢复 |
| --- | --- | --- |
| `normal` | 账户可以正常登录、充值和请求 | 不适用 |
| `rate_limited` | 账户仍可使用，但请求频率、并发数或消费速度受到限制 | 是，达到恢复条件后 |
| `temporarily_frozen` | 风险或审核期间暂停新请求 | 可按 `expires_at` 恢复 |
| `pending_review` | 账户需要完成身份或风险审核 | 否，需要审核结果 |
| `permanently_banned` | 账户永久禁止发起新请求和充值 | 否，只能通过申诉重新审核 |
| `deleted` | 用户已注销账户 | 否，账户不可重新登录 |

每条账户记录至少包含以下字段。

```text
id
status
reason_code
status_changed_at
expires_at
review_id
previous_status
created_at
deleted_at
```

`reason_code` 用于机器处理和客服说明。它不应把敏感风控规则直接暴露给用户。`review_id` 指向独立的审核记录，审核记录只保存必要的依据和操作日志。

## 状态转换

| 当前状态 | 事件 | 目标状态 | 说明 |
| --- | --- | --- | --- |
| `normal` | 超过频率或并发阈值 | `rate_limited` | 优先限制请求速度 |
| `normal` | 发现需要人工确认的风险 | `pending_review` | 暂停新的高风险操作 |
| `normal` | 明确的临时风险 | `temporarily_frozen` | 记录恢复时间或审核编号 |
| `normal` | 用户主动注销 | `deleted` | 先处理待结算请求 |
| `rate_limited` | 达到恢复条件 | `normal` | 自动恢复并记录结果 |
| `rate_limited` | 风险升级 | `temporarily_frozen` 或 `pending_review` | 不直接永久封禁 |
| `temporarily_frozen` | 到达 `expires_at` 且审核通过 | `normal` | 恢复前重新检查风险 |
| `temporarily_frozen` | 需要更长审核 | `pending_review` | 延长冻结必须记录原因 |
| `pending_review` | 审核通过 | `normal` | 清理临时限制 |
| `pending_review` | 证据不足但风险可控 | `rate_limited` 或 `temporarily_frozen` | 允许再次审核 |
| `pending_review` | 审核确认严重违规 | `permanently_banned` | 必须保留审核依据 |
| `permanently_banned` | 申诉通过 | `temporarily_frozen` 或 `normal` | 由人工审核决定 |

`deleted` 是终止状态。已注销账户只能通过客服流程处理退款或数据合规请求，不能通过普通登录接口恢复。

## 操作权限

| 操作 | `normal` | `rate_limited` | `temporarily_frozen` | `pending_review` | `permanently_banned` | `deleted` |
| --- | --- | --- | --- | --- | --- | --- |
| 登录账户中心 | 允许 | 允许 | 允许 | 允许 | 受限 | 禁止 |
| 查看余额和订单 | 允许 | 允许 | 允许 | 允许 | 通过人工验证 | 通过客服验证 |
| 发起 GPT 请求 | 允许 | 限速 | 禁止 | 禁止 | 禁止 | 禁止 |
| 充值 | 允许 | 允许 | 默认禁止 | 默认禁止 | 禁止 | 禁止 |
| 申请退款 | 允许 | 允许 | 允许 | 允许 | 允许人工处理 | 允许客服处理 |
| 修改 API 密钥模式 | 允许 | 允许 | 禁止 | 禁止 | 禁止 | 禁止 |
| 提交申诉 | 允许 | 允许 | 允许 | 允许 | 允许 | 允许客服处理 |

退款不因账户状态自动消失。只要账户存在可退余额，并且用户完成本人证明，所有状态都可以进入退款流程。已注销和永久封禁账户走客服或人工审核路径。

## 风控处理原则

1. 先限流，再临时冻结，最后才考虑永久封禁。
2. 永久封禁必须有审核编号、依据摘要、操作人员和时间。
3. 封禁或冻结发生时，所有 `queued` 和 `running` 请求立即进入取消流程。
4. 取消流程需要向模型供应商发送取消信号，并结算已经产生的实际用量。
5. 账户状态接口只返回用户可理解的原因和可执行动作，不返回内部风控规则。
6. 账户状态修改必须幂等，重复处理同一个审核事件不能产生额外副作用。

## 多设备登录

每台设备使用独立的刷新令牌。账户需要支持查看设备列表、撤销单台设备和撤销全部设备。访问令牌应短期有效，刷新令牌需要轮换并支持重放检测。账户被冻结、永久封禁或注销时，所有刷新令牌立即失效。

## 审核和审计

审核记录至少包含以下字段。

```text
review_id
account_id
trigger_reason
evidence_summary
decision
operator_id
created_at
resolved_at
appeal_id
```

审计日志只记录账户、订单、请求编号、状态、操作人和时间。不得记录 prompt、图片、模型回答、API 密钥或完整的身份材料。身份材料应进入独立的合规系统，并采用单独的访问权限和保存期限。

