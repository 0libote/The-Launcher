use anyhow::{Context, Result, bail};
use reqwest::blocking::{Client, RequestBuilder};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    thread,
    time::Duration,
};

const COLLECTION_URL: &str = "https://catalog.gamepass.com/sigls/v3";
const PLAN_COLLECTIONS: [(Plan, &str, &str); 4] = [
    (
        Plan::Pc,
        "609d944c-d395-4c0a-9ea4-e9f39b52c1ad",
        "cfq7ttc0kgq8",
    ),
    (
        Plan::Essential,
        "34031711-5a70-4196-bab7-45757dc2294e",
        "cfq7ttc0k5dj",
    ),
    (
        Plan::Premium,
        "09a72c0d-c466-426a-9580-b78955d8173a",
        "cfq7ttc0p85b",
    ),
    (
        Plan::Ultimate,
        "97c6c862-d28a-4907-a3d5-c401f2296a53",
        "cfq7ttc0khs0",
    ),
];
const PRODUCTS_URL: &str = "https://displaycatalog.mp.microsoft.com/v7.0/products";

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Plan {
    Pc,
    Essential,
    Premium,
    Ultimate,
}

pub struct Catalog {
    pub console_only: HashSet<String>,
    pub ids: HashSet<String>,
    pub games: Vec<Product>,
    pub plans: HashMap<String, Vec<Plan>>,
}

pub struct Product {
    pub console_only: bool,
    pub id: String,
    pub name: String,
    pub package_families: Vec<String>,
}

pub fn valid_product_id(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub fn market_from_system(fallback: String) -> String {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        if let Ok(market) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Control Panel\International\Geo")
            .and_then(|key| key.get_value::<String, _>("Name"))
            && market.len() == 2
            && market.bytes().all(|byte| byte.is_ascii_alphabetic())
        {
            return market.to_ascii_uppercase();
        }
    }
    fallback
}

pub fn fetch(market: &str, language: &str, known_products: &HashSet<String>) -> Result<Catalog> {
    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let (plans, pc_ids) = thread::scope(|scope| {
        let requests = PLAN_COLLECTIONS.map(|(plan, collection, subscription)| {
            let client = &client;
            scope.spawn(move || {
                let index = get_json(client.get(COLLECTION_URL).query(&[
                    ("id", collection),
                    ("market", market),
                    ("language", language),
                    ("platformContext", "pc"),
                    ("subscriptionContext", subscription),
                ]))
                .with_context(|| format!("Cannot load the {plan:?} Game Pass catalog"))?;
                let pc = collection_ids(&index, collection)?;
                let mut ids = pc.clone();
                if plan != Plan::Pc {
                    // The unfiltered regional feed includes console editions.
                    let all =
                        get_json(client.get("https://catalog.gamepass.com/sigls/v2").query(&[
                            ("id", collection),
                            ("market", market),
                            ("language", language),
                        ]))
                        .with_context(|| format!("Cannot load the {plan:?} Xbox catalog"))?;
                    let all = collection_ids(&all, collection)?;
                    anyhow::ensure!(!all.is_empty(), "Empty Xbox catalog");
                    ids.extend(all);
                }
                Ok::<_, anyhow::Error>((plan, ids, pc))
            })
        });
        let mut plans: HashMap<String, Vec<Plan>> = HashMap::new();
        let mut pc_ids = HashSet::new();
        for request in requests {
            let (plan, ids, pc) = request
                .join()
                .map_err(|_| anyhow::anyhow!("Game Pass catalog request failed"))??;
            pc_ids.extend(pc);
            for id in ids {
                plans.entry(id).or_default().push(plan);
            }
        }
        Ok::<_, anyhow::Error>((plans, pc_ids))
    })?;
    if pc_ids.is_empty() || plans.len() > 2500 {
        bail!("Unexpected Game Pass catalog size");
    }
    let ids: HashSet<_> = plans.keys().cloned().collect();
    let mut sorted_ids: Vec<_> = ids.difference(known_products).map(String::as_str).collect();
    sorted_ids.sort_unstable();
    let mut games = Vec::new();
    for batch in sorted_ids.chunks(180) {
        let products = get_json(client.get(PRODUCTS_URL).query(&[
            ("bigIds", batch.join(",").as_str()),
            ("market", market),
            ("languages", language),
        ]))
        .context("Cannot load Game Pass game details")?;
        let products = products["Products"]
            .as_array()
            .context("Microsoft Store returned no product list")?;
        games.extend(
            products
                .iter()
                .filter_map(|value| parse_product(value, &ids)),
        );
    }
    if games.is_empty() && ids.is_disjoint(known_products) {
        bail!("Microsoft Store returned no Game Pass game details");
    }
    let console_only = ids.difference(&pc_ids).cloned().collect();
    Ok(Catalog {
        ids,
        games,
        plans,
        console_only,
    })
}

fn get_json(request: RequestBuilder) -> Result<Value> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let mut body = Vec::new();
    request
        .send()?
        .error_for_status()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut body)?;
    if body.len() as u64 > MAX_BYTES {
        bail!("Microsoft's catalog response is too large");
    }
    Ok(serde_json::from_slice(&body)?)
}

fn collection_ids(index: &Value, expected: &str) -> Result<HashSet<String>> {
    let rows = index.as_array().context("Invalid Game Pass catalog")?;
    if !rows
        .first()
        .and_then(|row| row["siglId"].as_str())
        .is_some_and(|id| id.eq_ignore_ascii_case(expected))
    {
        bail!("Microsoft did not return the requested Game Pass collection");
    }
    let ids: HashSet<_> = rows
        .iter()
        .skip(1)
        .map(|row| {
            row["id"]
                .as_str()
                .filter(|id| valid_product_id(id))
                .map(str::to_ascii_uppercase)
                .context("Invalid product ID in the Game Pass catalog")
        })
        .collect::<Result<_>>()?;
    if ids.len() > 2500 {
        bail!("Unexpected Game Pass catalog size");
    }
    Ok(ids)
}

#[cfg(feature = "desktop")]
pub(crate) fn fetch_owned_products(
    client: &Client,
    mut ids: HashSet<String>,
    market: &str,
    language: &str,
    check_cancelled: impl Fn() -> Result<()>,
) -> Result<Vec<Product>> {
    let languages = format!("{language},neutral");
    let mut remaining = ids.clone();
    let mut products = Vec::new();
    for _ in 0..8 {
        if remaining.is_empty() {
            return Ok(products);
        }
        let mut batch_ids: Vec<_> = remaining.drain().collect();
        batch_ids.sort_unstable();
        for batch in batch_ids.chunks(40) {
            check_cancelled()?;
            let response = get_json(client.get(PRODUCTS_URL).query(&[
                ("bigIds", batch.join(",").as_str()),
                ("market", market),
                ("languages", languages.as_str()),
            ]))
            .context("Cannot load Xbox purchase details")?;
            for value in response["Products"]
                .as_array()
                .context("Microsoft Store returned no Xbox product list")?
            {
                if value["Properties"]["IsDemo"].as_bool() == Some(true) {
                    continue;
                }
                let Some(mut product) = parse_product(value, &ids) else {
                    continue;
                };
                product.package_families = pc_package_families(value);
                if !product.package_families.is_empty() || product.console_only {
                    products.push(product);
                    continue;
                }
                for child in sku_properties(value)
                    .flat_map(|sku| sku["BundledSkus"].as_array().into_iter().flatten())
                    .filter_map(|child| child["BigId"].as_str())
                    .filter(|id| valid_product_id(id))
                    .map(str::to_ascii_uppercase)
                {
                    if ids.insert(child.clone()) {
                        remaining.insert(child);
                    }
                }
                anyhow::ensure!(
                    ids.len() <= 15_000,
                    "The Xbox library exceeds the import limit"
                );
            }
        }
    }
    anyhow::ensure!(
        remaining.is_empty(),
        "Xbox purchase bundles are nested too deeply"
    );
    Ok(products)
}

fn sku_properties(value: &Value) -> impl Iterator<Item = &Value> {
    value["DisplaySkuAvailabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|sku| &sku["Sku"]["Properties"])
}

fn pc_package_families(value: &Value) -> Vec<String> {
    let mut families: Vec<_> = sku_properties(value)
        .flat_map(|sku| sku["Packages"].as_array().into_iter().flatten())
        .filter(|package| {
            package["PlatformDependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|dependency| {
                    matches!(
                        dependency["PlatformName"].as_str(),
                        Some("Windows.Desktop" | "Windows.Windows8x" | "Windows.Universal")
                    )
                })
        })
        .filter_map(|package| package["PackageFamilyName"].as_str())
        .filter(|family| !family.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if families.is_empty()
        && sku_properties(value).any(|sku| sku["XboxXPA"].as_bool() == Some(true))
        && let Some(family) = value["Properties"]["PackageFamilyName"]
            .as_str()
            .filter(|family| !family.is_empty())
    {
        families.push(family.to_ascii_lowercase());
    }
    families.sort_unstable();
    families.dedup();
    families
}

fn parse_product(value: &Value, ids: &HashSet<String>) -> Option<Product> {
    let id = value["ProductId"].as_str()?.to_ascii_uppercase();
    if !ids.contains(&id) || !matches!(value["ProductKind"].as_str()?, "Game" | "GameBundle") {
        return None;
    }
    let name = value["LocalizedProperties"]
        .as_array()?
        .iter()
        .filter_map(|props| props["ProductTitle"].as_str())
        .map(str::trim)
        .find(|title| !title.is_empty())?;
    let mut package_families = pc_package_families(value);
    let has_pc_package = !package_families.is_empty();
    if let Some(family) = value["Properties"]["PackageFamilyName"]
        .as_str()
        .filter(|family| !family.is_empty())
    {
        package_families.push(family.to_ascii_lowercase());
    }
    package_families.sort_unstable();
    package_families.dedup();
    let console_only = !has_pc_package
        && sku_properties(value)
            .flat_map(|sku| sku["Packages"].as_array().into_iter().flatten())
            .flat_map(|package| {
                package["PlatformDependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
            })
            .any(|dep| dep["PlatformName"] == "Windows.Xbox");
    Some(Product {
        console_only,
        id,
        name: name.into(),
        package_families,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uses_pc_collection_and_ignores_addons_and_other_products() {
        let collection = PLAN_COLLECTIONS[0].1;
        let index = json!([{"siglId": collection}, {"id": "9P8LR42PTRGJ"}]);
        let ids = collection_ids(&index, collection).unwrap();
        assert!(collection_ids(&index, PLAN_COLLECTIONS[1].1).is_err());
        assert!(
            collection_ids(&json!([{"siglId": collection}]), collection)
                .unwrap()
                .is_empty()
        );
        let mut value = json!({
            "ProductId": "9P8LR42PTRGJ",
            "ProductKind": "Game",
            "LocalizedProperties": [{"ProductTitle": "Example"}],
            "DisplaySkuAvailabilities": [{"Sku": {"Properties": {"Packages": [
                {"PackageFamilyName": "Example_PC", "PlatformDependencies": [{"PlatformName": "Windows.Desktop"}]},
                {"PackageFamilyName": "Example_Xbox", "PlatformDependencies": [{"PlatformName": "Windows.Xbox"}]}
            ]}}}]
        });
        let product = parse_product(&value, &ids).unwrap();
        assert_eq!(product.package_families, ["example_pc"]);
        assert!(!product.console_only);
        value["DisplaySkuAvailabilities"][0]["Sku"]["Properties"]["Packages"][0]["PlatformDependencies"]
            [0]["PlatformName"] = json!("Windows.Xbox");
        assert!(parse_product(&value, &ids).unwrap().console_only);
        value["DisplaySkuAvailabilities"] = Value::Null;
        assert!(
            parse_product(&value, &ids)
                .unwrap()
                .package_families
                .is_empty()
        );
        value["ProductKind"] = json!("Durable");
        assert!(parse_product(&value, &ids).is_none());
        value["ProductKind"] = json!("Game");
        value["ProductId"] = json!("ABCDEFGHIJKL");
        assert!(parse_product(&value, &ids).is_none());
    }
}
