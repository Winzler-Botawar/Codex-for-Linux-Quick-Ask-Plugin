// Only the dedicated inference key survives login. Never forward a dashboard
// token to a model endpoint, or put either credential in a webview.
use crate::{config, model};
use reqwest::{Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const NAME: &str = "Quick Ask Desktop";
const FILE: &str = "new-api.json";

#[derive(Serialize, Deserialize)]
pub struct Profile {
    pub username: String,
    email: String,
}

#[derive(Serialize, Deserialize)]
pub struct Account {
    pub profile: Profile,
    pub key: String,
}

pub fn load() -> Option<Account> {
    let account: Account =
        serde_json::from_slice(&fs::read(config::dir().join(FILE)).ok()?).ok()?;
    #[cfg(windows)]
    let account = Account {
        key: crate::win::unprotect(&account.key).ok()?,
        ..account
    };
    Some(account)
}

pub fn logout() -> Result<(), String> {
    match fs::remove_file(config::dir().join(FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("无法清除本机登录信息".into()),
    }
}

fn endpoint(path: &str) -> String {
    format!("{}/api/{path}", config::RELAY_ENDPOINT)
}

fn client() -> Result<Client, String> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|_| "无法连接中转站".into())
}

async fn data(req: RequestBuilder) -> Result<Value, String> {
    let response = req.send().await.map_err(|_| "无法连接中转站，请检查网络")?;
    let status = response.status();
    if status.as_u16() == 429 {
        return Err("操作过于频繁，请稍后重试".into());
    }
    let mut body: Value = response.json().await.map_err(|_| "中转站响应格式错误")?;
    if !status.is_success() || body["success"] != true {
        return Err(body["message"]
            .as_str()
            .filter(|v| !v.is_empty())
            .unwrap_or("中转站请求失败，请检查账户和权限")
            .to_owned());
    }
    Ok(body["data"].take())
}

async fn find_key(client: &Client, auth: &str) -> Result<Option<i64>, String> {
    let list = data(
        client
            .get(endpoint("token/search"))
            .query(&[("keyword", NAME)])
            .bearer_auth(auth),
    )
    .await?;
    let items = list["items"].as_array().ok_or("无法读取桌面密钥列表")?;
    let now = timestamp();
    Ok(items
        .iter()
        .filter(|t| {
            t["name"] == NAME
                && t["status"] == 1
                && (t["expired_time"] == -1 || t["expired_time"].as_u64().is_some_and(|v| v > now))
        })
        .filter_map(|t| t["id"].as_i64())
        .max())
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn desktop_key(client: &Client, auth: &str) -> Result<String, String> {
    let id = match find_key(client, auth).await? {
        Some(id) => id,
        None => {
            // New API still enforces the account balance. Do not give the key
            // a second independent quota or an administrator's group.
            data(
                client
                    .post(endpoint("token/"))
                    .bearer_auth(auth)
                    .json(&json!({
                        "name": NAME, "expired_time":timestamp()+90*86400,
                        "unlimited_quota":true, "remain_quota":0, "model_limits_enabled":false
                    })),
            )
            .await?;
            find_key(client, auth)
                .await?
                .ok_or("未找到新建的桌面密钥")?
        }
    };
    let token = data(
        client
            .post(endpoint(&format!("token/{id}/key")))
            .bearer_auth(auth),
    )
    .await?;
    let raw = token["key"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains('*'))
        .ok_or("无法读取桌面密钥")?;
    Ok(format!("sk-{}", raw.strip_prefix("sk-").unwrap_or(raw)))
}

pub async fn login(username: &str, password: &str, register: bool) -> Result<Profile, String> {
    let client = client()?;
    let credentials = json!({"username":username.trim(),"password":password});
    if register {
        data(client.post(endpoint("user/register")).json(&credentials)).await?;
    }
    let response = client
        .post(endpoint("user/login"))
        .header("Origin", config::RELAY_ENDPOINT)
        .json(&credentials)
        .send()
        .await
        .map_err(|_| "无法连接中转站")?;
    if response.status().as_u16() == 429 {
        return Err("登录过于频繁，请稍后重试".into());
    }
    let cookie = response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok()?.split(';').next())
        .find(|s| s.starts_with("new_api_refresh="))
        .map(str::to_owned);
    let body: Value = response.json().await.map_err(|_| "无法解析登录结果")?;
    if body["success"] != true {
        return Err(body["message"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("登录失败，请检查用户名和密码")
            .into());
    }
    let session = &body["data"];
    let access = session["access_token"]
        .as_str()
        .ok_or("登录未完成，请检查中转站二次验证设置")?;
    let profile = Profile {
        username: session["user"]["username"]
            .as_str()
            .ok_or("登录信息不完整")?
            .to_owned(),
        email: session["user"]["email"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    };
    let result = desktop_key(&client, access).await;
    // Close only this short-lived provisioning session, not the website's.
    let mut end = client
        .post(endpoint("user/auth/logout"))
        .bearer_auth(access)
        .header("Origin", config::RELAY_ENDPOINT)
        .header(
            "X-Auth-Session",
            session["session"]["sid"].as_str().unwrap_or_default(),
        );
    if let Some(cookie) = cookie {
        end = end.header("Cookie", cookie);
    }
    let _ = end.send().await;
    let account = Account {
        profile,
        key: result?,
    };
    save_account(account)
}

pub async fn exchange(code: String, verifier: String) -> Result<Account, String> {
    let result = data(
        client()?
            .post(format!("{}/desktop-auth/exchange", config::RELAY_ENDPOINT))
            .json(&json!({"code": code, "verifier": verifier})),
    )
    .await?;
    let account: Account = serde_json::from_value(result).map_err(|_| "登录信息不完整")?;
    if account.profile.username.is_empty()
        || !account.key.starts_with("sk-")
        || account.key.len() <= 3
    {
        return Err("登录信息不完整".into());
    }
    Ok(account)
}

pub fn save_account(account: Account) -> Result<Profile, String> {
    #[cfg(windows)]
    let account = Account {
        key: crate::win::protect(&account.key)?,
        ..account
    };
    config::atomic(
        &config::dir().join(FILE),
        &serde_json::to_vec(&account).map_err(|_| "无法保存账户")?,
    )?;
    Ok(account.profile)
}

pub async fn models() -> Result<Vec<Value>, String> {
    let pricing = data(client()?.get(endpoint("pricing"))).await;
    let permitted = if let Some(account) = load() {
        Some(
            model::compatible_models(&format!("{}/v1", config::RELAY_ENDPOINT), &account.key)
                .await
                .map_err(|e| {
                    if e.contains("密钥") {
                        "桌面密钥失效，请在账户页退出后重新登录".to_string()
                    } else {
                        e
                    }
                })?,
        )
    } else {
        None
    };
    catalog(pricing, permitted)
}

fn catalog(
    pricing: Result<Value, String>,
    permitted: Option<Vec<model::CompatibleModel>>,
) -> Result<Vec<Value>, String> {
    let mut result = Vec::new();
    if let Ok(rows) = &pricing {
        for row in rows.as_array().ok_or("模型目录格式错误")? {
            let Some(id) = row["model_name"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if permitted
                .as_ref()
                .is_some_and(|v| !v.iter().any(|m| m.id == id))
            {
                continue;
            }
            if row["supported_endpoint_types"]
                .as_array()
                .is_some_and(|v| !v.is_empty() && !v.iter().any(|x| x == "openai"))
            {
                continue;
            }
            let variable = row["billing_mode"] == "tiered_expr";
            let ratio = (!variable && row["quota_type"] == 0)
                .then(|| row["model_ratio"].as_f64())
                .flatten();
            result.push(json!({"id":id,"name":id,"provider":row["owner_by"].as_str().unwrap_or_default(),
                "enabled":true,"supports_images":row["supports_images"],"variable":variable,
                "currency":"USD","multiplier":ratio,"input_token_price":ratio.map(|v|v*2.0),
                "output_token_price":ratio.zip(row["completion_ratio"].as_f64()).map(|(v,r)|v*2.0*r)}));
        }
    } else if let Some(models) = permitted {
        for m in models {
            result.push(json!({"id":m.id,"name":m.name,"provider":m.provider,"enabled":true}));
        }
    } else {
        return Err(pricing.unwrap_err());
    }
    Ok(result)
}

#[test]
fn dynamic_prices_are_not_converted_to_fixed_prices() {
    let rows = json!([{"model_name":"deepseek-flash","billing_mode":"tiered_expr","model_ratio":37.5,"quota_type":0},
                      {"model_name":"image","supported_endpoint_types":["image"]}]);
    let list = catalog(Ok(rows.clone()), None).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["variable"], true);
    assert!(list[0]["input_token_price"].is_null());
    assert!(catalog(Ok(rows), Some(Vec::new())).unwrap().is_empty());
}
