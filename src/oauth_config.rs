//! Desktop OAuth client configuration shared by build.rs and the app.
//! Accepts either a flat `{"client_id","client_secret"}` object or the
//! `{"installed": {...}}` shape of Google's downloaded client JSON.
#![allow(dead_code)]

/// Returns `(client_id, client_secret)` when the JSON looks like a real Desktop client.
pub fn plausible(json: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let section = value.get("installed").filter(|v| v.is_object()).unwrap_or(&value);
    let id = section.get("client_id")?.as_str()?.trim();
    let secret = section.get("client_secret")?.as_str()?.trim();
    let stem = id.strip_suffix(".apps.googleusercontent.com")?;
    if stem.is_empty() || secret.is_empty() { return None; }
    Some((id.to_string(), secret.to_string()))
}

#[cfg(test)]
mod tests {
    use super::plausible;
    const ID: &str = "123-abc.apps.googleusercontent.com";
    #[test]
    fn accepts_flat_and_installed_shapes() {
        let flat = format!(r#"{{"client_id":"{ID}","client_secret":"s"}}"#);
        let installed = format!(r#"{{"installed":{{"client_id":"{ID}","client_secret":"s"}}}}"#);
        assert_eq!(plausible(&flat), Some((ID.into(), "s".into())));
        assert_eq!(plausible(&installed), Some((ID.into(), "s".into())));
    }
    #[test]
    fn rejects_stub_and_malformed() {
        assert!(plausible(r#"{"client_id":"stub","client_secret":"stub","installed":{"client_id":"stub","client_secret":"stub"}}"#).is_none());
        assert!(plausible(r#"{"client_id":".apps.googleusercontent.com","client_secret":"s"}"#).is_none());
        assert!(plausible(&format!(r#"{{"client_id":"{ID}"}}"#)).is_none());
        assert!(plausible(&format!(r#"{{"client_id":"{ID}","client_secret":""}}"#)).is_none());
        assert!(plausible("not json").is_none());
        assert!(plausible("").is_none());
    }
}
