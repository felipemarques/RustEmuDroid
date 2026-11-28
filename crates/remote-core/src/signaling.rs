//! The signaling channel: a WebSocket over TLS 1.3 in which both sides show
//! a certificate. The client knows the host's certificate by its fingerprint
//! (from the pairing link or a saved host) and refuses any other; the host
//! takes any certificate during the handshake and then admits only paired
//! fingerprints, or a new one that brings the pairing secret. The session's
//! offer and answer, and with them the fingerprints of the media session's
//! DTLS certificates, travel only on this channel.
use crate::{
    identity::{Fingerprint, Identity},
    pairing::{self, PairError, PairingWindow},
    proto::{Join, PROTOCOL, RefusedReason, Signal},
};
use futures_util::{SinkExt, StreamExt};
use rustls::{
    DigitallySignedStruct, DistinguishedName, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{CryptoProvider, WebPkiSupportedAlgorithms},
    pki_types::{CertificateDer, ServerName, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};
use std::{fmt, io, net::SocketAddr, sync::Arc, time::Duration, time::SystemTime};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpStream,
};
pub use tokio_rustls::TlsAcceptor;
use tokio_rustls::TlsConnector;
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        Message as WsMessage,
        handshake::server::{ErrorResponse, Request, Response},
        http::StatusCode,
    },
};

/// The path of the WebSocket.
pub const PATH: &str = "/remote/v1";
/// The name the client puts in the TLS handshake; certificates are checked
/// by fingerprint, never by name.
const SERVER_NAME: &str = "rustemudroid.invalid";
/// Largest signaling message (an offer is a few kilobytes).
const MAX_MESSAGE: usize = 64 * 1024;
/// A handshake that takes longer is dropped.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub enum SignalError {
    Io(io::Error),
    Tls(String),
    WebSocket(String),
    /// The other side sent something that is not a signal.
    Garbled,
    /// The host's certificate is not the pinned one.
    WrongHost,
    Timeout,
    Closed,
}

impl fmt::Display for SignalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "network: {e}"),
            Self::Tls(e) => write!(f, "TLS: {e}"),
            Self::WebSocket(e) => write!(f, "WebSocket: {e}"),
            Self::Garbled => f.write_str("the other side sent an unreadable message"),
            Self::WrongHost => f.write_str("the host's certificate is not the expected one"),
            Self::Timeout => f.write_str("the other side did not answer in time"),
            Self::Closed => f.write_str("the connection closed"),
        }
    }
}

impl std::error::Error for SignalError {}

impl From<io::Error> for SignalError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn algorithms() -> WebPkiSupportedAlgorithms {
    rustls::crypto::ring::default_provider().signature_verification_algorithms
}

/// Accepts exactly one server certificate, by fingerprint.
#[derive(Debug)]
struct PinnedHost {
    expected: Fingerprint,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedHost {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if Fingerprint::of(end_entity) == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // Only TLS 1.3 is offered.
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls13RequiredForQuic,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// Wants a client certificate and checks that the client holds its key;
/// which certificates are welcome is decided after the handshake.
#[derive(Debug)]
struct AnyClient {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ClientCertVerifier for AnyClient {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls13RequiredForQuic,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

/// The host's TLS settings: its certificate, TLS 1.3 only, a client
/// certificate required.
pub fn host_tls(identity: &Identity) -> Result<TlsAcceptor, SignalError> {
    let config = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| SignalError::Tls(e.to_string()))?
        .with_client_cert_verifier(Arc::new(AnyClient {
            algorithms: algorithms(),
        }))
        .with_single_cert(vec![identity.certificate()], identity.private_key())
        .map_err(|e| SignalError::Tls(e.to_string()))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

/// The client's TLS settings: its own certificate and the host's pinned.
pub fn client_tls(identity: &Identity, host: Fingerprint) -> Result<TlsConnector, SignalError> {
    let config = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| SignalError::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedHost {
            expected: host,
            algorithms: algorithms(),
        }))
        .with_client_auth_cert(vec![identity.certificate()], identity.private_key())
        .map_err(|e| SignalError::Tls(e.to_string()))?;
    Ok(TlsConnector::from(Arc::new(config)))
}

/// A signaling connection after both handshakes.
pub struct Connection<S> {
    socket: WebSocketStream<S>,
    /// The fingerprint of the certificate the other side showed.
    pub peer: Fingerprint,
    pub peer_address: SocketAddr,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Connection<S> {
    pub async fn send(&mut self, signal: &Signal) -> Result<(), SignalError> {
        self.socket
            .send(WsMessage::Binary(signal.to_bytes().into()))
            .await
            .map_err(|e| SignalError::WebSocket(e.to_string()))
    }

    /// The next signal; `Err(Closed)` when the other side is gone.
    pub async fn recv(&mut self) -> Result<Signal, SignalError> {
        loop {
            match self.socket.next().await {
                None => return Err(SignalError::Closed),
                Some(Err(e)) => return Err(SignalError::WebSocket(e.to_string())),
                Some(Ok(WsMessage::Binary(bytes))) => {
                    return Signal::from_bytes(&bytes).map_err(|_| SignalError::Garbled);
                }
                Some(Ok(WsMessage::Close(_))) => return Err(SignalError::Closed),
                Some(Ok(WsMessage::Text(_))) => return Err(SignalError::Garbled),
                Some(Ok(_)) => continue,
            }
        }
    }

    /// The next signal, or `Err(Timeout)` after `limit`.
    pub async fn recv_within(&mut self, limit: Duration) -> Result<Signal, SignalError> {
        tokio::time::timeout(limit, self.recv())
            .await
            .unwrap_or(Err(SignalError::Timeout))
    }

    pub async fn close(&mut self) {
        let _ = self.socket.close(None).await;
    }
}

fn ws_config() -> tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
    tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_MESSAGE))
        .max_frame_size(Some(MAX_MESSAGE))
}

pub type HostConnection = Connection<tokio_rustls::server::TlsStream<TcpStream>>;
pub type ClientConnection = Connection<tokio_rustls::client::TlsStream<TcpStream>>;

/// The host side of a new TCP connection: TLS, then the WebSocket on
/// [`PATH`]. Gives up after [`HANDSHAKE_TIMEOUT`].
pub async fn accept(
    tls: &TlsAcceptor,
    stream: TcpStream,
    peer_address: SocketAddr,
) -> Result<HostConnection, SignalError> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let _ = stream.set_nodelay(true);
        let stream = tls
            .accept(stream)
            .await
            .map_err(|e| SignalError::Tls(e.to_string()))?;
        let peer = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|certs| certs.first())
            .map(|cert| Fingerprint::of(cert))
            .ok_or_else(|| SignalError::Tls("no client certificate".into()))?;
        let check_path = |request: &Request, response: Response| {
            if request.uri().path() == PATH {
                Ok(response)
            } else {
                let mut refusal = ErrorResponse::new(None);
                *refusal.status_mut() = StatusCode::NOT_FOUND;
                Err(refusal)
            }
        };
        let socket =
            tokio_tungstenite::accept_hdr_async_with_config(stream, check_path, Some(ws_config()))
                .await
                .map_err(|e| SignalError::WebSocket(e.to_string()))?;
        Ok(Connection {
            socket,
            peer,
            peer_address,
        })
    })
    .await
    .unwrap_or(Err(SignalError::Timeout))
}

/// The client side: connects to `address`, checks that the host shows the
/// certificate `host`, and opens the WebSocket.
pub async fn connect(
    identity: &Identity,
    address: SocketAddr,
    host: Fingerprint,
) -> Result<ClientConnection, SignalError> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
        let stream = TcpStream::connect(address).await?;
        let _ = stream.set_nodelay(true);
        let name = ServerName::try_from(SERVER_NAME).unwrap().to_owned();
        let stream = client_tls(identity, host)?
            .connect(name, stream)
            .await
            .map_err(|e| {
                if e.to_string().contains("ApplicationVerificationFailure") {
                    SignalError::WrongHost
                } else {
                    SignalError::Tls(e.to_string())
                }
            })?;
        let url = format!("wss://{SERVER_NAME}{PATH}");
        let (socket, _) =
            tokio_tungstenite::client_async_with_config(url, stream, Some(ws_config()))
                .await
                .map_err(|e| SignalError::WebSocket(e.to_string()))?;
        Ok(Connection {
            socket,
            peer: host,
            peer_address: address,
        })
    })
    .await
    .unwrap_or(Err(SignalError::Timeout))
}

/// What the host knows about a paired device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub fingerprint: Fingerprint,
    /// The device came in with the pairing secret just now.
    pub newly_paired: bool,
}

/// Decides on a client's [`Join`]: a paired fingerprint comes in; a new one
/// comes in only with the secret of the open pairing window.
pub fn admit(
    join: &Join,
    peer: Fingerprint,
    paired: impl Fn(&Fingerprint) -> bool,
    window: &mut Option<PairingWindow>,
    now: SystemTime,
) -> Result<Admitted, RefusedReason> {
    if join.protocol != PROTOCOL {
        return Err(RefusedReason::Protocol);
    }
    if paired(&peer) {
        return Ok(Admitted {
            fingerprint: peer,
            newly_paired: false,
        });
    }
    let Some(secret) = &join.secret else {
        return Err(RefusedReason::NotPaired);
    };
    match pairing::redeem(window, secret, now) {
        Ok(()) => Ok(Admitted {
            fingerprint: peer,
            newly_paired: true,
        }),
        Err(PairError::TooManyAttempts) => Err(RefusedReason::TooManyAttempts),
        Err(PairError::Closed) => Err(RefusedReason::NotPaired),
        Err(_) => Err(RefusedReason::PairingFailed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{SignalBody, Welcome};
    use tokio::net::TcpListener;

    fn join(secret: Option<[u8; 16]>) -> Join {
        Join {
            protocol: PROTOCOL,
            name: "Laptop".into(),
            secret: secret.map(|s| s.to_vec()),
        }
    }

    #[test]
    fn admission_follows_the_paired_list_and_the_window() {
        let now = SystemTime::now();
        let known = Fingerprint::of(b"known");
        let stranger = Fingerprint::of(b"stranger");
        let paired = |fp: &Fingerprint| *fp == known;
        let mut window = Some(PairingWindow::with_secret([3; 16], now));
        assert_eq!(
            admit(&join(None), known, paired, &mut window, now),
            Ok(Admitted {
                fingerprint: known,
                newly_paired: false
            })
        );
        assert_eq!(
            admit(&join(None), stranger, paired, &mut window, now),
            Err(RefusedReason::NotPaired)
        );
        assert_eq!(
            admit(&join(Some([4; 16])), stranger, paired, &mut window, now),
            Err(RefusedReason::PairingFailed)
        );
        let later = now + Duration::from_secs(1);
        assert_eq!(
            admit(&join(Some([3; 16])), stranger, paired, &mut window, later),
            Ok(Admitted {
                fingerprint: stranger,
                newly_paired: true
            })
        );
        // Used: the window is gone.
        assert!(window.is_none());
        let other = Fingerprint::of(b"other");
        assert_eq!(
            admit(&join(Some([3; 16])), other, paired, &mut window, later),
            Err(RefusedReason::NotPaired)
        );
        let mut old = join(None);
        old.protocol = 0;
        assert_eq!(
            admit(&old, known, paired, &mut window, now),
            Err(RefusedReason::Protocol)
        );
    }

    async fn host_on_loopback() -> (TcpListener, SocketAddr) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        (listener, address)
    }

    #[tokio::test]
    async fn both_sides_see_each_others_certificate() {
        let host = Identity::generate("Host").unwrap();
        let client = Identity::generate("Client").unwrap();
        let (listener, address) = host_on_loopback().await;
        let tls = host_tls(&host).unwrap();
        let server = tokio::spawn(async move {
            let (stream, peer) = listener.accept().await.unwrap();
            let mut connection = accept(&tls, stream, peer).await.unwrap();
            let signal = connection.recv().await.unwrap();
            connection
                .send(&Signal::new(SignalBody::Welcome(Welcome {
                    device_id: connection.peer.short_id(),
                    host_name: "Host".into(),
                    can_control: true,
                })))
                .await
                .unwrap();
            (connection.peer, signal)
        });
        let mut connection = connect(&client, address, host.fingerprint()).await.unwrap();
        let hello = Signal::new(SignalBody::Join(join(None)));
        connection.send(&hello).await.unwrap();
        let welcome = connection.recv().await.unwrap();
        let (seen, received) = server.await.unwrap();
        assert_eq!(seen, client.fingerprint());
        assert_eq!(received, hello);
        assert!(matches!(
            welcome.body,
            Some(SignalBody::Welcome(Welcome { device_id, .. })) if device_id == client.fingerprint().short_id()
        ));
    }

    #[tokio::test]
    async fn a_host_with_another_certificate_is_refused() {
        let host = Identity::generate("Host").unwrap();
        let impostor = Identity::generate("Impostor").unwrap();
        let client = Identity::generate("Client").unwrap();
        let (listener, address) = host_on_loopback().await;
        let tls = host_tls(&impostor).unwrap();
        tokio::spawn(async move {
            let (stream, peer) = listener.accept().await.unwrap();
            let _ = accept(&tls, stream, peer).await;
        });
        let result = connect(&client, address, host.fingerprint()).await;
        assert!(
            matches!(result, Err(SignalError::WrongHost)),
            "{:?}",
            result.err()
        );
    }

    #[tokio::test]
    async fn a_client_without_a_certificate_gets_nowhere() {
        let host = Identity::generate("Host").unwrap();
        let (listener, address) = host_on_loopback().await;
        let tls = host_tls(&host).unwrap();
        let server = tokio::spawn(async move {
            let (stream, peer) = listener.accept().await.unwrap();
            accept(&tls, stream, peer).await.err()
        });
        // A TLS client that shows no certificate of its own.
        let config = rustls::ClientConfig::builder_with_provider(provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedHost {
                expected: host.fingerprint(),
                algorithms: algorithms(),
            }))
            .with_no_client_auth();
        let stream = TcpStream::connect(address).await.unwrap();
        let name = ServerName::try_from(SERVER_NAME).unwrap().to_owned();
        let attempt = async {
            let stream = TlsConnector::from(Arc::new(config))
                .connect(name, stream)
                .await?;
            let url = format!("wss://{SERVER_NAME}{PATH}");
            tokio_tungstenite::client_async(url, stream)
                .await
                .map_err(io::Error::other)?;
            Ok::<_, io::Error>(())
        };
        assert!(attempt.await.is_err());
        assert!(server.await.unwrap().is_some());
    }

    #[tokio::test]
    async fn another_path_is_not_found() {
        let host = Identity::generate("Host").unwrap();
        let client = Identity::generate("Client").unwrap();
        let (listener, address) = host_on_loopback().await;
        let tls = host_tls(&host).unwrap();
        let server = tokio::spawn(async move {
            let (stream, peer) = listener.accept().await.unwrap();
            accept(&tls, stream, peer).await.err()
        });
        let stream = TcpStream::connect(address).await.unwrap();
        let name = ServerName::try_from(SERVER_NAME).unwrap().to_owned();
        let stream = client_tls(&client, host.fingerprint())
            .unwrap()
            .connect(name, stream)
            .await
            .unwrap();
        let url = format!("wss://{SERVER_NAME}/other");
        assert!(tokio_tungstenite::client_async(url, stream).await.is_err());
        assert!(server.await.unwrap().is_some());
    }
}
