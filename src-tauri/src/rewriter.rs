use crate::config::Settings;
use reqwest::Client;
use serde_json::json;

pub async fn rewrite_text(
    settings: &Settings,
    text: &str,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    let client = Client::new();

    let url = format!(
        "{}/openai/deployments/{}/chat/completions?api-version=2024-08-01-preview",
        settings.endpoint.trim_end_matches('/'),
        settings.model
    );

    let body = json!({
        "messages": [
            { "role": "system", "content": settings.system_prompt },
            { "role": "user", "content": text }
        ],
        "temperature": 0.7,
        "max_tokens": 4096
    });

    let response = client
        .post(&url)
        .header("api-key", &settings.api_key)
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .await?;

    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(format!("API error {}: {}", status, body).into());
    }

    let result: serde_json::Value = response.json().await?;
    let content = result["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("Failed to parse API response")?
        .to_string();

    Ok(content)
}
