use alipay_sdk_rust::{
    biz::TradePagePayBiz,
    pay::{PayClient, Payer},
};
use std::{env, sync::Arc};
use wechat_pay::{
    notify::{NotifyHandler, NotifyHeaders},
    Config as WechatConfig, WechatPayClient,
};

#[derive(Clone)]
pub struct PaymentGateway {
    pub public_base_url: String,
    wechat: Option<WechatPayClient>,
    alipay: Option<Arc<dyn Payer + Send + Sync>>,
}

#[derive(Debug, Clone)]
pub struct PaymentNotification {
    pub event_id: String,
    pub order_id: String,
    pub provider_order_id: Option<String>,
    pub amount: u64,
    pub currency: String,
}

impl PaymentGateway {
    pub fn from_env() -> Result<Self, String> {
        let public_base_url = env::var("PUBLIC_BASE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:8787".into())
            .trim_end_matches('/')
            .to_string();
        let wechat = if env::var("WECHAT_PAY_APP_ID")
            .ok()
            .is_some_and(|value| !value.trim().is_empty())
        {
            let config =
                WechatConfig::from_env().map_err(|error| format!("微信支付配置无效: {error}"))?;
            Some(
                WechatPayClient::new(config)
                    .map_err(|error| format!("微信支付客户端初始化失败: {error}"))?,
            )
        } else {
            None
        };
        let alipay = if env::var("ALIPAY_APP_ID")
            .ok()
            .is_some_and(|value| !value.trim().is_empty())
        {
            let api_url = env::var("ALIPAY_API_URL")
                .unwrap_or_else(|_| "https://openapi.alipay.com/gateway.do".into());
            let private_key = env::var("ALIPAY_PRIVATE_KEY")
                .map_err(|_| "缺少 ALIPAY_PRIVATE_KEY".to_string())?;
            let public_key =
                env::var("ALIPAY_PUBLIC_KEY").map_err(|_| "缺少 ALIPAY_PUBLIC_KEY".to_string())?;
            let alipay_public_key = env::var("ALIPAY_ALIPAY_PUBLIC_KEY")
                .map_err(|_| "缺少 ALIPAY_ALIPAY_PUBLIC_KEY".to_string())?;
            let app_cert_sn = env::var("ALIPAY_APP_CERT_SN")
                .map_err(|_| "缺少 ALIPAY_APP_CERT_SN".to_string())?;
            let root_cert_sn = env::var("ALIPAY_ROOT_CERT_SN")
                .map_err(|_| "缺少 ALIPAY_ROOT_CERT_SN".to_string())?;
            let notify_url = env::var("ALIPAY_NOTIFY_URL")
                .unwrap_or_else(|_| format!("{public_base_url}/v1/webhooks/payments/alipay"));
            let app_id = env::var("ALIPAY_APP_ID").unwrap();
            let mut builder = PayClient::builder();
            builder
                .api_url(&api_url)
                .app_id(&app_id)
                .private_key(&private_key)
                .public_key(&public_key)
                .alipay_public_key(&alipay_public_key)
                .app_cert_sn(&app_cert_sn)
                .alipay_root_cert_sn(&root_cert_sn)
                .format_json()
                .charset_utf8()
                .sign_type_rsa2()
                .version_1_0()
                .notify_url(&notify_url);
            let payer = builder
                .build()
                .map_err(|error| format!("支付宝客户端初始化失败: {error}"))?;
            Some(Arc::new(payer) as Arc<dyn Payer + Send + Sync>)
        } else {
            None
        };
        Ok(Self {
            public_base_url,
            wechat,
            alipay,
        })
    }

    pub fn configured(&self, provider: &str) -> bool {
        match provider {
            "wechat" => self.wechat.is_some(),
            "alipay" => self.alipay.is_some(),
            _ => false,
        }
    }

    pub async fn create_checkout(
        &self,
        provider: &str,
        order_id: &str,
        amount: u64,
        return_url: Option<&str>,
    ) -> Result<crate::auth::billing::Checkout, String> {
        match provider {
            "wechat" => {
                let Some(client) = &self.wechat else {
                    return Err("微信支付尚未配置商户凭据".into());
                };
                if amount > i64::MAX as u64 {
                    return Err("充值金额超出支付平台限制".into());
                }
                let notify_url = format!("{}/v1/webhooks/payments/wechat", self.public_base_url);
                let response = client
                    .native_pay("Quick Ask 账户充值", order_id, amount as i64, &notify_url)
                    .await
                    .map_err(|error| format!("微信支付下单失败: {error}"))?;
                Ok(crate::auth::billing::Checkout {
                    url: Some(response.code_url.clone()),
                    payload: Some(
                        serde_json::json!({"kind":"wechat_native","code_url":response.code_url})
                            .to_string(),
                    ),
                })
            }
            "alipay" => {
                let Some(client) = &self.alipay else {
                    return Err("支付宝尚未配置商户凭据".into());
                };
                let total_amount = format!("{}.{:02}", amount / 100, amount % 100);
                let mut biz = TradePagePayBiz::new();
                biz.set_out_trade_no(order_id.to_string().into());
                biz.set_product_code("FAST_INSTANT_TRADE_PAY".into());
                biz.set_total_amount(total_amount.into());
                biz.set_subject("Quick Ask 账户充值".into());
                let client = Arc::clone(client);
                let html = tokio::task::spawn_blocking(move || client.trade_page_pay(&biz))
                    .await
                    .map_err(|error| format!("支付宝下单任务失败: {error}"))?
                    .map_err(|error| format!("支付宝下单失败: {error}"))?;
                let checkout_url = format!(
                    "{}/v1/billing/topups/{}/checkout",
                    self.public_base_url, order_id
                );
                Ok(crate::auth::billing::Checkout {
                    url: Some(checkout_url),
                    payload: Some(
                        serde_json::json!({
                            "kind":"alipay_page",
                            "html":html,
                            "return_url":return_url
                        })
                        .to_string(),
                    ),
                })
            }
            _ => Err("不支持的支付方式".into()),
        }
    }

    pub fn verify_wechat(
        &self,
        headers: &axum::http::HeaderMap,
        body: &str,
    ) -> Result<PaymentNotification, String> {
        let Some(client) = &self.wechat else {
            return Err("微信支付尚未配置商户凭据".into());
        };
        let timestamp = headers
            .get("Wechatpay-Timestamp")
            .and_then(|v| v.to_str().ok())
            .ok_or("缺少微信支付签名时间戳")?;
        let nonce = headers
            .get("Wechatpay-Nonce")
            .and_then(|v| v.to_str().ok())
            .ok_or("缺少微信支付签名随机串")?;
        let signature = headers
            .get("Wechatpay-Signature")
            .and_then(|v| v.to_str().ok())
            .ok_or("缺少微信支付签名")?;
        let serial = headers
            .get("Wechatpay-Serial")
            .and_then(|v| v.to_str().ok())
            .ok_or("缺少微信支付平台证书序列号")?;
        let notification_id = serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|value| {
                value
                    .get("id")
                    .and_then(|value| value.as_str())
                    .map(str::to_owned)
            });
        let plain = NotifyHandler::new(client.config())
            .decrypt_raw(
                &NotifyHeaders::new(timestamp, nonce, signature, serial),
                body,
            )
            .map_err(|error| format!("微信支付回调验签失败: {error}"))?;
        let transaction: wechat_pay::models::Transaction = serde_json::from_str(&plain)
            .map_err(|error| format!("微信支付回调内容无效: {error}"))?;
        if transaction.trade_state.as_deref() != Some("SUCCESS") {
            return Err("微信支付订单尚未支付成功".into());
        }
        let amount = transaction
            .amount
            .as_ref()
            .and_then(|v| v.total)
            .ok_or("微信支付回调缺少金额")?;
        let currency = transaction
            .amount
            .as_ref()
            .and_then(|v| v.currency.clone())
            .unwrap_or_else(|| "CNY".into());
        Ok(PaymentNotification {
            event_id: notification_id
                .or_else(|| {
                    headers
                        .get("Wechatpay-Nonce")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned)
                })
                .unwrap_or_default(),
            order_id: transaction.out_trade_no,
            provider_order_id: transaction.transaction_id,
            amount: amount.max(0) as u64,
            currency,
        })
    }

    pub async fn verify_alipay(&self, body: &str) -> Result<PaymentNotification, String> {
        let Some(client) = &self.alipay else {
            return Err("支付宝尚未配置商户凭据".into());
        };
        let passed = client
            .async_verify_sign(body.as_bytes())
            .map_err(|error| format!("支付宝回调验签失败: {error}"))?;
        if !passed {
            return Err("支付宝回调签名无效".into());
        }
        let mut fields = std::collections::HashMap::new();
        for (key, value) in url::form_urlencoded::parse(body.as_bytes()) {
            fields.insert(key.into_owned(), value.into_owned());
        }
        if !matches!(
            fields.get("trade_status").map(String::as_str),
            Some("TRADE_SUCCESS" | "TRADE_FINISHED")
        ) {
            return Err("支付宝订单尚未支付成功".into());
        }
        let amount = yuan_to_fen(fields.get("total_amount").ok_or("支付宝回调缺少金额")?)?;
        Ok(PaymentNotification {
            event_id: fields
                .get("notify_id")
                .cloned()
                .or_else(|| fields.get("trade_no").cloned())
                .ok_or("支付宝回调缺少事件编号")?,
            order_id: fields
                .get("out_trade_no")
                .cloned()
                .ok_or("支付宝回调缺少商户订单号")?,
            provider_order_id: fields.get("trade_no").cloned(),
            amount,
            currency: "CNY".into(),
        })
    }
}

fn yuan_to_fen(value: &str) -> Result<u64, String> {
    let mut parts = value.trim().split('.');
    let whole = parts
        .next()
        .unwrap_or_default()
        .parse::<u64>()
        .map_err(|_| "支付宝金额格式无效")?;
    let fraction = parts.next().unwrap_or("0");
    if parts.next().is_some() || fraction.len() > 2 || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return Err("支付宝金额格式无效".into());
    }
    let cents = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<u64>().unwrap_or(0) * 10,
        _ => fraction.parse::<u64>().unwrap_or(0),
    };
    whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(cents))
        .ok_or_else(|| "支付宝金额超出范围".into())
}
