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
pub use device::{History, SignIn};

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
        collections::{HashMap, HashSet},
        io::Read,
        sync::atomic::{AtomicBool, Ordering},
        thread,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    #[derive(Default)]
    pub struct History {
        titles: HashSet<String>,
        pub warnings: Vec<String>,
        pub last_played: HashMap<String, u64>,
        pub seconds: HashMap<String, u64>,
        pub achievements: HashMap<String, (usize, usize)>,
        pub products: HashMap<String, String>,
    }

    fn title_id(value: &Value) -> Option<String> {
        let id = value
            .as_str()
            .and_then(|v| v.parse::<u32>().ok())
            .or_else(|| u32::try_from(value.as_u64()?).ok())?;
        (id > 0).then(|| id.to_string())
    }

    fn parse_history(body: &Value) -> History {
        let mut history = History::default();
        for game in body["titles"].as_array().into_iter().flatten().take(10000) {
            if game["type"]
                .as_str()
                .is_some_and(|t| !t.eq_ignore_ascii_case("game"))
            {
                continue;
            }
            let Some(id) = title_id(&game["titleId"]).or_else(|| title_id(&game["titleid"])) else {
                continue;
            };
            history.titles.insert(id.clone());
            let id = id.as_str();
            if let Some(product) = game["productId"]
                .as_str()
                .filter(|p| game_pass::valid_product_id(p))
            {
                history
                    .products
                    .insert(product.to_ascii_uppercase(), id.into());
            }
            if let Some(date) = game["titleHistory"]["lastTimePlayed"].as_str()
                && let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(date)
                && parsed.timestamp() > 0
            {
                history
                    .last_played
                    .insert(id.into(), parsed.timestamp() as u64);
            }
            let a = &game["achievement"];
            if let (Some(n), Some(total)) = (
                a["currentAchievements"].as_u64(),
                a["totalAchievements"].as_u64(),
            ) && total > 0
                && n <= total
                && total <= 100000
            {
                history
                    .achievements
                    .insert(id.into(), (n as usize, total as usize));
            }
        }
        history
    }

    fn read_minutes(body: &Value, xuid: &str, history: &mut History) {
        for group in std::iter::once(body).chain(body["groups"].as_array().into_iter().flatten()) {
            for list in std::iter::once(group).chain(
                [
                    "statlistscollection",
                    "statListsCollection",
                    "statlistcollection",
                ]
                .into_iter()
                .flat_map(|k| group[k].as_array().into_iter().flatten()),
            ) {
                for stat in list["stats"].as_array().into_iter().flatten() {
                    if stat["name"] != "MinutesPlayed"
                        || stat["xuid"].as_str().is_some_and(|user| user != xuid)
                    {
                        continue;
                    }
                    let Some(id) =
                        title_id(&stat["titleid"]).or_else(|| title_id(&stat["titleId"]))
                    else {
                        continue;
                    };
                    let value = &stat["value"];
                    if history.titles.contains(&id)
                        && let Some(minutes) = value
                            .as_u64()
                            .or_else(|| value.as_str()?.parse().ok())
                            .filter(|&n| n <= u32::MAX as u64)
                    {
                        history.seconds.insert(id, minutes * 60);
                    }
                }
            }
        }
    }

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

        pub fn import(
            &self,
            market: &str,
            language: &str,
            local_titles: impl FnOnce(&[Product]) -> HashSet<String>,
        ) -> Result<(Vec<Product>, History)> {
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
            let products = game_pass::fetch_owned_products(&client, ids, market, language, || {
                self.check_cancelled()
            })?;
            self.check_cancelled()?;
            let history = self
                .history(&client, &claims, xuid, local_titles(&products))
                .unwrap_or_else(|error| History {
                    warnings: vec![format!("Xbox activity: {error}")],
                    ..Default::default()
                });
            self.check_cancelled()?;
            Ok((products, history))
        }

        fn history(
            &self,
            client: &Client,
            claims: &Value,
            xuid: &str,
            local_titles: HashSet<String>,
        ) -> Result<History> {
            let hash = claim(&claims["DisplayClaims"]["xui"][0], "uhs")?;
            let token = claim(claims, "Token")?;
            let authorize = |request: RequestBuilder| {
                request
                    .header("Accept-Language", "en-US")
                    .header("x-xbl-contract-version", "2")
                    .header("Authorization", format!("XBL3.0 x={hash};{token}"))
            };
            let request=authorize(client.get(format!("https://titlehub.xboxlive.com/users/xuid({xuid})/titles/titlehistory/decoration/detail")));
            let mut history = History::default();
            match response(request) {
                Ok((status, _)) if !status.is_success() => history
                    .warnings
                    .push(format!("Xbox history returned HTTP {}", status.as_u16())),
                Ok((_, body))
                    if body["titles"].is_array()
                        && body["xuid"].as_str().is_none_or(|user| user == xuid) =>
                {
                    history = parse_history(&body);
                    if history.titles.is_empty() {
                        history
                            .warnings
                            .push("Xbox history returned no games".into());
                    }
                }
                Ok(_) => history
                    .warnings
                    .push("Xbox history format was not recognized".into()),
                Err(_) => history.warnings.push("Could not load Xbox history".into()),
            }
            self.check_cancelled()?;
            history.titles.extend(local_titles);
            let mut titles: Vec<_> = history.titles.iter().cloned().collect();
            titles.sort();
            let start = Instant::now();
            let history_warnings = history.warnings.len();
            for batch in titles.chunks(50) {
                self.check_cancelled()?;
                if start.elapsed() > Duration::from_secs(30) {
                    history.warnings.push("Playtime sync timed out".into());
                    break;
                }
                let stats: Vec<_> = batch
                    .iter()
                    .map(|id| json!({"name":"MinutesPlayed","titleid":id}))
                    .collect();
                let request = json_request(
                    authorize(client.post("https://userstats.xboxlive.com/batch")),
                    json!({"arrangebyfield":"xuid","xuids":[xuid],"stats":stats}),
                );
                let Ok((status, body)) = response(request) else {
                    history
                        .warnings
                        .push("Could not reach Xbox playtime service".into());
                    break;
                };
                if !status.is_success() {
                    history
                        .warnings
                        .push(format!("Xbox playtime returned HTTP {}", status.as_u16()));
                    break;
                }
                read_minutes(&body, xuid, &mut history);
            }
            if history.seconds.is_empty()
                && !titles.is_empty()
                && history.warnings.len() == history_warnings
            {
                history.warnings.push(format!(
                    "Xbox returned no MinutesPlayed values for {} titles",
                    titles.len()
                ));
            }
            Ok(history)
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

    #[test]
    fn stats_can_arrive_without_a_timestamp_or_a_history_response() {
        let mut history = parse_history(
            &json!({"titles":[{"type":"Game","titleId":42},{"titleId":"77","titleHistory":{"lastTimePlayed":"unknown"}},{"type":"Application","titleId":"11"}]}),
        );
        history.titles.insert("89".into());
        read_minutes(
            &json!({"statlistscollection":[{"stats":[
                {"titleid":42,"name":"MinutesPlayed","value":"32"},
                {"titleid":"77","name":"MinutesPlayed","value":0},
                {"titleId":"89","name":"MinutesPlayed","value":"100"},
                {"titleid":"11","name":"MinutesPlayed","value":1}
            ]}]}),
            "55",
            &mut history,
        );
        assert!(history.last_played.is_empty());
        assert_eq!(
            history.seconds,
            HashMap::from([("42".into(), 1920), ("77".into(), 0), ("89".into(), 6000)])
        );
    }

    #[test]
    fn xbox_activity_matches_the_signed_in_player_and_played_titles() {
        let mut history = parse_history(
            &json!({"titles":[{"type":"Game","titleId":"42","productId":"9TESTGAME001","titleHistory":{"lastTimePlayed":"2025-01-01T00:00:00Z"},"achievement":{"currentAchievements":3,"totalAchievements":7}}]}),
        );
        read_minutes(
            &json!({"statlistscollection":[{"stats":[
                {"titleid":"42","name":"MinutesPlayed","value":"91","xuid":"55"},
                {"titleid":"42","name":"MinutesPlayed","value":1,"xuid":"66"},
                {"titleid":"83","name":"MinutesPlayed","value":12}
            ]}]}),
            "55",
            &mut history,
        );
        assert_eq!(history.seconds, HashMap::from([("42".into(), 5460)]));
        assert_eq!(history.achievements["42"], (3, 7));
        assert_eq!(history.last_played["42"], 1735689600);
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
