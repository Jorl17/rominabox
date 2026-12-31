//! Consume the builder updater's manifest and trust root without linking a webview.
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde_json::Value;

pub const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
const PLATFORMS: &str = include_str!("../../../src-tauri/update-platforms.json");
const CONFIG: &str = include_str!("../../../src-tauri/tauri.conf.json");
const SOURCE: &str = include_str!("../../rominabox-engine/Cargo.toml");
pub const INCOMPATIBLE: &str = "There’s no compatible builder available yet.";
pub const INVALID: &str = "We couldn’t verify the download.";
pub type Result<T> = std::result::Result<T, &'static str>;

fn address(field: &str) -> &'static str {
    SOURCE
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .expect("project address")
        .trim_matches('"')
}

pub fn feeds() -> [String; 2] {
    [
        format!("{}/updates/latest.json", address("homepage = ")),
        format!(
            "{}/releases/latest/download/latest.json",
            address("repository = ")
        ),
    ]
}

#[derive(Debug)]
pub struct Offer {
    pub url: String,
    pub size: Option<u64>,
    pub version: String,
    signature: String,
    name: String,
}

pub fn offer(bytes: &[u8], platform: &str) -> Result<Offer> {
    let feed: Value = serde_json::from_slice(bytes).map_err(|_| INCOMPATIBLE)?;
    let table: Value = serde_json::from_str(PLATFORMS).unwrap();
    let row = table["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["key"] == platform)
        .ok_or(INCOMPATIBLE)?;
    let entry = &feed["platforms"][platform];
    let version = feed["version"].as_str().ok_or(INCOMPATIBLE)?;
    let number = Version::parse(version).map_err(|_| INCOMPATIBLE)?;
    if !number.pre.is_empty()
        || !number.build.is_empty()
        || number < Version::new(0, 6, 0)
        || entry["settingsEditor"] != 1
    {
        return Err(INCOMPATIBLE);
    }
    let name = row["package"]
        .as_str()
        .unwrap()
        .replace("{version}", version);
    let url = format!(
        "{}/releases/download/v{version}/{name}",
        address("repository = ")
    );
    let signature = entry["signature"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(INVALID)?;
    let size = entry["size"].as_u64();
    if entry["url"] != url || size.is_some_and(|s| s == 0 || s > MAX_PACKAGE) {
        return Err(INVALID);
    }
    Ok(Offer {
        url,
        size,
        version: version.into(),
        name,
        signature: signature.into(),
    })
}

fn decode(text: &str) -> Result<String> {
    String::from_utf8(STANDARD.decode(text).map_err(|_| INVALID)?).map_err(|_| INVALID)
}

impl Offer {
    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        if self.size.is_some_and(|size| size != bytes.len() as u64) {
            return Err(INVALID);
        }
        let config: Value = serde_json::from_str(CONFIG).unwrap();
        self.verify_with(
            bytes,
            config["plugins"]["updater"]["pubkey"].as_str().unwrap(),
        )
    }

    fn verify_with(&self, bytes: &[u8], public: &str) -> Result<()> {
        let key = PublicKey::decode(&decode(public)?).map_err(|_| INVALID)?;
        let signature = Signature::decode(&decode(&self.signature)?).map_err(|_| INVALID)?;
        key.verify(bytes, &signature, true).map_err(|_| INVALID)?;
        self.verify_fields(signature.trusted_comment())
    }

    fn verify_fields(&self, comment: &str) -> Result<()> {
        let field = |key: &str| comment.split('\t').find_map(|v| v.strip_prefix(key));
        if field("version:").map(|v| v.trim_start_matches('v')) != Some(&self.version)
            || field("file:") != Some(&self.name)
        {
            return Err(INVALID);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verify_payload_version_and_package_with_a_disposable_key() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let public = STANDARD.encode(keys.pk.to_box().unwrap().to_string());
        let data = b"example package";
        let signature = minisign::sign(
            Some(&keys.pk),
            &keys.sk,
            std::io::Cursor::new(data),
            Some("timestamp:0\tfile:example.app.tar.gz\tversion:0.6.1"),
            None,
        )
        .unwrap();
        let mut offer = Offer {
            name: "example.app.tar.gz".into(),
            size: None,
            version: "0.6.1".into(),
            signature: STANDARD.encode(signature.to_string()),
            url: String::new(),
        };
        assert!(offer.verify_with(data, &public).is_ok());
        assert_eq!(offer.verify_with(b"modified", &public), Err(INVALID));
        assert_eq!(offer.verify(data), Err(INVALID));
        offer.name = "other.exe".into();
        assert_eq!(offer.verify_with(data, &public), Err(INVALID));
        offer.name = "example.app.tar.gz".into();
        offer.version = "0.7.0".into();
        assert_eq!(offer.verify_with(data, &public), Err(INVALID));
    }

    #[test]
    fn stable_editor_packages_only_and_never_substitute_architectures() {
        let table: Value = serde_json::from_str(PLATFORMS).unwrap();
        for row in table["platforms"].as_array().unwrap() {
            let platform = row["key"].as_str().unwrap();
            let name = row["package"]
                .as_str()
                .unwrap()
                .replace("{version}", "0.6.1");
            let mut feed = serde_json::json!({"version":"0.6.1","platforms":{platform:{
                "url":format!("https://github.com/Jorl17/rominabox/releases/download/v0.6.1/{name}"),
                "signature":"invalid","settingsEditor":1,"size":12
            }}});
            let parse = |value: &Value| offer(value.to_string().as_bytes(), platform);
            let pack = parse(&feed).unwrap();
            assert_eq!(pack.size, Some(12));
            assert_eq!(pack.verify(&[0; 12]), Err(INVALID));
            assert!(pack
                .verify_fields(&format!("timestamp:0\tfile:{name}\tversion:0.6.1"))
                .is_ok());
            assert!(pack.verify_fields("file:other\tversion:0.6.1").is_err());
            assert!(pack
                .verify_fields(&format!("file:{name}\tversion:0.5.0"))
                .is_err());
            feed["platforms"][platform]["settingsEditor"] = Value::Null;
            assert_eq!(parse(&feed).unwrap_err(), INCOMPATIBLE);
            feed["platforms"][platform]["settingsEditor"] = 1.into();
            feed["platforms"][platform]["url"] = "https://example.org/setup.exe".into();
            assert_eq!(parse(&feed).unwrap_err(), INVALID);
        }
    }
}
