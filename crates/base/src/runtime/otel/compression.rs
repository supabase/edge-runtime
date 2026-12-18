//! Request body compression for OTLP/HTTP exporters.
//!
//! `opentelemetry-otlp` 0.27 only honors the `OTEL_EXPORTER_OTLP_COMPRESSION`
//! family of env vars for gRPC; the HTTP exporter ignores them. This module
//! provides an [`HttpClient`] wrapper that applies the setting itself.
//!
//! Resolution follows the OpenTelemetry specification: the signal-specific
//! variable (`OTEL_EXPORTER_OTLP_{TRACES,METRICS,LOGS}_COMPRESSION`) takes
//! precedence over `OTEL_EXPORTER_OTLP_COMPRESSION`. An unset or empty value
//! falls through to the next level, `none` disables compression, and `gzip`
//! enables it. Any other value is rejected.

use std::env;
use std::io::Write;

use deno::deno_telemetry::OtelSignal;
use deno_core::anyhow;
use deno_core::anyhow::bail;
use flate2::write::GzEncoder;
use flate2::Compression as GzLevel;
use opentelemetry_http::Bytes;
use opentelemetry_http::HttpClient;
use opentelemetry_http::HttpError;
use opentelemetry_http::Request;
use opentelemetry_http::Response;

const GENERIC_VAR: &str = "OTEL_EXPORTER_OTLP_COMPRESSION";

fn signal_env_var(signal: OtelSignal) -> &'static str {
  match signal {
    OtelSignal::Traces => "OTEL_EXPORTER_OTLP_TRACES_COMPRESSION",
    OtelSignal::Metrics => "OTEL_EXPORTER_OTLP_METRICS_COMPRESSION",
    OtelSignal::Logs => "OTEL_EXPORTER_OTLP_LOGS_COMPRESSION",
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
  None,
  Gzip,
}

impl Compression {
  /// Resolves the compression setting for `signal` from the environment.
  pub fn from_env(signal: OtelSignal) -> anyhow::Result<Self> {
    Self::resolve(signal, |name| env::var(name).ok())
  }

  fn resolve(
    signal: OtelSignal,
    get: impl Fn(&str) -> Option<String>,
  ) -> anyhow::Result<Self> {
    for name in [signal_env_var(signal), GENERIC_VAR] {
      let Some(value) = get(name).filter(|v| !v.trim().is_empty()) else {
        continue;
      };
      return match value.trim().to_ascii_lowercase().as_str() {
        "gzip" => Ok(Self::Gzip),
        "none" => Ok(Self::None),
        _ => bail!(
          "Env var {} specifies an unsupported compression: {}",
          name,
          value
        ),
      };
    }

    Ok(Self::None)
  }
}

/// Wraps an [`HttpClient`], compressing request bodies per [`Compression`].
#[derive(Debug, Clone)]
pub struct CompressingClient<C> {
  inner: C,
  compression: Compression,
}

impl<C> CompressingClient<C> {
  pub fn new(inner: C, compression: Compression) -> Self {
    Self { inner, compression }
  }

  /// Wraps `inner` using the compression configured in the environment for
  /// `signal`.
  pub fn from_env(inner: C, signal: OtelSignal) -> anyhow::Result<Self> {
    Ok(Self::new(inner, Compression::from_env(signal)?))
  }
}

fn compress_request(
  request: Request<Vec<u8>>,
  compression: Compression,
) -> Result<Request<Vec<u8>>, HttpError> {
  match compression {
    Compression::None => Ok(request),
    Compression::Gzip => {
      let (mut parts, body) = request.into_parts();
      let mut encoder = GzEncoder::new(Vec::new(), GzLevel::default());

      encoder.write_all(&body)?;
      parts
        .headers
        .insert(http::header::CONTENT_ENCODING, "gzip".parse()?);

      Ok(Request::from_parts(parts, encoder.finish()?))
    }
  }
}

#[async_trait::async_trait]
impl<C: HttpClient> HttpClient for CompressingClient<C> {
  async fn send(
    &self,
    request: Request<Vec<u8>>,
  ) -> Result<Response<Bytes>, HttpError> {
    self
      .inner
      .send(compress_request(request, self.compression)?)
      .await
  }
}

#[cfg(test)]
mod tests {
  use std::collections::HashMap;
  use std::io::Read;

  use flate2::read::GzDecoder;

  use super::*;

  fn resolve(
    signal: OtelSignal,
    vars: &[(&str, &str)],
  ) -> anyhow::Result<Compression> {
    let vars = vars
      .iter()
      .map(|(k, v)| (k.to_string(), v.to_string()))
      .collect::<HashMap<_, _>>();

    Compression::resolve(signal, |name| vars.get(name).cloned())
  }

  #[test]
  fn resolve_precedence() {
    assert_eq!(resolve(OtelSignal::Traces, &[]).unwrap(), Compression::None);
    assert_eq!(
      resolve(OtelSignal::Traces, &[(GENERIC_VAR, "gzip")]).unwrap(),
      Compression::Gzip
    );
    assert_eq!(
      resolve(OtelSignal::Logs, &[(GENERIC_VAR, "")]).unwrap(),
      Compression::None
    );

    // signal-specific wins over generic, in both directions
    let vars = [
      (GENERIC_VAR, "gzip"),
      ("OTEL_EXPORTER_OTLP_METRICS_COMPRESSION", "none"),
    ];
    assert_eq!(
      resolve(OtelSignal::Metrics, &vars).unwrap(),
      Compression::None
    );
    assert_eq!(
      resolve(OtelSignal::Traces, &vars).unwrap(),
      Compression::Gzip
    );

    // an empty signal-specific value falls through to the generic one
    let vars = [
      (GENERIC_VAR, "gzip"),
      ("OTEL_EXPORTER_OTLP_LOGS_COMPRESSION", ""),
    ];
    assert_eq!(resolve(OtelSignal::Logs, &vars).unwrap(), Compression::Gzip);
  }

  #[test]
  fn resolve_rejects_unsupported() {
    let err =
      resolve(OtelSignal::Traces, &[(GENERIC_VAR, "zstd")]).unwrap_err();
    assert!(err.to_string().contains("unsupported compression: zstd"));
  }

  #[test]
  fn gzip_round_trip() {
    let body = b"hello otlp ".repeat(100);
    let request = Request::builder()
      .method("POST")
      .uri("http://localhost:4318/v1/traces")
      .body(body.clone())
      .unwrap();

    let compressed = compress_request(request, Compression::Gzip).unwrap();
    assert_eq!(
      compressed
        .headers()
        .get(http::header::CONTENT_ENCODING)
        .unwrap(),
      "gzip"
    );

    let mut decoded = Vec::new();
    GzDecoder::new(compressed.body().as_slice())
      .read_to_end(&mut decoded)
      .unwrap();
    assert_eq!(decoded, body);
  }

  #[test]
  fn none_leaves_request_untouched() {
    let request = Request::builder()
      .uri("http://localhost:4318/v1/traces")
      .body(b"abc".to_vec())
      .unwrap();

    let out = compress_request(request, Compression::None).unwrap();
    assert!(out.headers().get(http::header::CONTENT_ENCODING).is_none());
    assert_eq!(out.body(), b"abc");
  }
}
