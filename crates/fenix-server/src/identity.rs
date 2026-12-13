//! Instance identity: a short unique name (`aragonite`) bound to an Ed25519 key.
//! Accounts are addressed as `user@instance`; the domain is only where the instance is reached.

use std::path::Path;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

pub struct Identity {
    pub name: String,
    key: SigningKey,
}

/// Instance names: 2 to 32 lowercase ASCII letters, digits or hyphens, not starting or ending with a hyphen.
pub fn valid_instance_name(name: &str) -> bool {
    (2..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

impl Identity {
    pub fn generate(name: &str) -> Result<Self> {
        if !valid_instance_name(name) {
            bail!("invalid instance name {name:?}: use 2-32 lowercase letters, digits or hyphens");
        }
        let key = SigningKey::generate(&mut rand::rngs::OsRng);
        Ok(Self {
            name: name.to_owned(),
            key,
        })
    }

    pub fn load(name: &str, key_file: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(key_file)
            .with_context(|| format!("reading {}", key_file.display()))?;
        let bytes = URL_SAFE_NO_PAD
            .decode(raw.trim())
            .context("instance key is not base64")?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|_| anyhow::anyhow!("instance key must be 32 bytes"))?;
        Ok(Self {
            name: name.to_owned(),
            key: SigningKey::from_bytes(&bytes),
        })
    }

    pub fn save(&self, key_file: &Path) -> Result<()> {
        let encoded = URL_SAFE_NO_PAD.encode(self.key.to_bytes());
        write_private(key_file, encoded.as_bytes())
    }

    pub fn public_key(&self) -> VerifyingKey {
        self.key.verifying_key()
    }

    pub fn public_key_b64(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.public_key().to_bytes())
    }

    /// Short fingerprint of the public key, used to tell instances apart in logs and the directory.
    pub fn fingerprint(&self) -> String {
        let digest = Sha256::digest(self.public_key().to_bytes());
        URL_SAFE_NO_PAD.encode(&digest[..12])
    }

    pub fn sign(&self, msg: &[u8]) -> String {
        URL_SAFE_NO_PAD.encode(self.key.sign(msg).to_bytes())
    }

    /// `clem` on this instance becomes `clem@aragonite`.
    pub fn handle(&self, username: &str) -> String {
        format!("{username}@{}", self.name)
    }
}

#[cfg(unix)]
pub(crate) fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .with_context(|| format!("creating {}", path.display()))?;
    f.write_all(data)?;
    Ok(())
}

#[cfg(not(unix))]
pub(crate) fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    if path.exists() {
        bail!("{} already exists", path.display());
    }
    std::fs::write(path, data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_names() {
        for ok in ["aragonite", "my-place", "a1"] {
            assert!(valid_instance_name(ok), "{ok}");
        }
        for bad in [
            "",
            "a",
            "Aragonite",
            "-x",
            "x-",
            "a.b",
            "a@b",
            &"x".repeat(33),
        ] {
            assert!(!valid_instance_name(bad), "{bad}");
        }
    }

    #[test]
    fn key_round_trips_and_signs() {
        let dir = std::env::temp_dir().join(format!("fenix-id-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("instance.key");
        let id = Identity::generate("aragonite").unwrap();
        id.save(&file).unwrap();
        let back = Identity::load("aragonite", &file).unwrap();
        assert_eq!(id.public_key_b64(), back.public_key_b64());
        assert_eq!(id.handle("clem"), "clem@aragonite");
        let sig = back.sign(b"hello");
        let sig =
            ed25519_dalek::Signature::from_slice(&URL_SAFE_NO_PAD.decode(sig).unwrap()).unwrap();
        id.public_key().verify_strict(b"hello", &sig).unwrap();
        assert!(id.save(&file).is_err(), "never overwrites an existing key");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
