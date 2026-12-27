//! The certificates of encrypted connections.

use serde::{Deserialize, Serialize};

use crate::checks::require;

/// What a connection needs. All in PEM, and empty when not used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trust {
    /// Signs the certificate of the server. Without it, the usual public ones are trusted.
    pub authority: String,
    /// Shows to the server who the device is, with its private key.
    pub certificate: String,
    pub key: String,
}

const LONGEST: usize = 8192;

impl Trust {
    pub(crate) fn new(authority: &str, certificate: &str, key: Option<&str>) -> Self {
        let key = key.unwrap_or_default().into();
        Self { authority: authority.into(), certificate: certificate.into(), key }
    }

    /// `name`: of the settings at fault.
    pub(crate) fn check(&self, name: &str) -> Result<(), String> {
        let pem = |text: &str, kind: &str| {
            let complete = text.contains("-----BEGIN ") && text.contains(&format!("{kind}-----"));
            text.is_empty() || (complete && text.len() <= LONGEST && !text.contains('\0'))
        };
        require(pem(&self.authority, "CERTIFICATE"), &format!("{name}.authority: not a certificate"))?;
        require(pem(&self.certificate, "CERTIFICATE"), &format!("{name}.certificate: not a certificate"))?;
        require(pem(&self.key, "PRIVATE KEY"), &format!("{name}.certificate_key: not a private key"))?;
        let both = self.certificate.is_empty() || !self.key.is_empty();
        require(both, &format!("{name}.certificate_key: missing"))
    }
}
