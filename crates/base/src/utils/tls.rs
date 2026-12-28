use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use deno::deno_tls::rustls;
use rustls::crypto::CryptoProvider;

/// The rustls crypto provider: the backend for key exchange, cipher suites
/// and certificate signature verification on every TLS connection configured
/// through rustls 0.23 in this process.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CryptoProviderKind {
  /// Classical key exchange only (X25519, P-256, P-384). This is what every
  /// build before aws-lc-rs was added used.
  #[default]
  Ring,
  /// Offers hybrid post-quantum X25519MLKEM768 first, then the classical
  /// groups.
  AwsLcRs,
}

#[derive(Debug, thiserror::Error)]
#[error(
  "invalid TLS crypto provider {0:?}: expected \"ring\" or \"aws-lc-rs\""
)]
pub struct InvalidCryptoProvider(String);

impl CryptoProviderKind {
  pub fn provider(self) -> CryptoProvider {
    match self {
      Self::Ring => rustls::crypto::ring::default_provider(),
      Self::AwsLcRs => rustls::crypto::aws_lc_rs::default_provider(),
    }
  }

  /// Installs this provider as the process-wide default. Fails, returning the
  /// installed one, if a default was already installed.
  pub fn install_default(self) -> Result<(), Arc<CryptoProvider>> {
    self.provider().install_default()
  }
}

impl FromStr for CryptoProviderKind {
  type Err = InvalidCryptoProvider;

  fn from_str(s: &str) -> Result<Self, Self::Err> {
    match s.to_ascii_lowercase().as_str() {
      "ring" => Ok(Self::Ring),
      "aws-lc-rs" | "aws_lc_rs" => Ok(Self::AwsLcRs),
      _ => Err(InvalidCryptoProvider(s.into())),
    }
  }
}

impl fmt::Display for CryptoProviderKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Ring => "ring",
      Self::AwsLcRs => "aws-lc-rs",
    })
  }
}

/// rustls is built with both ring (which rustls-tokio-stream and reqwest
/// require) and aws-lc-rs, so it can't choose a default provider on its own,
/// and `ClientConfig::builder()` / `ServerConfig::builder()` panic until one
/// is installed. The CLI installs the one its configuration names at startup;
/// this is the fallback for embedders that don't install one themselves.
pub fn ensure_default_crypto_provider() {
  if CryptoProvider::get_default().is_none() {
    // Losing a race to another installer is fine.
    let _ = CryptoProviderKind::default().install_default();
  }
}

#[cfg(test)]
mod tests {
  use rustls::NamedGroup;

  use super::*;

  fn kx_group_names(kind: CryptoProviderKind) -> Vec<NamedGroup> {
    kind.provider().kx_groups.iter().map(|g| g.name()).collect()
  }

  #[test]
  fn parses_provider_names() {
    assert_eq!(
      "ring".parse::<CryptoProviderKind>().unwrap(),
      CryptoProviderKind::Ring
    );
    assert_eq!(
      "aws-lc-rs".parse::<CryptoProviderKind>().unwrap(),
      CryptoProviderKind::AwsLcRs
    );
    assert_eq!(
      "AWS_LC_RS".parse::<CryptoProviderKind>().unwrap(),
      CryptoProviderKind::AwsLcRs
    );
    assert!("openssl".parse::<CryptoProviderKind>().is_err());
  }

  #[test]
  fn ring_offers_only_classical_groups() {
    assert_eq!(
      kx_group_names(CryptoProviderKind::Ring),
      [
        NamedGroup::X25519,
        NamedGroup::secp256r1,
        NamedGroup::secp384r1
      ]
    );
  }

  #[test]
  fn aws_lc_rs_prefers_hybrid_post_quantum() {
    // The client only sends a key share for the first group (plus X25519 when
    // that group is a hybrid), so X25519MLKEM768 has to come first or servers
    // will settle on classical X25519.
    assert_eq!(
      kx_group_names(CryptoProviderKind::AwsLcRs),
      [
        NamedGroup::X25519MLKEM768,
        NamedGroup::X25519,
        NamedGroup::secp256r1,
        NamedGroup::secp384r1,
      ]
    );
  }
}
