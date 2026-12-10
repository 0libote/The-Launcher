//! Read-only Store collection flow based on the MIT-licensed Xbox Owned Library.
use serde_json::Value;

fn owned_id(item: &Value) -> Option<String> {
    let id = item["productId"].as_str()?.to_ascii_uppercase();
    (crate::game_pass::valid_product_id(&id)
        && !id.starts_with("CFQ7TTC0")
        && matches!(item["productKind"].as_str(), Some("Game" | "GameBundle"))
        && item["status"].as_str() == Some("Active")
        && item["isTrial"].as_bool() != Some(true)
        && item["skuType"].as_str() != Some("Trial")
        && item["licensingRequired"].as_bool() != Some(true)
        && !matches!(
            item["acquisitionType"].as_str(),
            Some("Recurring" | "Conditional")
        )
        && item["satisfiedByProductId"]
            .as_str()
            .is_none_or(|parent| !parent.to_ascii_uppercase().starts_with("CFQ7TTC0")))
    .then_some(id)
}

#[cfg(feature = "desktop")]
pub use device::SignIn;

#[cfg(feature = "desktop")]
mod device {
    use super::owned_id;
    use crate::game_pass::{self, Product};
    use anyhow::{Context, Result, bail, ensure};
    use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
    use reqwest::blocking::{Client, RequestBuilder};
    use serde::Deserialize;
    use serde_json::{Value, json};
    use std::{
        collections::HashSet,
        io::Read,
        sync::atomic::{AtomicBool, Ordering},
        thread,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    const CLIENT: &str = "1f907974-e22b-4810-a9de-d9647380c97e";
    const DEVICE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
    const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
    const USER: &str = "https://user.auth.xboxlive.com/user/authenticate";
    const XSTS: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
    const COLLECTION: &str = "https://collections.mp.microsoft.com/v7.0/collections/query";

    #[derive(Deserialize)]
    struct DeviceCode {
        device_code: String,
        user_code: String,
        expires_in: u64,
        interval: u64,
    }

    pub struct SignIn {
        code: DeviceCode,
        deadline: Instant,
        cancelled: AtomicBool,
    }

    impl SignIn {
        pub fn start() -> Result<Self> {
            let client = client()?;
            let (status, body) = response(
                client
                    .post(DEVICE)
                    .form(&[("client_id", CLIENT), ("scope", "XboxLive.signin")]),
            )?;
            ensure!(
                status.is_success(),
                "Microsoft refused the sign-in request ({status})"
            );
            let code: DeviceCode = serde_json::from_value(body)
                .map_err(|_| anyhow::anyhow!("Microsoft returned an invalid sign-in code"))?;
            ensure!(
                !code.device_code.is_empty()
                    && code.device_code.len() <= 8192
                    && (4..=16).contains(&code.user_code.len())
                    && code
                        .user_code
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    && (1..=1800).contains(&code.expires_in)
                    && code.interval <= 60,
                "Microsoft returned an invalid sign-in code"
            );
            let deadline = Instant::now() + Duration::from_secs(code.expires_in);
            Ok(Self {
                code,
                deadline,
                cancelled: AtomicBool::new(false),
            })
        }

        pub fn user_code(&self) -> &str {
            &self.code.user_code
        }

        pub fn cancel(&self) {
            self.cancelled.store(true, Ordering::Relaxed);
        }

        pub fn check_cancelled(&self) -> Result<()> {
            ensure!(
                !self.cancelled.load(Ordering::Relaxed),
                "Xbox sign-in cancelled"
            );
            Ok(())
        }

        pub fn import(&self, market: &str, language: &str) -> Result<Vec<Product>> {
            let client = client()?;
            let access = self.wait_for_approval(&client)?;
            let user = xbox_token(
                &client,
                USER,
                json!({
                    "Properties": {
                        "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com",
                        "RpsTicket": format!("d={access}"),
                    },
                    "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT",
                }),
            )?;
            drop(access);
            let user_token = claim(&user, "Token")?;
            let claims = xbox_token(&client, XSTS, xsts_body(user_token, "http://xboxlive.com"))?;
            let xuid = claim(&claims["DisplayClaims"]["xui"][0], "xid")?;
            ensure!(
                xuid.len() <= 20 && xuid.bytes().all(|byte| byte.is_ascii_digit()),
                "Xbox returned an invalid account ID"
            );
            let market_token = xbox_token(
                &client,
                XSTS,
                xsts_body(user_token, "http://mp.microsoft.com/"),
            )?;
            let hash = claim(&market_token["DisplayClaims"]["xui"][0], "uhs")?;
            let token = claim(&market_token, "Token")?;
            let auth = format!("XBL3.0 x={hash};{token}");
            let ids = self.collection(&client, &auth, xuid, market)?;
            self.check_cancelled()?;
            game_pass::fetch_owned_pc_products(&client, ids, market, language, || {
                self.check_cancelled()
            })
        }

        fn wait_for_approval(&self, client: &Client) -> Result<String> {
            let mut interval = self.code.interval.max(5);
            loop {
                let poll_at = Instant::now() + Duration::from_secs(interval);
                while Instant::now() < poll_at {
                    self.check_cancelled()?;
                    ensure!(
                        Instant::now() < self.deadline,
                        "The Xbox sign-in code expired. Try again."
                    );
                    thread::sleep(Duration::from_millis(250));
                }
                self.check_cancelled()?;
                ensure!(
                    Instant::now() < self.deadline,
                    "The Xbox sign-in code expired. Try again."
                );
                let (status, body) = response(client.post(TOKEN).form(&[
                    ("client_id", CLIENT),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", &self.code.device_code),
                ]))?;
                if status.is_success() {
                    return Ok(claim(&body, "access_token")?.to_owned());
                }
                match body["error"].as_str() {
                    Some("authorization_pending") => {}
                    Some("slow_down") => interval += 5,
                    Some("authorization_declined" | "access_denied") => {
                        bail!("Microsoft sign-in was declined")
                    }
                    Some("expired_token" | "code_expired") => {
                        bail!("The Xbox sign-in code expired. Try again.")
                    }
                    _ if status.as_u16() == 429 => interval += 5,
                    _ => bail!("Microsoft sign-in failed ({status})"),
                }
            }
        }

        fn collection(
            &self,
            client: &Client,
            auth: &str,
            xuid: &str,
            market: &str,
        ) -> Result<HashSet<String>> {
            let mut body = json!({
                "maxPageSize": 1000, "excludeDuplicates": true, "market": market, "validityType": "All",
                "beneficiaries": [{
                    "identityType": "xuid", "identityValue": xuid, "localTicketReference": "the-launcher",
                }],
            });
            let mut ids = HashSet::new();
            let mut cursors = HashSet::new();
            let correlation = STANDARD_NO_PAD.encode(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)?
                    .as_nanos()
                    .to_be_bytes(),
            );
            for page_number in 0..50 {
                self.check_cancelled()?;
                let (status, page) = response(json_request(
                    client
                        .post(COLLECTION)
                        .header("Authorization", auth)
                        .header("MS-CV", format!("{correlation}.{page_number}")),
                    body.clone(),
                ))?;
                ensure!(
                    status.is_success(),
                    "Microsoft refused the Xbox library request ({status})"
                );
                let items = page["items"]
                    .as_array()
                    .context("Microsoft returned no Xbox library list")?;
                ensure!(
                    page_number != 0 || !items.is_empty(),
                    "Microsoft returned an empty Store collection. Existing purchases were kept."
                );
                ids.extend(items.iter().filter_map(owned_id));
                ensure!(
                    ids.len() <= 15_000,
                    "The Xbox library exceeds the import limit"
                );
                let cursor = match page.get("continuationToken") {
                    None | Some(Value::Null) => return Ok(ids),
                    Some(Value::String(cursor)) if cursor.is_empty() => return Ok(ids),
                    Some(Value::String(cursor)) if cursor.len() <= 8192 => cursor,
                    _ => bail!("Microsoft returned an invalid Xbox library continuation"),
                };
                ensure!(
                    cursors.insert(cursor.to_owned()),
                    "Microsoft repeated an Xbox library page"
                );
                body["continuationToken"] = Value::String(cursor.to_owned());
            }
            bail!("Microsoft returned too many Xbox library pages")
        }
    }

    fn client() -> Result<Client> {
        Ok(Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()?)
    }

    fn claim<'a>(body: &'a Value, key: &str) -> Result<&'a str> {
        body[key]
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 32768)
            .context("Microsoft returned incomplete Xbox sign-in data")
    }

    fn xsts_body(token: &str, relying_party: &str) -> Value {
        json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [token]},
            "RelyingParty": relying_party, "TokenType": "JWT",
        })
    }

    fn xbox_token(client: &Client, url: &str, body: Value) -> Result<Value> {
        let (status, result) = response(json_request(
            client.post(url).header("x-xbl-contract-version", "1"),
            body,
        ))?;
        ensure!(
            status.is_success(),
            "Xbox sign-in was rejected ({status}). Check that your Microsoft account has an Xbox profile."
        );
        Ok(result)
    }

    fn json_request(request: RequestBuilder, body: Value) -> RequestBuilder {
        request
            .header("Content-Type", "application/json")
            .body(body.to_string())
    }

    fn response(request: RequestBuilder) -> Result<(reqwest::StatusCode, Value)> {
        const MAX_BYTES: u64 = 16 * 1024 * 1024;
        let reply = request
            .header("Accept", "application/json")
            .send()
            .map_err(|_| anyhow::anyhow!("Could not reach Microsoft for Xbox library sync"))?;
        let status = reply.status();
        let mut bytes = Vec::new();
        reply
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| anyhow::anyhow!("Could not read Microsoft's Xbox response"))?;
        ensure!(
            bytes.len() as u64 <= MAX_BYTES,
            "Microsoft's Xbox response exceeds the size limit"
        );
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok((status, body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn admits_active_purchases_and_excludes_explicit_subscription_access() {
        let row = json!({"productId": "9P8LR42PTRGJ", "productKind": "Game", "status": "Active"});
        assert_eq!(owned_id(&row).as_deref(), Some("9P8LR42PTRGJ"));
        for (key, value) in [
            ("isTrial", json!(true)),
            ("licensingRequired", json!(true)),
            ("status", json!("Expired")),
            ("acquisitionType", json!("Recurring")),
            ("satisfiedByProductId", json!("CFQ7TTC0KGQ8")),
        ] {
            let mut row = row.clone();
            row[key] = value;
            assert_eq!(owned_id(&row), None);
        }
    }
}
