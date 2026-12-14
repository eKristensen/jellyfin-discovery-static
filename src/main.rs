// SPDX-License-Identifier: MIT OR Apache-2.0
//! jellyfin-discovery-static: answers Jellyfin clients' LAN discovery query with fixed replies from a config file, for
//! servers the clients' broadcasts don't reach. README.md describes what it answers, the config and how to run it.
//!
//! Usage: `jellyfin-discovery-static CONFIG`, or `--version`.

#![forbid(unsafe_code)]

use std::io::{self, Write as _};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::process::ExitCode;

/// The UDP port clients send the discovery query to, and the server answers from.
const PORT: u16 = 7359;

/// The query, matched anywhere in a datagram and ignoring case, as the server does. Only ASCII letters are folded: the
/// clients send this text in ASCII.
const QUERY: &[u8] = b"who is jellyfinserver?";

/// Large enough for any UDP datagram over IPv4, so a query is never cut off before its text.
const BUFFER: usize = 65536;

/// The longest reply the Android clients read whole: jellyfin-sdk-kotlin receives into 1024 bytes
/// (`DISCOVERY_RECEIVE_BUFFER` in LocalServerDiscovery.kt, commit 6b9ae9cb717846a697cadc031d56ecb19013a3b7), and a
/// longer reply arrives cut off, as JSON they can't parse.
const REPLY_MAX: usize = 1024;

/// A line to stdout or stderr. A write that fails (the log reader gone, a full disk) is dropped: `println!` would panic
/// on it, and with `panic = "abort"` a lost log line would stop the responder.
macro_rules! log {
    ($stream:ident, $($arg:tt)*) => {
        writeln!(io::$stream().lock(), $($arg)*).ok()
    };
}

// ---------------------------------------------------------------------------
// config values
// ---------------------------------------------------------------------------

/// An IPv4 network, `ADDRESS/PREFIX`, with no host bits set.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Network {
    addr: Ipv4Addr,
    prefix: u8,
}

impl Network {
    fn mask(prefix: u8) -> u32 {
        u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0)
    }

    fn contains(self, ip: Ipv4Addr) -> bool {
        u32::from(ip) & Self::mask(self.prefix) == u32::from(self.addr)
    }
}

impl TryFrom<&str> for Network {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, String> {
        let bad = || format!("bad network {s:?} (expected an IPv4 network such as 192.0.2.0/24)");
        let (addr, prefix) = s.split_once('/').ok_or_else(bad)?;
        let addr: Ipv4Addr = addr.parse().map_err(|_| bad())?;
        let prefix: u8 = prefix.parse().map_err(|_| bad())?;
        if prefix > 32 {
            return Err(bad());
        }
        if u32::from(addr) & !Self::mask(prefix) != 0 {
            return Err(format!("network {s:?} has host bits set"));
        }
        Ok(Network { addr, prefix })
    }
}

impl std::fmt::Display for Network {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.addr, self.prefix)
    }
}

/// A server's id: a UUID, 32 hex digits with or without the four hyphens, kept as written. Android TV parses the id
/// as a UUID, so anything else would break it there.
#[derive(Clone, Debug, PartialEq)]
struct ServerId(String);

impl TryFrom<&str> for ServerId {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, String> {
        let hyphens: Vec<usize> = s.char_indices().filter(|(_, c)| *c == '-').map(|(i, _)| i).collect();
        let digits = s.chars().filter(char::is_ascii_hexdigit).count();
        let shaped = hyphens.is_empty() || hyphens == [8, 13, 18, 23];
        if digits != 32 || digits + hyphens.len() != s.len() || !shaped {
            return Err(format!(
                "bad server id {s:?} (expected the server's UUID, 32 hex digits, as its log shows it at start)"
            ));
        }
        Ok(ServerId(s.to_string()))
    }
}

/// The name clients show: not empty, no control characters.
#[derive(Clone, Debug, PartialEq)]
struct ServerName(String);

impl TryFrom<&str> for ServerName {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, String> {
        if s.is_empty() || s.chars().any(char::is_control) {
            return Err(format!(
                "bad server name {s:?} (expected a name with no control characters)"
            ));
        }
        Ok(ServerName(s.to_string()))
    }
}

/// The URL clients connect to: `http://` or `https://`, then something, with no whitespace or control characters.
#[derive(Clone, Debug, PartialEq)]
struct ServerAddress(String);

impl TryFrom<&str> for ServerAddress {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, String> {
        let rest = s.strip_prefix("http://").or_else(|| s.strip_prefix("https://"));
        let clean = !s.chars().any(|c| c.is_whitespace() || c.is_control());
        match rest {
            Some(rest) if !rest.is_empty() && clean => Ok(ServerAddress(s.to_string())),
            _ => Err(format!(
                "bad server address {s:?} (expected the URL clients connect to, such as https://media.example.com)"
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Server {
    id: ServerId,
    name: ServerName,
    address: ServerAddress,
}

impl Server {
    /// The reply, in the server's own form: `Address`, `Id`, `Name`, then `EndpointAddress` as null.
    fn reply(&self) -> Vec<u8> {
        let mut out = String::from("{\"Address\":");
        json_string(&mut out, &self.address.0);
        out.push_str(",\"Id\":");
        json_string(&mut out, &self.id.0);
        out.push_str(",\"Name\":");
        json_string(&mut out, &self.name.0);
        out.push_str(",\"EndpointAddress\":null}");
        out.into_bytes()
    }
}

/// `s` as a JSON string (RFC 8259, section 7). Only `"` and `\` need escaping: the types above keep control characters
/// out of every value.
fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
}

// ---------------------------------------------------------------------------
// config file
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct Config {
    networks: Vec<Network>,
    servers: Vec<Server>,
}

/// A line's whitespace-separated words. A word in double quotes may hold spaces and `#`, and can't hold a `"`; a `#`
/// outside quotes starts a comment.
fn words(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                in_word = true;
            }
            '#' if !quoted => break,
            c if c.is_whitespace() && !quoted => {
                if in_word {
                    out.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            c => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quoted {
        return Err("unterminated quote".into());
    }
    if in_word {
        out.push(word);
    }
    Ok(out)
}

fn parse_config(text: &str) -> Result<Config, String> {
    let mut networks = Vec::new();
    let mut servers: Vec<Server> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let at = |e: String| format!("line {}: {e}", index + 1);
        let words = words(line).map_err(at)?;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        match words.as_slice() {
            [] => {}
            ["network", network] => networks.push(Network::try_from(*network).map_err(at)?),
            ["network", ..] => return Err(at("expected: network ADDRESS/PREFIX".into())),
            ["server", id, name, address] => {
                let server = Server {
                    id: ServerId::try_from(*id).map_err(at)?,
                    name: ServerName::try_from(*name).map_err(at)?,
                    address: ServerAddress::try_from(*address).map_err(at)?,
                };
                // Clients keep one server per id, so a second one would never show.
                if servers.iter().any(|s| s.id == server.id) {
                    return Err(at(format!("server id {} twice", server.id.0)));
                }
                let len = server.reply().len();
                if len > REPLY_MAX {
                    return Err(at(format!(
                        "the reply would be {len} bytes, and clients read at most {REPLY_MAX}: shorten the name or address"
                    )));
                }
                servers.push(server);
            }
            ["server", ..] => return Err(at("expected: server ID \"NAME\" ADDRESS".into())),
            [other, ..] => return Err(at(format!("unknown directive {other:?}"))),
        }
    }
    if networks.is_empty() {
        return Err("no `network` line: no network to answer".into());
    }
    if servers.is_empty() {
        return Err("no `server` line: nothing to answer with".into());
    }
    Ok(Config { networks, servers })
}

// ---------------------------------------------------------------------------
// answering
// ---------------------------------------------------------------------------

fn is_query(data: &[u8]) -> bool {
    data.windows(QUERY.len()).any(|w| w.eq_ignore_ascii_case(QUERY))
}

struct Responder {
    networks: Vec<Network>,
    replies: Vec<Vec<u8>>,
}

impl Responder {
    fn new(config: &Config) -> Self {
        Responder {
            networks: config.networks.clone(),
            replies: config.servers.iter().map(Server::reply).collect(),
        }
    }

    /// A query, from an IPv4 address in one of the networks: anything else gets no answer.
    fn should_answer(&self, data: &[u8], from: SocketAddr) -> bool {
        let SocketAddr::V4(from) = from else {
            return false;
        };
        self.networks.iter().any(|n| n.contains(*from.ip())) && is_query(data)
    }

    /// Receive one datagram, and answer it if it asks: every server's reply, each in its own datagram, to the sender's
    /// address and port. A failed send is logged and the rest go on; a failed receive ends the program.
    fn handle_one(&self, sock: &UdpSocket, buf: &mut [u8]) -> Result<(), String> {
        let (len, from) = match sock.recv_from(buf) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Ok(()),
            Err(e) => return Err(format!("receiving on UDP {PORT}: {e}")),
        };
        let data = buf.get(..len).ok_or("receiving: reported length past the buffer")?;
        if !self.should_answer(data, from) {
            return Ok(());
        }
        let mut sent = 0;
        for reply in &self.replies {
            match sock.send_to(reply, from) {
                Ok(_) => sent += 1,
                Err(e) => {
                    log!(stderr, "answering {from}: {e}");
                }
            }
        }
        log!(
            stdout,
            "query from {from}, answered with {sent} of {} server(s)",
            self.replies.len()
        );
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// start
// ---------------------------------------------------------------------------

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = match args.as_slice() {
        [flag] if flag == "--version" => {
            log!(stdout, "jellyfin-discovery-static {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [path] if !path.starts_with('-') => path,
        _ => return Err("usage: jellyfin-discovery-static CONFIG".into()),
    };
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading {path}: {e}"))?;
    let config = parse_config(&text).map_err(|e| format!("{path}: {e}"))?;
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)).map_err(|e| format!("binding UDP {PORT}: {e}"))?;
    let networks: Vec<String> = config.networks.iter().map(Network::to_string).collect();
    log!(
        stdout,
        "jellyfin-discovery-static {}: answering on UDP {PORT}, for {}",
        env!("CARGO_PKG_VERSION"),
        networks.join(", ")
    );
    for s in &config.servers {
        log!(stdout, "  server {} {:?} at {}", s.id.0, s.name.0, s.address.0);
    }
    let responder = Responder::new(&config);
    let mut buf = vec![0u8; BUFFER];
    loop {
        responder.handle_one(&sock, &mut buf)?;
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log!(stderr, "jellyfin-discovery-static {}: {e}", env!("CARGO_PKG_VERSION"));
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// The query as the clients send it: the exact text, nothing around it, in jellyfin-webos (services/service.js,
    /// commit 407a1307bf6bf19041674ea7ee1fbbc2fb33577c) and jellyfin-sdk-kotlin, which the Android clients use
    /// (jellyfin-core/src/jvmCommonMain/kotlin/org/jellyfin/sdk/discovery/LocalServerDiscovery.kt, commit
    /// 6b9ae9cb717846a697cadc031d56ecb19013a3b7).
    const CLIENT_QUERY: &[u8] = b"who is JellyfinServer?";

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn server(id: &str, name: &str, address: &str) -> Server {
        Server {
            id: ServerId::try_from(id).unwrap(),
            name: ServerName::try_from(name).unwrap(),
            address: ServerAddress::try_from(address).unwrap(),
        }
    }

    fn net(s: &str) -> Network {
        Network::try_from(s).unwrap()
    }

    fn v4(ip: &str, port: u16) -> SocketAddr {
        SocketAddr::new(ip.parse().unwrap(), port)
    }

    #[test]
    fn query_matches_the_clients_text_anywhere_ignoring_case() {
        assert!(is_query(CLIENT_QUERY));
        assert!(is_query(b"WHO IS JELLYFINSERVER?"));
        assert!(is_query(b"\x00\xffxx who is jellyfinserver? yy"));
        assert!(!is_query(b"who is JellyfinServer"));
        assert!(!is_query(b"who is EmbyServer?"));
        assert!(!is_query(b""));
    }

    #[test]
    fn reply_is_the_servers_json_in_its_order() {
        let reply = server(ID, "Media", "https://media.example.com").reply();
        assert_eq!(
            String::from_utf8(reply).unwrap(),
            r#"{"Address":"https://media.example.com","Id":"0123456789abcdef0123456789abcdef","Name":"Media","EndpointAddress":null}"#
        );
    }

    #[test]
    fn reply_escapes_quote_and_backslash() {
        let mut out = String::new();
        json_string(&mut out, r#"a"b\c"#);
        assert_eq!(out, r#""a\"b\\c""#);
        let reply = server(ID, r"Back\slash", "http://192.0.2.10:8096").reply();
        assert!(String::from_utf8(reply).unwrap().contains(r#""Name":"Back\\slash""#));
    }

    #[test]
    fn server_id_is_a_uuid_with_or_without_hyphens() {
        assert!(ServerId::try_from(ID).is_ok());
        assert!(ServerId::try_from("01234567-89ab-cdef-0123-456789ABCDEF").is_ok());
        for bad in [
            "",
            "0123456789abcdef0123456789abcde",   // 31 digits
            "0123456789abcdef0123456789abcdef0", // 33 digits
            "0123456789abcdef0123456789abcdeg",  // not hex
            "0123456-789ab-cdef-0123-456789abcdef",
            "01234567-89abcdef-0123-456789abcdef",
            "01234567-89ab-cdef-0123-456789abcdef-",
        ] {
            assert!(ServerId::try_from(bad).is_err(), "{bad:?} accepted");
        }
    }

    #[test]
    fn server_name_is_not_empty_and_has_no_control_characters() {
        assert!(ServerName::try_from("Media room").is_ok());
        assert!(ServerName::try_from("").is_err());
        assert!(ServerName::try_from("a\tb").is_err());
    }

    #[test]
    fn server_address_is_an_http_or_https_url() {
        assert!(ServerAddress::try_from("https://media.example.com").is_ok());
        assert!(ServerAddress::try_from("http://192.0.2.10:8096/jellyfin").is_ok());
        for bad in [
            "",
            "media.example.com",
            "ftp://media.example.com",
            "https://",
            "https://a b",
        ] {
            assert!(ServerAddress::try_from(bad).is_err(), "{bad:?} accepted");
        }
    }

    #[test]
    fn network_parses_and_contains_its_addresses_only() {
        let n = net("192.0.2.0/24");
        assert!(n.contains("192.0.2.0".parse().unwrap()));
        assert!(n.contains("192.0.2.255".parse().unwrap()));
        assert!(!n.contains("192.0.3.0".parse().unwrap()));
        assert!(!n.contains("192.0.1.255".parse().unwrap()));
        assert!(net("0.0.0.0/0").contains("203.0.113.7".parse().unwrap()));
        let host = net("198.51.100.7/32");
        assert!(host.contains("198.51.100.7".parse().unwrap()));
        assert!(!host.contains("198.51.100.8".parse().unwrap()));
        for bad in [
            "192.0.2.0",
            "192.0.2.0/33",
            "192.0.2.1/24",
            "192.0.2/24",
            "2001:db8::/32",
            "192.0.2.0/x",
        ] {
            assert!(Network::try_from(bad).is_err(), "{bad:?} accepted");
        }
    }

    const EXAMPLE: &str = r#"
# Answer clients on these networks.
network 192.0.2.0/24
network 198.51.100.0/24   # the guests

server 0123456789abcdef0123456789abcdef "Media #1" https://media.example.com
server 01234567-89ab-cdef-0123-456789abcde0 Music http://192.0.2.10:4533
"#;

    #[test]
    fn config_example_parses() {
        assert_eq!(
            parse_config(EXAMPLE).unwrap(),
            Config {
                networks: vec![net("192.0.2.0/24"), net("198.51.100.0/24")],
                servers: vec![
                    server(ID, "Media #1", "https://media.example.com"),
                    server(
                        "01234567-89ab-cdef-0123-456789abcde0",
                        "Music",
                        "http://192.0.2.10:4533"
                    ),
                ],
            }
        );
    }

    #[test]
    fn config_errors_name_their_line() {
        let s = format!("server {ID} Media https://media.example.com\n");
        for (text, want) in [
            (
                format!("network 192.0.2.0/24\n{s}bogus\n"),
                "line 3: unknown directive \"bogus\"",
            ),
            (format!("network 192.0.2.0/24 x\n{s}"), "line 1: expected: network"),
            (
                format!("network 192.0.2.0/24\nserver {ID} Media\n"),
                "line 2: expected: server",
            ),
            (format!("network 192.0.2.0/24\n{s}{s}"), "line 3: server id"),
            (
                format!("network 192.0.2.0/24\nserver {ID} {} https://a\n", "n".repeat(929)),
                "line 2: the reply would be 1025 bytes",
            ),
            (
                format!("network 192.0.2.0/24\nserver {ID} \"Media https://a\n"),
                "line 2: unterminated quote",
            ),
            (
                format!("network 192.0.2.1/24\n{s}"),
                "line 1: network \"192.0.2.1/24\" has host bits set",
            ),
            (
                "network 192.0.2.0/24\nserver xyz Media https://a\n".into(),
                "line 2: bad server id",
            ),
            (s.clone(), "no `network` line"),
            ("network 192.0.2.0/24\n".into(), "no `server` line"),
        ] {
            let e = parse_config(&text).unwrap_err();
            assert!(e.starts_with(want), "for {text:?}: got {e:?}, want {want:?}");
        }
    }

    #[test]
    fn config_accepts_a_reply_of_exactly_the_limit() {
        let config = parse_config(&format!(
            "network 192.0.2.0/24\nserver {ID} {} https://a\n",
            "n".repeat(928)
        ))
        .unwrap();
        assert_eq!(config.servers[0].reply().len(), REPLY_MAX);
    }

    #[test]
    fn answers_only_queries_from_its_networks() {
        let r = Responder::new(&parse_config(EXAMPLE).unwrap());
        assert!(r.should_answer(CLIENT_QUERY, v4("192.0.2.50", 7359)));
        assert!(r.should_answer(CLIENT_QUERY, v4("198.51.100.9", 40000)));
        assert!(!r.should_answer(CLIENT_QUERY, v4("203.0.113.5", 7359)));
        assert!(!r.should_answer(b"hello", v4("192.0.2.50", 7359)));
        assert!(!r.should_answer(CLIENT_QUERY, v4("2001:db8::1", 7359)));
    }

    /// Over loopback: a query gets one reply per server, at the sender's port; a datagram that isn't a query gets none.
    /// Nothing waits: both sockets are non-blocking, relying on Linux's loopback queueing a datagram at its receiver
    /// before `send_to` returns. Should a datagram come late, the test fails rather than passes: the responder handles
    /// datagrams in order and loopback keeps them in order, so any reply to the first datagram is read before the
    /// replies to the query.
    #[test]
    fn loopback_query_gets_each_servers_reply_and_nothing_else() {
        let config = parse_config(&format!(
            "network 127.0.0.0/8\nserver {ID} Media https://media.example.com\n\
             server 01234567-89ab-cdef-0123-456789abcde0 Music http://192.0.2.10:4533\n"
        ))
        .unwrap();
        let responder = Responder::new(&config);
        let server_sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        server_sock.set_nonblocking(true).unwrap();
        client.set_nonblocking(true).unwrap();
        let to = server_sock.local_addr().unwrap();
        let mut buf = vec![0u8; BUFFER];

        client.send_to(b"not a query", to).unwrap();
        responder.handle_one(&server_sock, &mut buf).unwrap();
        client.send_to(CLIENT_QUERY, to).unwrap();
        responder.handle_one(&server_sock, &mut buf).unwrap();

        let mut got = Vec::new();
        loop {
            match client.recv_from(&mut buf) {
                Ok((n, from)) => got.push((from, buf[..n].to_vec())),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => panic!("receiving at the client: {e}"),
            }
        }
        let want: Vec<(SocketAddr, Vec<u8>)> = config.servers.iter().map(|s| (to, s.reply())).collect();
        assert_eq!(got, want);
    }
}
