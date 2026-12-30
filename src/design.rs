use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, ensure};
use axum::{Json, Router, http::header, routing::get};
use mstack_hub::kit::spa;
use reqwest::Url;
use serde::{Deserialize, Serialize};

// Publish only public shadcn URLs. Never serve the operator's entire config.
#[derive(Clone, Default, Deserialize, Serialize)]
struct Components {
    #[serde(default)]
    registries: BTreeMap<String, String>,
}

pub fn router() -> Result<Router> {
    let path = |key| {
        std::env::var(key)
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let css = path("MSTACK_HUB_THEME_CSS").or_else(|| path("MSTACK_THEME_CSS"));
    let config = match path("MSTACK_HUB_UI_CONFIG") {
        Some(file) => public_components(&std::fs::read(file)?)?,
        None => Components::default(),
    };
    Ok(spa::theme_router(css).route(
        "/components.json",
        get(move || async move { ([(header::CACHE_CONTROL, "no-cache")], Json(config)) }),
    ))
}

fn public_components(bytes: &[u8]) -> Result<Components> {
    let config: Components = serde_json::from_slice(bytes)
        .map_err(|_| anyhow::anyhow!("Expected public registry URLs in MSTACK_HUB_UI_CONFIG"))?;
    for (name, template) in &config.registries {
        let url = Url::parse(template)?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(
            name != "@shadcn"
                && name.strip_prefix('@').is_some_and(|id| {
                    !id.is_empty()
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                }),
            "Invalid public registry namespace"
        );
        ensure!(
            (url.scheme() == "https" || (local && url.scheme() == "http"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
                && !template.contains('$')
                && !template.contains(char::is_whitespace)
                && template.contains("{name}")
                && url.path().contains("%7Bname%7D"),
            "Expected a public registry namespace and HTTPS URL with {{name}} in the path"
        );
    }
    Ok(config)
}
