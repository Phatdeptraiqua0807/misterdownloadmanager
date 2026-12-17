//! #816: a failed request says what kind of failure it was (`mdm_engine::fault`), from real
//! connections to servers on this computer: refused, an HTTP status, a secure connection that
//! isn't one, no answer in time, an answer cut short, a name that isn't found (asked of a DNS
//! server here, `support/fake_dns.rs`); and MDM's own requests go through the proxy Options sets.

use std::time::Duration;

use mdm_engine::fault::{Fault, of_http};
use mdm_engine::{Dns, DnsChoice, Options, Proxy, http_client};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[path = "support/fake_dns.rs"]
mod support;
use support::{fake_dns, silent_dns};

/// A server on this computer that answers every connection with `answer` (after reading the
/// request), then closes it; None: it reads and never answers. Its port.
async fn serve(answer: Option<&'static [u8]>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                match answer {
                    Some(a) => {
                        let _ = s.write_all(a).await;
                        let _ = s.shutdown().await;
                    }
                    None => tokio::time::sleep(Duration::from_secs(30)).await,
                }
            });
        }
    });
    port
}

/// A port that refuses every connection, kept so until the test ends (drop it then).
///
/// A port bound and let go at once is free for anything to take before the request comes
/// (another program's server, or the request's own connection, whose source port the system may
/// pick), and the answer is then that one's. A socket bound to it but never listening keeps it,
/// but macOS drops a connection to such a socket without answering (it times out); Linux and
/// Windows refuse it. So the port is the local end of a connection made here instead: in use,
/// so nothing can bind it or pick it as a source port, and connected elsewhere, so a connection
/// to it matches no socket at all and every system refuses it (a reset).
struct Closed {
    port: u16,
    _held: (
        std::net::TcpListener,
        std::net::TcpStream,
        std::net::TcpStream,
    ),
}

fn closed_port() -> Closed {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let near = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (far, _) = listener.accept().unwrap();
    Closed {
        port: near.local_addr().unwrap().port(),
        _held: (listener, near, far),
    }
}

/// Windows answers a connection to a port nothing listens on after about 2 s of trying.
fn opts() -> Options {
    Options {
        connect_timeout: Duration::from_secs(10),
        ..Options::default()
    }
}

/// The failure of a GET of `url` (its body read whole, the status checked), by kind.
async fn fault_of(url: &str, opts: &Options) -> Fault {
    let url: url::Url = url.parse().unwrap();
    let client = http_client(opts, &url).unwrap();
    let res = async {
        client
            .get(url.clone())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    }
    .await;
    of_http(&res.expect_err("the request fails"))
}

#[tokio::test]
async fn refused() {
    let closed = closed_port();
    let port = closed.port;
    let got = fault_of(&format!("http://127.0.0.1:{port}/"), &opts()).await;
    assert_eq!(got, Fault::Refused);
}

#[tokio::test]
async fn rate_limited() {
    let port = serve(Some(
        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    ))
    .await;
    let got = fault_of(&format!("http://127.0.0.1:{port}/"), &opts()).await;
    assert_eq!(got, Fault::Status(403));
}

/// A server that answers a secure connection in plain HTTP: the handshake fails, as it does
/// against a filter that isn't the server.
#[tokio::test]
async fn not_a_secure_connection() {
    let port = serve(Some(
        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    ))
    .await;
    let got = fault_of(&format!("https://127.0.0.1:{port}/"), &opts()).await;
    assert_eq!(got, Fault::Secure);
}

#[tokio::test]
async fn no_answer_in_time() {
    let port = serve(None).await;
    let opts = Options {
        read_timeout: Duration::from_millis(500),
        ..opts()
    };
    let got = fault_of(&format!("http://127.0.0.1:{port}/"), &opts).await;
    assert_eq!(got, Fault::TimedOut);
}

#[tokio::test]
async fn cut_short() {
    let port = serve(Some(
        b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nonly a part",
    ))
    .await;
    let got = fault_of(&format!("http://127.0.0.1:{port}/"), &opts()).await;
    assert_eq!(got, Fault::CutShort);
}

/// Options with the DNS at `dns` (`support/fake_dns.rs`) answering every name: the lookups
/// below never reach the system's DNS or the network.
fn asking(dns: std::net::SocketAddr, opts: Options) -> Options {
    Options {
        dns: DnsChoice {
            dns: Dns::Plain(vec![dns]),
            fallback: false,
            label: "the test DNS".into(),
        },
        ..opts
    }
}

/// A DNS that answers "no such name" (NXDOMAIN). Asked of the system's DNS, a `.invalid` name
/// depended on the runner's resolver: macOS's took longer than the connect timeout to give up
/// now and then, which made a timeout of it. Not `.invalid` here: hickory answers those itself
/// (RFC 6761) without asking the DNS.
#[tokio::test]
async fn no_such_host() {
    let dns = fake_dns().await;
    let got = fault_of("http://no-such-host.test/", &asking(dns.addr, opts())).await;
    assert_eq!(got, Fault::NoSuchHost);
    // The test DNS said so, not the system's.
    let asked = dns.asked.lock().unwrap();
    assert!(asked.iter().any(|n| n == "no-such-host.test"), "{asked:?}");
}

/// A DNS that never answers: the name isn't found, it is not a server that didn't answer (the
/// server was never asked). The connect timeout covers the lookup too; before, it ran out first
/// and called it `TimedOut`.
#[tokio::test]
async fn a_dns_that_never_answers_is_no_such_host() {
    let dns = silent_dns().await;
    // The lookup has nine tenths of it, the rest is the margin between the two: 1 s left a
    // busy runner 0.1 s, and now and then the DNS wasn't even asked in its 0.9 s.
    let opts = Options {
        connect_timeout: Duration::from_secs(5),
        ..opts()
    };
    let got = fault_of("http://no-such-host.test/", &asking(dns.addr, opts)).await;
    assert_eq!(got, Fault::NoSuchHost);
    assert!(
        !dns.asked.lock().unwrap().is_empty(),
        "the DNS wasn't asked"
    );
}

/// MDM's own requests take Options' proxy: through one that isn't there, the request fails
/// connecting to it, without looking up the server's name (which doesn't exist).
#[tokio::test]
async fn through_the_proxy_set_in_options() {
    let closed = closed_port();
    let port = closed.port;
    let opts = Options {
        proxy: Proxy::Manual {
            url: format!("http://127.0.0.1:{port}"),
            login: None,
            http: true,
            https: true,
        },
        ..opts()
    };
    let got = fault_of("https://mdm-test.invalid/releases", &opts).await;
    assert_eq!(got, Fault::Refused);
}

/// A server on this computer that reads each request, then resets its connection (no answer,
/// no clean close): what a firewall or a filter that cuts connections does. Its port.
async fn resetting() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let _ = s.read(&mut [0u8; 4096]).await;
            // Closed with a zero linger: a reset, not a clean close.
            let _ = socket2::SockRef::from(&s).set_linger(Some(Duration::ZERO));
            drop(s);
        }
    });
    port
}

/// The engine's words for the failure of a GET of `url` (its body read whole, the status
/// checked): what its log and the command line say.
async fn words_of(url: &str, opts: &Options) -> String {
    let url: url::Url = url.parse().unwrap();
    let client = http_client(opts, &url).unwrap();
    let res = async {
        client
            .get(url.clone())
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    }
    .await;
    mdm_engine::Error::from(res.expect_err("the request fails")).to_string()
}

/// #2730: a failed download names the server it was asking and what happened, never a bare
/// "network error" or "cannot connect to the server", and never the address's path or query
/// (a signed link's token).
#[tokio::test]
async fn the_words_name_the_server_and_what_happened() {
    let path = "/file.bin?token=secret";
    let closed = closed_port();
    let refused = words_of(&format!("http://127.0.0.1:{}{path}", closed.port), &opts()).await;
    let reset_port = resetting().await;
    let reset = words_of(&format!("http://127.0.0.1:{reset_port}{path}"), &opts()).await;
    let silent_port = serve(None).await;
    let quick = Options {
        read_timeout: Duration::from_millis(500),
        ..opts()
    };
    let silent = words_of(&format!("http://127.0.0.1:{silent_port}{path}"), &quick).await;
    let cut_port = serve(Some(
        b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nonly a part",
    ))
    .await;
    let cut = words_of(&format!("http://127.0.0.1:{cut_port}{path}"), &opts()).await;
    let dns = fake_dns().await;
    let unknown = words_of(
        &format!("http://no-such-host.test{path}"),
        &asking(dns.addr, opts()),
    )
    .await;
    let cases = [
        (
            &refused,
            format!("127.0.0.1:{} refused the connection", closed.port),
        ),
        (
            &reset,
            format!("the connection to 127.0.0.1:{reset_port} was reset"),
        ),
        (
            &silent,
            format!("127.0.0.1:{silent_port} did not answer in time"),
        ),
        (
            &cut,
            format!("the connection to 127.0.0.1:{cut_port} was lost while receiving data"),
        ),
        (&unknown, "no-such-host.test could not be found".to_owned()),
    ];
    for (got, want) in cases {
        assert!(
            got.starts_with(&want),
            "got {got:?}, want it to start {want:?}"
        );
        assert!(
            !got.contains("token") && !got.contains("file.bin") && !got.contains("os error"),
            "{got}"
        );
    }
}

/// #2546, #2730: a server that takes the connection and never answers fails the download after
/// two of its silences (each a whole read timeout), with why; before, six tries kept the window
/// on "Connecting..." for over three minutes at the default 30 s.
#[tokio::test]
async fn a_silent_server_fails_the_download_after_two_silences() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            counter.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let _ = s.read(&mut [0u8; 4096]).await;
                // sleep-ok: the server's silence is what the test is about; nothing waits on it.
                tokio::time::sleep(Duration::from_secs(60)).await;
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let req = mdm_engine::Request {
        url: format!("http://127.0.0.1:{port}/file.bin").parse().unwrap(),
        headers: Default::default(),
        dest: mdm_engine::Destination::Dir(dir.path().to_owned()),
    };
    let opts = Options {
        read_timeout: Duration::from_millis(400),
        retry_delay: Duration::from_millis(10),
        ..opts()
    };
    let dl = mdm_engine::Download::start(req, opts);
    let got = tokio::time::timeout(Duration::from_secs(30), dl.wait())
        .await
        .expect("the download ends");
    let err = got.expect_err("a silent server fails the download");
    let words = err.to_string();
    assert_eq!(asked.load(Ordering::SeqCst), 2, "tries; the error: {words}");
    assert!(
        words.starts_with(&format!("127.0.0.1:{port} did not answer in time")),
        "{words}"
    );
}
