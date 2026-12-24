use serde_json::Value;

use crate::{Error, Result};

pub(super) fn reject_api_keys(value: &Value, secrets: &[String]) -> Result<()> {
    match value {
        Value::Array(values) => {
            for value in values {
                reject_api_keys(value, secrets)?;
            }
        }
        Value::Object(entries) => {
            for (key, value) in entries {
                if secrets.iter().any(|secret| key.contains(secret)) {
                    return Err(forbidden());
                }
                let normalized = key
                    .chars()
                    .filter(|character| character.is_ascii_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>();
                if normalized.ends_with("apikey") {
                    return Err(forbidden());
                }
                reject_api_keys(value, secrets)?;
            }
        }
        Value::String(text)
            if secrets
                .iter()
                .any(|secret| !secret.is_empty() && text.contains(secret)) =>
        {
            return Err(forbidden());
        }
        _ => {}
    }
    Ok(())
}

fn forbidden() -> Error {
    Error::new("API_KEY_FORBIDDEN", "API Key 不会写入注册库")
}
