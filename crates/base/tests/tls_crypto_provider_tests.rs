//! The rustls crypto provider is process-wide and can only be installed once,
//! so these tests live in their own binary, apart from `integration_tests`
//! (which runs with the default, ring).

use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use base::utils::test_utils::TestBedBuilder;
use base::utils::tls::CryptoProviderKind;
use deno::deno_tls::rustls;
use http_v02::StatusCode;
use hyper_v014::body::to_bytes;
use hyper_v014::Body;
use rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::ServerName;
use rustls::ClientConfig;
use rustls::ClientConnection;
use rustls::RootCertStore;
use rustls::ServerConfig;
use rustls::ServerConnection;
use rustls::StreamOwned;

const TLS_LOCALHOST_ROOT_CA: &[u8] =
  include_bytes!("./fixture/tls/root-ca.pem");
const TLS_LOCALHOST_CERT: &[u8] = include_bytes!("./fixture/tls/localhost.pem");
const TLS_LOCALHOST_KEY: &[u8] =
  include_bytes!("./fixture/tls/localhost-key.pem");

/// Starts a TLS 1.3 server on a background thread that only accepts hybrid
/// post-quantum key exchange and answers each request with the name of the
/// negotiated group. Returns its port.
fn start_post_quantum_only_server() -> u16 {
  let certs = rustls_pemfile::certs(&mut BufReader::new(TLS_LOCALHOST_CERT))
    .collect::<Result<Vec<_>, _>>()
    .unwrap();
  let key = rustls_pemfile::private_key(&mut BufReader::new(TLS_LOCALHOST_KEY))
    .unwrap()
    .unwrap();
  let provider = CryptoProvider {
    kx_groups: vec![X25519MLKEM768],
    ..CryptoProviderKind::AwsLcRs.provider()
  };
  let config = Arc::new(
    ServerConfig::builder_with_provider(Arc::new(provider))
      .with_protocol_versions(&[&rustls::version::TLS13])
      .unwrap()
      .with_no_client_auth()
      .with_single_cert(certs, key)
      .unwrap(),
  );

  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let port = listener.local_addr().unwrap().port();

  std::thread::spawn(move || {
    for sock in listener.incoming().flatten() {
      let conn = ServerConnection::new(config.clone()).unwrap();
      let mut tls = StreamOwned::new(conn, sock);
      // Clients that can't do X25519MLKEM768 fail the handshake here.
      let _ = respond_with_key_exchange_group(&mut tls);
    }
  });

  port
}

fn respond_with_key_exchange_group(
  tls: &mut StreamOwned<ServerConnection, TcpStream>,
) -> std::io::Result<()> {
  let mut req = Vec::new();
  let mut buf = [0; 1024];
  while !req.windows(4).any(|w| w == b"\r\n\r\n") {
    let n = tls.read(&mut buf)?;
    if n == 0 {
      return Ok(());
    }
    req.extend_from_slice(&buf[..n]);
  }

  let group = format!(
    "{:?}",
    tls.conn.negotiated_key_exchange_group().unwrap().name()
  );
  write!(
    tls,
    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
    group.len(),
    group
  )?;
  tls.conn.send_close_notify();
  tls.flush()
}

#[tokio::test]
async fn fetch_negotiates_hybrid_post_quantum_key_exchange_with_aws_lc_rs() {
  CryptoProviderKind::AwsLcRs
    .install_default()
    .expect("no other test in this binary installs a provider");

  let port = start_post_quantum_only_server();
  let tb = TestBedBuilder::new("./test_cases/main").build().await;

  let mut res = tb
    .request(|b| {
      b.uri("/tls-key-exchange")
        .method("POST")
        .header("x-port", port)
        .body(Body::from(TLS_LOCALHOST_ROOT_CA))
        .context("can't make request")
    })
    .await
    .unwrap();

  let status = res.status();
  let body = to_bytes(res.body_mut()).await.unwrap();
  assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
  assert_eq!(body, "X25519MLKEM768");

  tb.exit(Duration::from_secs(10)).await;
}

#[test]
fn ring_cannot_negotiate_with_post_quantum_only_server() {
  let port = start_post_quantum_only_server();

  let mut roots = RootCertStore::empty();
  for cert in rustls_pemfile::certs(&mut BufReader::new(TLS_LOCALHOST_ROOT_CA))
  {
    roots.add(cert.unwrap()).unwrap();
  }
  let config = ClientConfig::builder_with_provider(Arc::new(
    CryptoProviderKind::Ring.provider(),
  ))
  .with_safe_default_protocol_versions()
  .unwrap()
  .with_root_certificates(roots)
  .with_no_client_auth();

  let conn = ClientConnection::new(
    Arc::new(config),
    ServerName::try_from("localhost").unwrap(),
  )
  .unwrap();
  let sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
  let mut tls = StreamOwned::new(conn, sock);

  let err = tls
    .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
    .and_then(|_| tls.read_to_end(&mut Vec::new()))
    .unwrap_err();
  assert!(
    err.to_string().contains("HandshakeFailure"),
    "unexpected error: {err}"
  );
}
