use crate::library::{Game, Target};
use anyhow::{Context, Result, bail};
use reqwest::blocking::Client;
use serde_json::Value;
use std::time::Duration;

const PC_GAMES_SIGL: &str = "609d944c-d395-4c0a-9ea4-e9f39b52c1ad";
const MAX_RESPONSE: u64 = 8 * 1024 * 1024;

fn json(response: reqwest::blocking::Response) -> Result<Value> {
    if response
        .content_length()
        .is_some_and(|size| size > MAX_RESPONSE)
    {
        bail!("Microsoft catalog response is too large");
    }
    let bytes = response.bytes()?;
    if bytes.len() as u64 > MAX_RESPONSE {
        bail!("Microsoft catalog response is too large");
    }
    serde_json::from_slice(&bytes).context("Microsoft returned invalid catalog data")
}

pub fn import(market: &str) -> Result<Vec<Game>> {
    if !["GB", "US", "CA", "AU", "DE", "FR"].contains(&market) {
        bail!("Choose a supported Game Pass market");
    }
    let language = match market {
        "GB" => "en-GB",
        "US" => "en-US",
        "CA" => "en-CA",
        "AU" => "en-AU",
        "DE" => "de-DE",
        "FR" => "fr-FR",
        _ => unreachable!(),
    };
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("TheLauncher/0.2 Game Pass catalog")
        .build()?;
    let response = client
        .get("https://catalog.gamepass.com/sigls/v2")
        .query(&[
            ("id", PC_GAMES_SIGL),
            ("language", language),
            ("market", market),
        ])
        .send()
        .context("Could not reach the public Game Pass catalog")?
        .error_for_status()
        .context("The public Game Pass catalog returned an error")?;
    let feed = json(response)?;
    let mut ids = feed
        .as_array()
        .context("Microsoft returned an unexpected Game Pass catalog")?
        .iter()
        .filter_map(|entry| entry.get("id").and_then(Value::as_str))
        .filter(|id| valid_product_id(id))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        bail!("The PC Game Pass catalog contained no product IDs");
    }

    let mut games = Vec::new();
    for batch in ids.chunks(40) {
        let response = client
            .get("https://displaycatalog.mp.microsoft.com/v7.0/products")
            .query(&[
                ("bigIds", batch.join(",")),
                ("market", market.to_owned()),
                ("languages", language.to_owned()),
            ])
            .send()
            .context("Could not fetch Game Pass product details")?
            .error_for_status()
            .context("Microsoft product details returned an error")?;
        let products = json(response)?;
        let Some(products) = products.get("Products").and_then(Value::as_array) else {
            continue;
        };
        for product in products {
            let Some(id) = product.get("ProductId").and_then(Value::as_str) else {
                continue;
            };
            let Some(localized) = product
                .get("LocalizedProperties")
                .and_then(Value::as_array)
                .and_then(|items| items.first())
            else {
                continue;
            };
            let name = localized
                .get("ProductTitle")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            if name.is_empty() || !valid_product_id(id) {
                continue;
            }
            let publisher = localized
                .get("PublisherName")
                .and_then(Value::as_str)
                .filter(|name| !name.trim().is_empty());
            let mut metadata = crate::metadata::GameMetadata::default();
            metadata.tags.push(format!("Game Pass ({market})"));
            if let Some(publisher) = publisher {
                metadata.publishers.push(publisher.to_owned());
            }
            games.push(Game {
                metadata,
                name: name.to_owned(),
                target: Target::GamePass {
                    product_id: id.to_owned(),
                },
                favorite: false,
                last_launched: None,
                cover: None,
                installed: Some(false),
                hidden: false,
            });
        }
    }
    if games.is_empty() {
        bail!("Microsoft returned no PC Game Pass product details");
    }
    Ok(games)
}

fn valid_product_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}
