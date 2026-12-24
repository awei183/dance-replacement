use rh_cli::{Error, Result};
use serde_json::Value;

pub(crate) fn parse_assignments(items: &[String]) -> Result<Vec<(String, Value)>> {
    items
        .iter()
        .map(|item| {
            let (name, value) = item
                .split_once('=')
                .filter(|(name, _)| !name.is_empty())
                .ok_or_else(|| Error::new("INVALID_PARAM", format!("参数格式错误：{item}")))?;
            Ok((name.to_owned(), parse_cli_value(value)))
        })
        .collect()
}

pub(crate) fn parse_json_object(raw: &str) -> Result<Vec<(String, Value)>> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|_| Error::new("INVALID_PARAM", "JSON 参数必须是合法的对象"))?;
    let Value::Object(values) = value else {
        return Err(Error::new("INVALID_PARAM", "JSON 参数必须是对象"));
    };
    Ok(values.into_iter().collect())
}

pub(crate) fn parse_cli_value(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.into()))
}
