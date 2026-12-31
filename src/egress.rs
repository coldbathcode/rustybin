//! The egress policy: one place every outbound connection of the instance
//! goes through (`docs/plans/next/step-01-foundations.md`).
//!
//! - The **allowlist grammar** (host names, `*.domain` wildcards, IPs and
//!   CIDRs, each with an optional port): [`Allowlist`], shared with the
//!   harness (`RUSTYBIN_HARNESS_TARGETS`, which stays its own, stricter list).
//! - **Always refused**: link-local and cloud metadata addresses, the
//!   unspecified, multicast and broadcast addresses, this instance's own
//!   control plane (`/_rustybin`, `/ui`) whatever the host, and loopback
//!   unless `RUSTYBIN_EGRESS_ALLOW_LOOPBACK=true` (local demos) or the
//!   feature's own rule allows it.
//! - **Purposes**: every outbound feature resolves under a [`Purpose`].
//!   `RUSTYBIN_EGRESS_ALLOW` (the `egress.allow` setting) applies to all of
//!   them; a feature adds its own rule when it is configured (the A2A push
//!   allowlist, the leads webhook host, the key registry host, the MCP
//!   registry host). The MCP relay has no default: the operator names the
//!   servers the inspector may relay to.
//! - **Pinning**: a name is resolved once per call, every address is checked,
//!   and the client built for the call connects to those addresses only.
//! - **Audit**: every decision is logged on the `rustybin::egress` target
//!   and kept in a bounded ring, shown by `GET /_rustybin/egress` and the
//!   console's Management, Network tab.

use std::collections::{BTreeMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::catalog::{category, Endpoint, Example};
use crate::config::Config;
use crate::settings::{Kind, Settings, Spec};
use crate::state::AppState;

/// Longest allowlist entry accepted.
pub const MAX_ENTRY_LEN: usize = 253;
/// Most addresses kept per target (a huge DNS answer is truncated).
pub const MAX_PINNED_ADDRS: usize = 16;
/// Time allowed for resolving one target.
pub const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

/// One allowlist entry.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    /// `gw.example.com` or `*.example.com` (one or more labels).
    Host {
        name: String,
        wildcard: bool,
        port: Option<u16>,
    },
    /// `10.0.0.0/8`, `192.168.1.5` (a /32), `fd00::/8`.
    Net {
        addr: IpAddr,
        prefix: u8,
        port: Option<u16>,
    },
}

/// The hosts and networks a client node may send load to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Allowlist {
    entries: Vec<Entry>,
}

impl Allowlist {
    /// Parse the entries of an allowlist variable (`RUSTYBIN_EGRESS_ALLOW`,
    /// `RUSTYBIN_HARNESS_TARGETS`). Invalid entries are skipped and reported
    /// (the caller warns), never silently allowed.
    pub fn parse(items: &[String]) -> (Self, Vec<String>) {
        let mut entries = Vec::new();
        let mut warnings = Vec::new();
        for raw in items {
            match parse_entry(raw) {
                Ok(entry) => {
                    if !entries.contains(&entry) {
                        entries.push(entry);
                    }
                }
                Err(why) => warnings.push(format!("ignoring allowlist entry {raw:?}: {why}")),
            }
        }
        (Self { entries }, warnings)
    }

    /// Both lists' entries.
    pub fn merged(&self, other: &Allowlist) -> Allowlist {
        let mut entries = self.entries.clone();
        for e in &other.entries {
            if !entries.contains(e) {
                entries.push(e.clone());
            }
        }
        Allowlist { entries }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Any network entries (a name not listed may still resolve into one).
    pub fn has_networks(&self) -> bool {
        self.entries.iter().any(|e| matches!(e, Entry::Net { .. }))
    }

    /// The entries as written (normalised), for status and reports.
    pub fn describe(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|e| match e {
                Entry::Host {
                    name,
                    wildcard,
                    port,
                } => {
                    let base = if *wildcard {
                        format!("*.{name}")
                    } else {
                        name.clone()
                    };
                    with_port(base, *port)
                }
                Entry::Net { addr, prefix, port } => {
                    let base = match addr {
                        IpAddr::V4(_) if *prefix == 32 => addr.to_string(),
                        IpAddr::V6(_) if *prefix == 128 => format!("[{addr}]"),
                        IpAddr::V4(_) => format!("{addr}/{prefix}"),
                        IpAddr::V6(_) => format!("[{addr}]/{prefix}"),
                    };
                    with_port(base, *port)
                }
            })
            .collect()
    }

    /// Does an entry name this host (a DNS name, lower case) on this port?
    pub fn allows_host(&self, host: &str, port: u16) -> bool {
        self.host_match(host, port).is_some()
    }

    /// How a name entry allows `host`: `Some(false)` by its exact name,
    /// `Some(true)` only by a wildcard, `None` not at all.
    pub fn host_match(&self, host: &str, port: u16) -> Option<bool> {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let exact = self.entries.iter().any(|e| {
            matches!(e, Entry::Host { name, wildcard: false, port: p } if port_ok(*p, port) && host == *name)
        });
        if exact {
            return Some(false);
        }
        self.matches_wildcard(&host, port).then_some(true)
    }

    fn matches_wildcard(&self, host: &str, port: u16) -> bool {
        self.entries.iter().any(|e| match e {
            Entry::Host {
                name,
                wildcard,
                port: p,
            } => {
                *wildcard
                    && port_ok(*p, port)
                    && host
                        .strip_suffix(name.as_str())
                        .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
            }
            Entry::Net { .. } => false,
        })
    }

    /// Does a network entry contain this address (on this port)?
    pub fn allows_ip(&self, ip: IpAddr, port: u16) -> bool {
        self.entries.iter().any(|e| match e {
            Entry::Net {
                addr,
                prefix,
                port: p,
            } => port_ok(*p, port) && in_net(ip, *addr, *prefix),
            Entry::Host { .. } => false,
        })
    }
}

fn with_port(base: String, port: Option<u16>) -> String {
    match port {
        Some(p) => format!("{base}:{p}"),
        None => base,
    }
}

fn port_ok(entry: Option<u16>, port: u16) -> bool {
    entry.is_none_or(|p| p == port)
}

/// Is `ip` inside `net/prefix`? Families never mix (an IPv4-mapped IPv6
/// address is compared as IPv4).
pub fn in_net(ip: IpAddr, net: IpAddr, prefix: u8) -> bool {
    let ip = canonical(ip);
    let net = canonical(net);
    match (ip, net) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let prefix = prefix.min(32);
            if prefix == 0 {
                return true;
            }
            let mask = u32::MAX << (32 - prefix);
            (u32::from(a) & mask) == (u32::from(n) & mask)
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let prefix = prefix.min(128);
            if prefix == 0 {
                return true;
            }
            let mask = u128::MAX << (128 - prefix);
            (u128::from(a) & mask) == (u128::from(n) & mask)
        }
        _ => false,
    }
}

fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped().or_else(|| embedded_ipv4(v6)) {
            Some(v4) => IpAddr::V4(v4),
            None => ip,
        },
        v4 => v4,
    }
}

/// The IPv4 address an IPv6 address carries to its destination: NAT64
/// (`64:ff9b::/96`), 6to4 (`2002::/16`) and the deprecated IPv4-compatible
/// form (`::a.b.c.d`, not `::` or `::1`). Checked as that IPv4 address, so
/// `64:ff9b::a9fe:a9fe` is the metadata address.
fn embedded_ipv4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    let low = Ipv4Addr::new(
        (s[6] >> 8) as u8,
        (s[6] & 0xff) as u8,
        (s[7] >> 8) as u8,
        (s[7] & 0xff) as u8,
    );
    if s[0] == 0x64 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
        return Some(low);
    }
    if s[0] == 0x2002 {
        return Some(Ipv4Addr::new(
            (s[1] >> 8) as u8,
            (s[1] & 0xff) as u8,
            (s[2] >> 8) as u8,
            (s[2] & 0xff) as u8,
        ));
    }
    if s[..6] == [0, 0, 0, 0, 0, 0] && low.octets()[0] != 0 {
        return Some(low);
    }
    None
}

/// The resolver of an egress client: the pinned name gets the pinned
/// addresses, any other name is refused, so no connection can re-resolve
/// through the system's DNS.
struct PinnedResolver {
    host: String,
    addrs: Vec<SocketAddr>,
}

impl reqwest::dns::Resolve for PinnedResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let asked = name.as_str().trim_end_matches('.').to_ascii_lowercase();
        let answer: Result<reqwest::dns::Addrs, Box<dyn std::error::Error + Send + Sync>> =
            if asked == self.host {
                Ok(Box::new(self.addrs.clone().into_iter()))
            } else {
                Err(format!("{asked} is not the pinned destination of this request").into())
            };
        Box::pin(std::future::ready(answer))
    }
}

/// A private (RFC 1918, shared address space, unique local) address: a
/// wildcard name entry does not reach these unless a network entry does.
fn private_address(ip: IpAddr) -> bool {
    match canonical(ip) {
        IpAddr::V4(v4) => {
            v4.is_private() || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

/// `host`, `host:port`, `*.domain`, `ip`, `[ipv6]`, `[ipv6]:port`, `cidr`.
fn parse_entry(raw: &str) -> Result<Entry, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("empty".into());
    }
    if raw.len() > MAX_ENTRY_LEN {
        return Err("too long".into());
    }
    if raw.contains([' ', '\t', '"', '\'', '<', '>', ',']) {
        return Err("unexpected character".into());
    }
    // Bracketed IPv6, optionally with a prefix or port.
    if let Some(rest) = raw.strip_prefix('[') {
        let (inner, after) = rest
            .split_once(']')
            .ok_or_else(|| "unbalanced [".to_string())?;
        let addr: Ipv6Addr = inner
            .parse()
            .map_err(|_| format!("{inner:?} is not an IPv6 address"))?;
        let (prefix, port) = if let Some(p) = after.strip_prefix('/') {
            (parse_prefix(p, 128)?, None)
        } else if let Some(p) = after.strip_prefix(':') {
            (128, Some(parse_port(p)?))
        } else if after.is_empty() {
            (128, None)
        } else {
            return Err(format!("unexpected {after:?} after the address"));
        };
        return Ok(Entry::Net {
            addr: IpAddr::V6(addr),
            prefix,
            port,
        });
    }
    // Bare IPv6 (two or more colons, no brackets, no port).
    if raw.matches(':').count() >= 2 {
        let (addr, prefix) = match raw.split_once('/') {
            Some((a, p)) => (a, parse_prefix(p, 128)?),
            None => (raw, 128),
        };
        let addr: Ipv6Addr = addr
            .parse()
            .map_err(|_| format!("{addr:?} is not an IPv6 address"))?;
        return Ok(Entry::Net {
            addr: IpAddr::V6(addr),
            prefix,
            port: None,
        });
    }
    // CIDR or IPv4 (with an optional port).
    let (main, port) = match raw.rsplit_once(':') {
        Some((m, p)) => (m, Some(parse_port(p)?)),
        None => (raw, None),
    };
    let (host_part, prefix) = match main.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (main, None),
    };
    if let Ok(v4) = host_part.parse::<Ipv4Addr>() {
        let prefix = match prefix {
            Some(p) => parse_prefix(p, 32)?,
            None => 32,
        };
        return Ok(Entry::Net {
            addr: IpAddr::V4(v4),
            prefix,
            port,
        });
    }
    if prefix.is_some() {
        return Err("a prefix length needs an IP address".into());
    }
    let (wildcard, name) = match host_part.strip_prefix("*.") {
        Some(rest) => (true, rest),
        None => (false, host_part),
    };
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if !valid_hostname(&name) {
        return Err(format!("{host_part:?} is not a host name"));
    }
    Ok(Entry::Host {
        name,
        wildcard,
        port,
    })
}

fn parse_prefix(p: &str, max: u8) -> Result<u8, String> {
    let n: u8 = p
        .parse()
        .map_err(|_| format!("{p:?} is not a prefix length"))?;
    if n > max {
        return Err(format!("prefix length {n} is over {max}"));
    }
    Ok(n)
}

fn parse_port(p: &str) -> Result<u16, String> {
    let n: u16 = p.parse().map_err(|_| format!("{p:?} is not a port"))?;
    if n == 0 {
        return Err("port 0".into());
    }
    Ok(n)
}

/// RFC 1123 host name: labels of letters, digits and hyphens.
pub fn valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_ENTRY_LEN
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
}

/// Why an address may never be a target, whatever the allowlist says.
pub fn forbidden_address(ip: IpAddr) -> Option<&'static str> {
    match canonical(ip) {
        IpAddr::V4(v4) => {
            if v4.is_unspecified() {
                Some("the unspecified address")
            } else if v4.is_broadcast() {
                Some("the broadcast address")
            } else if v4.is_multicast() {
                Some("a multicast address")
            } else if v4 == Ipv4Addr::new(169, 254, 169, 254)
                || v4 == Ipv4Addr::new(100, 100, 100, 200)
                || v4 == Ipv4Addr::new(192, 0, 0, 192)
                || v4 == Ipv4Addr::new(168, 63, 129, 16)
            {
                Some("the cloud metadata address")
            } else if v4.is_link_local() {
                Some("a link-local address")
            } else if v4.octets()[0] == 0 {
                Some("the 0.0.0.0/8 network")
            } else {
                None
            }
        }
        IpAddr::V6(v6) => {
            if v6.is_unspecified() {
                Some("the unspecified address")
            } else if v6.is_multicast() {
                Some("a multicast address")
            } else if v6 == Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 0x254)
                || v6 == Ipv6Addr::new(0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254)
            {
                Some("the cloud metadata address")
            } else if (v6.segments()[0] & 0xffc0) == 0xfe80 {
                Some("a link-local address")
            } else {
                None
            }
        }
    }
}

/// A target URL taken apart, before resolution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedTarget {
    /// `http` or `https`.
    pub scheme: String,
    /// The host as written, lower case, without brackets.
    pub host: String,
    /// The host as an IP literal, when it is one.
    pub ip: Option<IpAddr>,
    pub port: u16,
    /// Path prefix without a trailing slash (`""` for the root).
    pub path: String,
}

impl ParsedTarget {
    pub fn tls(&self) -> bool {
        self.scheme == "https"
    }

    /// `scheme://host:port` (the port only when it is not the default).
    pub fn origin(&self) -> String {
        let default = if self.tls() { 443 } else { 80 };
        let host = if self.ip.is_some_and(|ip| ip.is_ipv6()) {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default {
            format!("{}://{host}", self.scheme)
        } else {
            format!("{}://{host}:{}", self.scheme, self.port)
        }
    }
}

/// Parse and check a target URL: `http` or `https`, a host, no credentials,
/// no query or fragment, and never this node's control plane.
pub fn parse_target_url(url: &str) -> Result<ParsedTarget, String> {
    parse_url(url, false)
}

/// [`parse_target_url`], with a query string allowed when `allow_query` (a
/// webhook or registry URL may carry one; a fragment never makes sense).
pub fn parse_url(url: &str, allow_query: bool) -> Result<ParsedTarget, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("the target URL is empty".into());
    }
    if url.len() > 2048 {
        return Err("the target URL is longer than 2048 characters".into());
    }
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("invalid target URL: {e}"))?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err("the target URL must use http or https".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("the target URL must not contain credentials".into());
    }
    if parsed.fragment().is_some() || (!allow_query && parsed.query().is_some()) {
        return Err("the target URL must not have a query string or fragment".into());
    }
    let host = parsed
        .host_str()
        .ok_or("the target URL has no host")?
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let ip = host.parse::<IpAddr>().ok();
    if ip.is_none() && !valid_hostname(&host) {
        return Err(format!("{host:?} is not a host name"));
    }
    let port = parsed
        .port_or_known_default()
        .ok_or("the target URL has no port")?;
    let path = parsed.path().trim_end_matches('/').to_string();
    if crate::control::is_control_path(&path) || is_control_prefix(&path) {
        return Err("the target URL points at a Rustybin control plane (/_rustybin, /ui)".into());
    }
    Ok(ParsedTarget {
        scheme,
        host,
        ip,
        port,
        path,
    })
}

/// A path at or under the control plane, however it is written.
/// A path as a server would route it: lowercased, `%5f`, `%2e`, `%2f` and
/// backslashes decoded, `.` and `..` segments resolved (so `/api/../_rustybin`
/// is `/_rustybin`).
pub fn normalise_path(path: &str) -> String {
    let lower = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .replace("%5f", "_")
        .replace("%2e", ".")
        .replace("%2f", "/")
        .replace("%5c", "/")
        .replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    for seg in lower.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    format!("/{}", out.join("/"))
}

pub fn is_control_prefix(path: &str) -> bool {
    let decoded = normalise_path(path);
    crate::control::is_control_path(&decoded)
        || decoded.starts_with("/_rustybin")
        || decoded == "/ui"
        || decoded.starts_with("/ui/")
}

/// The addresses of a host name, from the system resolver.
#[cfg(not(test))]
pub async fn lookup(host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    Ok(tokio::net::lookup_host((host, port)).await?.collect())
}

/// The addresses of a host name in the unit tests, which never leave this
/// machine: `localhost` (and a name under it) is the loopback address, and
/// no other name resolves, as on a machine without a network. (Addresses
/// written as literals are pinned as they are: a test reaches one only by
/// naming it.)
#[cfg(test)]
pub async fn lookup(host: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    if name == "localhost" || name.ends_with(".localhost") {
        return Ok(vec![SocketAddr::from(([127, 0, 0, 1], port))]);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "the unit tests resolve no name but localhost (they never reach the network)",
    ))
}

/// Check a target against an allowlist and resolve it to pinned addresses.
/// `allowlist: None` skips the list (a feature allowed to reach anything)
/// but never the forbidden addresses; `var` names the variable in the
/// refusals (`RUSTYBIN_HARNESS_TARGETS`, `RUSTYBIN_EGRESS_ALLOW`).
pub async fn pin_with(
    target: &ParsedTarget,
    allowlist: Option<&Allowlist>,
    var: &str,
) -> Result<Vec<SocketAddr>, String> {
    let any = Allowlist::default();
    let (allowlist, unrestricted) = match allowlist {
        Some(l) => (l, false),
        None => (&any, true),
    };
    if allowlist.is_empty() && !unrestricted {
        return Err(format!(
            "nothing is allowed (set {var} to the hosts, domains, IPs or CIDRs that may be reached)"
        ));
    }
    let addrs: Vec<IpAddr> = match target.ip {
        Some(ip) => vec![ip],
        None => {
            let by_name = allowlist.host_match(&target.host, target.port);
            let name_allowed = unrestricted || by_name.is_some();
            if !name_allowed && !allowlist.has_networks() {
                return Err(format!("{}:{} is not in {var}", target.host, target.port));
            }
            let looked = lookup(target.host.as_str(), target.port);
            let resolved: Vec<IpAddr> = match tokio::time::timeout(RESOLVE_TIMEOUT, looked).await
            {
                Err(_) => return Err(format!("resolving {} timed out", target.host)),
                Ok(Err(e)) if name_allowed => {
                    return Err(format!("cannot resolve {}: {e}", target.host))
                }
                Ok(Err(_)) => {
                    return Err(format!(
                        "{}:{} is not in {var} by name, and it does not resolve to addresses that could be",
                        target.host, target.port
                    ))
                }
                Ok(Ok(found)) => found
                    .iter()
                    .map(|a| a.ip())
                    .take(MAX_PINNED_ADDRS)
                    .collect(),
            };
            if resolved.is_empty() {
                return Err(format!("{} resolves to no address", target.host));
            }
            // A wildcard entry names a public domain: a name under it that
            // resolves to a private address needs a network entry too.
            if by_name == Some(true) && !unrestricted {
                if let Some(ip) = resolved
                    .iter()
                    .find(|ip| private_address(**ip) && !allowlist.allows_ip(**ip, target.port))
                {
                    return Err(format!(
                        "{} resolves to the private address {ip}, which a wildcard entry does not reach (add a network entry to {var})",
                        target.host
                    ));
                }
            }
            if !name_allowed
                && !resolved
                    .iter()
                    .all(|ip| allowlist.allows_ip(*ip, target.port))
            {
                return Err(format!(
                    "{}:{} is not in {var} (neither the name nor every address it resolves to)",
                    target.host, target.port
                ));
            }
            resolved
        }
    };
    let mut pinned = Vec::with_capacity(addrs.len());
    for ip in addrs {
        if let Some(why) = forbidden_address(ip) {
            return Err(format!(
                "{} resolves to {ip}, {why}, which is never reached",
                target.host
            ));
        }
        if target.ip.is_some() && !unrestricted && !allowlist.allows_ip(ip, target.port) {
            return Err(format!("{ip}:{} is not in {var}", target.port));
        }
        let addr = SocketAddr::new(ip, target.port);
        if !pinned.contains(&addr) {
            pinned.push(addr);
        }
    }
    Ok(pinned)
}

// ── The policy ──────────────────────────────────────────────────────

/// What an outbound call is for. Every feature that reaches out has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    /// AI assist: the user's model provider (step 03).
    Assist,
    /// The MCP inspector's relay to an external MCP server (step 05).
    McpRelay,
    /// Browsing an MCP registry (step 06).
    Registry,
    /// The git remote of the configuration repository (step 09).
    Git,
    /// A2A push notifications (`RUSTYBIN_A2A_PUSH_ALLOWLIST`).
    A2aPush,
    /// The leads webhook of self-service mocks (`RUSTYBIN_LEADS_WEBHOOK_URL`).
    Leads,
    /// The API key registry URL (`RUSTYBIN_KEYS_URL`).
    KeyRegistry,
    /// Test traffic of a gateway scenario, sent to the gateway's URL.
    Scenario,
    /// Saved tests replayed through their gateway.
    Replay,
    /// The failure notices of scheduled test runs, posted to a schedule's
    /// webhook.
    Notify,
    /// A spec fetched from a URL for a caller with `mocks.write`.
    SpecFetch,
    /// A load test run's metrics, to the configured OTLP collector.
    Otlp,
    /// Single sign-on: the identity provider's discovery document, keys
    /// and token endpoint (`crate::sso`).
    Sso,
    /// A recording's proxy to the real API it records (`crate::recordings`).
    Record,
    /// An AsyncAPI mock's messages posted to a webhook subscriber
    /// (`crate::events`).
    Events,
    /// The client ID metadata document of an agent signing in to
    /// `/_rustybin/mcp` (`crate::control_oauth::client_docs`).
    ClientMetadata,
    /// The git host's API, asked to open a pull request for a diverged
    /// branch (`crate::sourcecontrol::host`). Never the remote itself,
    /// which is [`Purpose::Git`].
    GitHost,
}

impl Purpose {
    pub const ALL: [Purpose; 17] = [
        Purpose::Assist,
        Purpose::McpRelay,
        Purpose::Registry,
        Purpose::Git,
        Purpose::A2aPush,
        Purpose::Leads,
        Purpose::KeyRegistry,
        Purpose::Scenario,
        Purpose::Replay,
        Purpose::Notify,
        Purpose::SpecFetch,
        Purpose::Otlp,
        Purpose::Sso,
        Purpose::Record,
        Purpose::Events,
        Purpose::ClientMetadata,
        Purpose::GitHost,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Purpose::Assist => "assist",
            Purpose::McpRelay => "mcp_relay",
            Purpose::Registry => "registry",
            Purpose::Git => "git",
            Purpose::A2aPush => "a2a_push",
            Purpose::Leads => "leads",
            Purpose::KeyRegistry => "key_registry",
            Purpose::Scenario => "scenario",
            Purpose::Replay => "replay",
            Purpose::Notify => "notify",
            Purpose::SpecFetch => "spec_fetch",
            Purpose::Otlp => "otlp",
            Purpose::Sso => "sso",
            Purpose::Record => "record",
            Purpose::Events => "events",
            Purpose::ClientMetadata => "client_metadata",
            Purpose::GitHost => "git_host",
        }
    }

    /// What the console calls it.
    pub fn title(&self) -> &'static str {
        match self {
            Purpose::Assist => "AI assist provider",
            Purpose::McpRelay => "MCP inspector relay",
            Purpose::Registry => "MCP registry",
            Purpose::Git => "Git remote",
            Purpose::A2aPush => "A2A push notifications",
            Purpose::Leads => "Leads webhook",
            Purpose::KeyRegistry => "API key registry",
            Purpose::Scenario => "Gateway scenarios",
            Purpose::Replay => "Saved tests through a gateway",
            Purpose::Notify => "Test schedule notices",
            Purpose::SpecFetch => "Specs fetched from a URL",
            Purpose::Otlp => "OpenTelemetry collector",
            Purpose::Sso => "Single sign-on provider",
            Purpose::Record => "Recordings of a real API",
            Purpose::Events => "Event mock webhooks",
            Purpose::ClientMetadata => "Client ID metadata documents of agents signing in",
            Purpose::GitHost => "Git host API",
        }
    }

    /// What configures the feature's own rule.
    pub fn configured_by(&self) -> &'static str {
        match self {
            Purpose::Assist => "the AI provider's host, once a key is set",
            Purpose::McpRelay => "RUSTYBIN_EGRESS_ALLOW only (no default)",
            Purpose::Registry => "registry.modelcontextprotocol.io by default",
            Purpose::Git => "the git remote's host, once configured",
            Purpose::A2aPush => "RUSTYBIN_A2A_PUSH_ALLOWLIST, RUSTYBIN_A2A_PUSH_ALLOW_ALL",
            Purpose::Leads => "the host of RUSTYBIN_LEADS_WEBHOOK_URL",
            Purpose::KeyRegistry => "the host of RUSTYBIN_KEYS_URL",
            Purpose::Scenario => "RUSTYBIN_EGRESS_ALLOW only (the gateway's host; no default)",
            Purpose::Replay => "RUSTYBIN_EGRESS_ALLOW only (the tests' gateways; no default)",
            Purpose::Notify => "RUSTYBIN_EGRESS_ALLOW only (the schedules' webhooks; no default)",
            Purpose::SpecFetch => {
                "RUSTYBIN_EGRESS_ALLOW only (the hosts specs come from; no default)"
            }
            Purpose::Otlp => "the host of harness.otlp_endpoint, once set",
            Purpose::Sso => "the issuer's host, once single sign-on is set up",
            Purpose::Record => "RUSTYBIN_EGRESS_ALLOW only (the APIs recorded; no default)",
            Purpose::Events => {
                "RUSTYBIN_EGRESS_ALLOW only (the webhook subscribers of event mocks; no default)"
            }
            Purpose::ClientMetadata => {
                "RUSTYBIN_EGRESS_ALLOW only (the hosts of the clients' documents; no default), and only with oauth.client_metadata_documents on"
            }
            Purpose::GitHost => "the git host's API (git.host, git.host_api), once a host is set",
        }
    }
}

/// A feature's own rule, on top of `RUSTYBIN_EGRESS_ALLOW`.
#[derive(Clone, Debug, Default)]
pub struct Rule {
    /// Hosts and networks the feature may reach.
    pub allow: Allowlist,
    /// The feature may reach any host (never in public mode).
    pub any: bool,
    /// The feature may reach loopback addresses when its list names them
    /// (features that predate the policy keep their semantics).
    pub loopback: bool,
}

impl Rule {
    /// A rule allowing one URL's host and port.
    pub fn for_url(url: &str) -> Rule {
        let mut rule = Rule::default();
        if let Some(entry) = url_entry(url) {
            let (allow, _) = Allowlist::parse(&[entry]);
            rule.allow = allow;
        }
        rule
    }
}

/// `host:port` (bracketed for IPv6) of a URL, as an allowlist entry.
pub fn url_entry(url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?.trim_matches(['[', ']']).to_string();
    let port = parsed.port_or_known_default()?;
    if host.parse::<Ipv6Addr>().is_ok() {
        Some(format!("[{host}]:{port}"))
    } else {
        Some(format!("{host}:{port}"))
    }
}

/// One decision, kept in the ring and shown in the console.
#[derive(Clone, Debug, Serialize)]
pub struct Decision {
    pub at: String,
    pub purpose: Purpose,
    /// `scheme://host:port` (never the path or query: a URL may carry a token).
    pub origin: String,
    pub addrs: Vec<String>,
    pub allowed: bool,
    pub reason: String,
}

/// Most decisions kept.
pub const MAX_DECISIONS: usize = 100;
/// Connect timeout of every outbound client.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Largest response body an outbound client reads (features may cap lower).
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// A resolved and allowed destination: the client connects to `addrs` only.
#[derive(Clone, Debug)]
pub struct Pinned {
    pub url: String,
    pub target: ParsedTarget,
    pub addrs: Vec<SocketAddr>,
}

/// Why a destination was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refusal {}

/// The policy of one instance.
pub struct Egress {
    settings: Arc<Settings>,
    public_mode: bool,
    rules: RwLock<BTreeMap<Purpose, Rule>>,
    decisions: Mutex<VecDeque<Decision>>,
}

impl Egress {
    /// The policy from the configuration: the features configured today
    /// get their rules (A2A push, the leads webhook, the key registry, the
    /// MCP registry's default host).
    pub fn new(config: &Config, settings: Arc<Settings>) -> Self {
        let egress = Self {
            settings,
            public_mode: config.public_mode,
            rules: RwLock::new(BTreeMap::new()),
            decisions: Mutex::new(VecDeque::with_capacity(MAX_DECISIONS)),
        };
        let (push_allow, warnings) = Allowlist::parse(&config.a2a_push_allowlist);
        for w in warnings {
            tracing::warn!("RUSTYBIN_A2A_PUSH_ALLOWLIST: {w}");
        }
        egress.permit(
            Purpose::A2aPush,
            Rule {
                allow: push_allow,
                any: config.a2a_push_allow_all && !config.public_mode,
                loopback: true,
            },
        );
        let ss = &config.self_service;
        if ss.enabled && ss.leads_enabled() {
            if let Some(url) = &ss.leads_webhook_url {
                let mut rule = Rule::for_url(url);
                rule.loopback = true;
                egress.permit(Purpose::Leads, rule);
            }
        }
        if let Some(url) = &config.keys_url {
            let mut rule = Rule::for_url(url);
            rule.loopback = true;
            egress.permit(Purpose::KeyRegistry, rule);
        }
        let (registry, _) = Allowlist::parse(&["registry.modelcontextprotocol.io".to_string()]);
        egress.permit(
            Purpose::Registry,
            Rule {
                allow: registry,
                ..Rule::default()
            },
        );
        egress
    }

    /// A policy for tests: loopback allowed, no feature rules.
    pub fn for_tests() -> Arc<Self> {
        let mut config = Config::for_tests();
        config.egress_allow_loopback = true;
        Arc::new(Self::new(&config, Arc::new(Settings::new(&config))))
    }

    pub fn settings(&self) -> &Arc<Settings> {
        &self.settings
    }

    /// Set a feature's rule (replacing the previous one).
    pub fn permit(&self, purpose: Purpose, rule: Rule) {
        self.rules
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(purpose, rule);
    }

    pub fn rule(&self, purpose: Purpose) -> Rule {
        self.rules
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&purpose)
            .cloned()
            .unwrap_or_default()
    }

    /// What `purpose` may reach, as every decision reads it: its rule, that
    /// rule's list merged with the global allowlist, and whether it may
    /// reach any host (never in public mode).
    fn scope(&self, purpose: Purpose) -> (Rule, Allowlist, bool) {
        let rule = self.rule(purpose);
        let (global, _) = self.allowlist();
        let merged = global.merged(&rule.allow);
        let unrestricted = rule.any && !self.public_mode;
        (rule, merged, unrestricted)
    }

    /// Does `purpose` permit any destination at all? `false` when it may not
    /// reach any host and neither the global allowlist nor its own rule
    /// names one: every call for it is then refused, whatever the URL. What
    /// one URL would be told is [`Egress::dry_check`].
    pub fn permits_any(&self, purpose: Purpose) -> bool {
        let (_, merged, unrestricted) = self.scope(purpose);
        unrestricted || !merged.is_empty()
    }

    /// What the policy would say to `url` for `purpose`, without calling it:
    /// the allowlists, the loopback switch and the checks on an IP literal.
    /// A name's addresses are checked again when a call is made.
    pub fn dry_check(&self, url: &str, purpose: Purpose) -> Value {
        let target = match parse_url(url, true) {
            Ok(t) => t,
            Err(e) => {
                return json!({ "url": url, "purpose": purpose.as_str(), "allowed": false, "reasons": [e] })
            }
        };
        let mut reasons: Vec<String> = Vec::new();
        let (rule, merged, unrestricted) = self.scope(purpose);
        let listed = merged.allows_host(&target.host, target.port)
            || target
                .ip
                .is_some_and(|ip| merged.allows_ip(ip, target.port));
        if !(unrestricted || listed) {
            reasons.push(format!(
                "{}:{} is not in the allowlist for purpose {} (RUSTYBIN_EGRESS_ALLOW, the egress.allow setting, or {})",
                target.host,
                target.port,
                purpose.as_str(),
                purpose.configured_by()
            ));
        }
        if let Some(why) = target.ip.and_then(forbidden_address) {
            reasons.push(format!("{} is always refused: {why}", target.host));
        }
        let loopback = target.ip.is_some_and(|ip| ip.is_loopback()) || target.host == "localhost";
        if loopback && !(self.loopback_allowed() || rule.loopback) {
            reasons.push(
                "loopback addresses need RUSTYBIN_EGRESS_ALLOW_LOOPBACK=true (the egress.allow_loopback setting)"
                    .into(),
            );
        }
        json!({
            "url": url,
            "origin": target.origin(),
            "purpose": purpose.as_str(),
            "allowed": reasons.is_empty(),
            "reasons": reasons,
            "rule": { "any": rule.any, "loopback": rule.loopback, "allow": rule.allow.describe() },
            "note": "A dry check of the policy: the addresses the host resolves to are checked again when a call is made (forbidden ranges, loopback).",
        })
    }

    /// The global allowlist (`egress.allow`: stored, else `RUSTYBIN_EGRESS_ALLOW`).
    pub fn allowlist(&self) -> (Allowlist, Vec<String>) {
        Allowlist::parse(&self.settings.list("egress.allow"))
    }

    pub fn loopback_allowed(&self) -> bool {
        self.settings.bool("egress.allow_loopback")
    }

    /// Check and resolve a destination for `purpose`.
    pub async fn resolve(&self, url: &str, purpose: Purpose) -> Result<Pinned, Refusal> {
        let target = match parse_url(url, true) {
            Ok(t) => t,
            Err(e) => {
                self.record(purpose, url_origin(url), Vec::new(), Err(&e));
                return Err(Refusal(e));
            }
        };
        let origin = target.origin();
        let (rule, merged, unrestricted) = self.scope(purpose);
        let pinned = pin_with(
            &target,
            if unrestricted { None } else { Some(&merged) },
            "RUSTYBIN_EGRESS_ALLOW",
        )
        .await;
        let addrs = match pinned {
            Ok(a) => a,
            Err(e) => {
                let e = format!(
                    "{e} (purpose {}: {})",
                    purpose.as_str(),
                    purpose.configured_by()
                );
                self.record(purpose, origin, Vec::new(), Err(&e));
                return Err(Refusal(e));
            }
        };
        if !(self.loopback_allowed() || rule.loopback) {
            if let Some(lo) = addrs.iter().find(|a| canonical(a.ip()).is_loopback()) {
                let e = format!(
                    "{} resolves to the loopback address {}: set RUSTYBIN_EGRESS_ALLOW_LOOPBACK=true (or the egress.allow_loopback setting) for local targets",
                    target.host,
                    lo.ip()
                );
                self.record(purpose, origin, Vec::new(), Err(&e));
                return Err(Refusal(e));
            }
        }
        self.record(purpose, origin, addrs.clone(), Ok(()));
        Ok(Pinned {
            url: url.trim().to_string(),
            target,
            addrs,
        })
    }

    /// A client for one resolved destination: pinned addresses (a resolver
    /// that knows the pinned name only), no system proxy, no redirects
    /// (a redirect could leave the allowed host), the TLS roots, timeouts.
    pub fn client(&self, pinned: &Pinned, timeout: Duration) -> Result<reqwest::Client, String> {
        install_crypto_provider();
        let mut builder = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(timeout)
            .connect_timeout(CONNECT_TIMEOUT)
            .user_agent(concat!("rustybin/", env!("CARGO_PKG_VERSION")));
        match tls_config() {
            Ok(tls) => builder = builder.use_preconfigured_tls(tls),
            Err(e) => tracing::warn!("egress: https unavailable ({e})"),
        }
        // Never a system proxy (it would resolve the name itself), and no
        // name the policy did not pin: the resolver answers the pinned host
        // only, whatever form the URL gives it (a trailing dot included).
        builder = builder
            .no_proxy()
            .dns_resolver(std::sync::Arc::new(PinnedResolver {
                host: pinned.target.host.clone(),
                addrs: pinned.addrs.clone(),
            }));
        builder.build().map_err(|e| e.to_string())
    }

    fn record(
        &self,
        purpose: Purpose,
        origin: String,
        addrs: Vec<SocketAddr>,
        outcome: Result<(), &str>,
    ) {
        let (allowed, reason) = match outcome {
            Ok(()) => (true, "allowed".to_string()),
            Err(e) => (false, e.to_string()),
        };
        let addrs: Vec<String> = addrs.iter().map(|a| a.to_string()).collect();
        if allowed {
            tracing::info!(
                target: "rustybin::egress",
                purpose = purpose.as_str(),
                %origin,
                addrs = %addrs.join(","),
                "egress allowed"
            );
        } else {
            tracing::warn!(
                target: "rustybin::egress",
                purpose = purpose.as_str(),
                %origin,
                "egress refused: {reason}"
            );
        }
        let mut ring = self.decisions.lock().unwrap_or_else(|e| e.into_inner());
        if ring.len() >= MAX_DECISIONS {
            ring.pop_front();
        }
        ring.push_back(Decision {
            at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            purpose,
            origin,
            addrs,
            allowed,
            reason,
        });
    }

    /// The last decisions, newest first.
    pub fn decisions(&self) -> Vec<Decision> {
        self.decisions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .rev()
            .cloned()
            .collect()
    }

    /// The policy as the instance sees it (`GET /_rustybin/egress`).
    pub fn view(&self) -> Value {
        let (allow, warnings) = self.allowlist();
        let (_, allow_source) = self.settings.get("egress.allow");
        let (_, loopback_source) = self.settings.get("egress.allow_loopback");
        let rules = self.rules.read().unwrap_or_else(|e| e.into_inner());
        let purposes: Vec<Value> = Purpose::ALL
            .iter()
            .map(|p| {
                let rule = rules.get(p).cloned().unwrap_or_default();
                json!({
                    "purpose": p.as_str(),
                    "title": p.title(),
                    "configured_by": p.configured_by(),
                    "allow": rule.allow.describe(),
                    "any": rule.any && !self.public_mode,
                    "loopback": rule.loopback,
                })
            })
            .collect();
        drop(rules);
        json!({
            "allow": allow.describe(),
            "allow_source": allow_source.as_str(),
            "allow_loopback": self.loopback_allowed(),
            "allow_loopback_source": loopback_source.as_str(),
            "public_mode": self.public_mode,
            "warnings": warnings,
            "always_refused": [
                "link-local addresses", "cloud metadata addresses", "the unspecified address",
                "multicast and broadcast addresses", "this instance's control plane (/_rustybin, /ui)",
                "loopback unless allowed",
            ],
            "purposes": purposes,
            "decisions": self.decisions(),
        })
    }
}

/// The scheme, host and port of a URL (for logs: never its path or query).
pub fn url_origin(url: &str) -> String {
    reqwest::Url::parse(url.trim())
        .ok()
        .and_then(|u| {
            let host = u.host_str()?.to_string();
            Some(match u.port() {
                Some(p) => format!("{}://{host}:{p}", u.scheme()),
                None => format!("{}://{host}", u.scheme()),
            })
        })
        .unwrap_or_else(|| "(invalid URL)".to_string())
}

/// Install the aws-lc-rs provider as the process default, once. A default
/// the program already chose stays: the error that reports it is ignored.
///
/// reqwest 0.12 with `rustls-tls-manual-roots-no-provider` looks up that
/// default when a client is built without a TLS configuration of its own
/// (a plain `reqwest::Client::new()`, or [`tls_config`] failing) and panics
/// with "No provider set" if none is installed. rustls builders that take an
/// explicit provider do not install one. Safe to call from every client
/// constructor and from tests that build a client without starting a server.
pub(crate) fn install_crypto_provider() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

/// HTTPS client configuration (public web roots, explicit crypto provider).
/// The process may have several rustls providers compiled in, so this names
/// its own and does not use the process-wide default. Only a client built
/// without this configuration does: see `install_crypto_provider`.
pub fn tls_config() -> Result<rustls::ClientConfig, rustls::Error> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Ok(rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth())
}

// ── Settings ────────────────────────────────────────────────────────

fn valid_allowlist(value: &Value) -> Result<(), String> {
    let items: Vec<String> = value
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let (_, warnings) = Allowlist::parse(&items);
    if warnings.is_empty() {
        Ok(())
    } else {
        Err(warnings.join("; "))
    }
}

/// The policy's settings (`egress.allow`, `egress.allow_loopback`).
pub fn specs() -> Vec<Spec> {
    vec![
        Spec::new(
            "egress.allow",
            "egress",
            "Allowed destinations",
            "Hosts, *.domain wildcards, IPs and CIDRs (each with an optional port) every outbound feature may reach, on top of each feature's own rule.",
            Kind::List {
                max_items: 200,
                max_len: MAX_ENTRY_LEN,
            },
            json!([]),
        )
        .env("RUSTYBIN_EGRESS_ALLOW", |c| {
            (!c.egress_allow.is_empty()).then(|| json!(c.egress_allow))
        })
        .check(valid_allowlist),
        Spec::new(
            "egress.allow_loopback",
            "egress",
            "Allow loopback",
            "Let outbound calls reach 127.0.0.1, ::1 and localhost (a mock MCP server or webhook on this machine). Off for anything shared.",
            Kind::Bool,
            json!(false),
        )
        .env("RUSTYBIN_EGRESS_ALLOW_LOOPBACK", |c| {
            c.egress_allow_loopback.then_some(json!(true))
        }),
    ]
}

// ── Route ───────────────────────────────────────────────────────────

async fn egress_handler(State(state): State<AppState>) -> Response {
    Json(state.egress.view()).into_response()
}

#[derive(Deserialize)]
struct CheckQuery {
    url: Option<String>,
    purpose: Option<String>,
}

/// The purpose a caller named, or the MCP relay's (the one a person most
/// often has to open up by hand).
pub fn purpose_named(name: Option<&str>) -> Result<Purpose, String> {
    let Some(name) = name else {
        return Ok(Purpose::McpRelay);
    };
    Purpose::ALL
        .iter()
        .copied()
        .find(|p| p.as_str() == name)
        .ok_or_else(|| {
            let all: Vec<&str> = Purpose::ALL.iter().map(|p| p.as_str()).collect();
            format!("unknown purpose {name:?}: one of {}", all.join(", "))
        })
}

async fn check_handler(State(state): State<AppState>, Query(q): Query<CheckQuery>) -> Response {
    let refuse =
        |error: String| (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response();
    let Some(url) = q.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) else {
        return refuse("name a url to check".into());
    };
    match purpose_named(q.purpose.as_deref()) {
        Ok(purpose) => Json(state.egress.dry_check(url, purpose)).into_response(),
        Err(error) => refuse(error),
    }
}

pub fn router(_state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/_rustybin/egress", get(egress_handler))
        .route("/_rustybin/egress/check", get(check_handler))
}

pub fn catalog() -> Vec<Endpoint> {
    vec![
        Endpoint::new(
            "/_rustybin/egress/check",
            &["GET"],
            category::CONTROL,
            "What the outbound policy would say to a URL, without calling it",
        )
        .permission(crate::rbac::Permission::SettingsRead)
        .description(
            "`url` and `purpose` (a feature's name, `mcp_relay` by default). Answers `allowed`, the \
             `reasons` for a refusal and the feature's rule. The addresses a name resolves to are \
             checked again when a call is made.",
        )
        .example(Example::get(
            "Could the relay reach this?",
            "/_rustybin/egress/check?url=https://api.example.com/",
        )),
        Endpoint::new(
        "/_rustybin/egress",
        &["GET"],
        category::CONTROL,
        "The outbound connection policy: the allowlist, each feature's rule and the last 100 decisions",
    )
.permission(crate::rbac::Permission::SettingsRead)
    .description(
        "Admin. `RUSTYBIN_EGRESS_ALLOW` (the `egress.allow` setting) applies to every outbound \
         feature; each feature adds its own rule when configured. Link-local, metadata, multicast \
         and unspecified addresses, this instance's control plane and (unless allowed) loopback \
         are always refused. Decisions carry the origin, the pinned addresses and the reason.",
    )
    .example(Example::get("Egress policy", "/_rustybin/egress")),
    ]
}

pub fn openapi_paths() -> Value {
    json!({
        "/_rustybin/egress/check": {
            "get": {
                "tags": ["Control Plane"],
                "summary": "Dry check of a URL against the outbound policy",
                "description": "What the policy would say to `url` for `purpose`, without calling it. The addresses a name resolves to are checked again when a call is made.",
                "operationId": "checkRustybinEgress",
                "parameters": [
                    { "name": "url", "in": "query", "required": true, "schema": { "type": "string" } },
                    { "name": "purpose", "in": "query", "required": false, "schema": { "type": "string", "default": "mcp_relay" } }
                ],
                "responses": {
                    "200": { "description": "The answer", "content": { "application/json": { "schema": {
                        "type": "object",
                        "properties": {
                            "url": { "type": "string" }, "origin": { "type": "string" }, "purpose": { "type": "string" },
                            "allowed": { "type": "boolean" },
                            "reasons": { "type": "array", "items": { "type": "string" } },
                            "rule": { "type": "object" }, "note": { "type": "string" }
                        }
                    } } } },
                    "400": { "description": "No url, or an unknown purpose" },
                    "401": { "description": "Admin token required" }
                }
            }
        },
        "/_rustybin/egress": {
            "get": {
                "tags": ["Control Plane"],
                "summary": "Outbound connection policy",
                "description": "The allowlist as the instance sees it, where it comes from, each feature's own rule, and the last 100 decisions (newest first). Admin.",
                "operationId": "getRustybinEgress",
                "responses": {
                    "200": { "description": "Policy", "content": { "application/json": { "schema": {
                        "type": "object",
                        "properties": {
                            "allow": { "type": "array", "items": { "type": "string" } },
                            "allow_source": { "type": "string", "enum": ["stored", "env", "default"] },
                            "allow_loopback": { "type": "boolean" },
                            "allow_loopback_source": { "type": "string", "enum": ["stored", "env", "default"] },
                            "public_mode": { "type": "boolean" },
                            "warnings": { "type": "array", "items": { "type": "string" } },
                            "always_refused": { "type": "array", "items": { "type": "string" } },
                            "purposes": { "type": "array", "items": { "type": "object", "properties": {
                                "purpose": { "type": "string" }, "title": { "type": "string" }, "configured_by": { "type": "string" },
                                "allow": { "type": "array", "items": { "type": "string" } }, "any": { "type": "boolean" }, "loopback": { "type": "boolean" } } } },
                            "decisions": { "type": "array", "items": { "type": "object", "properties": {
                                "at": { "type": "string", "format": "date-time" }, "purpose": { "type": "string" }, "origin": { "type": "string" },
                                "addrs": { "type": "array", "items": { "type": "string" } }, "allowed": { "type": "boolean" }, "reason": { "type": "string" } } } }
                        }
                    } } } },
                    "401": { "description": "Admin token required" }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{body_json, get_request, test_app_with, test_state_with};
    use tower::ServiceExt;

    fn policy(allow: &[&str], loopback: bool, public: bool) -> Egress {
        let mut config = Config::for_tests();
        config.egress_allow = allow.iter().map(|s| s.to_string()).collect();
        config.egress_allow_loopback = loopback;
        config.public_mode = public;
        Egress::new(&config, Arc::new(Settings::new(&config)))
    }

    /// No unit test leaves this machine: a host name is never handed to the
    /// system resolver, so a route that reaches out by default (browsing the
    /// public MCP registry, say) answers the same refusal with or without a
    /// network, whoever calls it.
    #[tokio::test]
    async fn the_unit_tests_resolve_no_public_name() {
        for host in ["localhost", "app.localhost", "127.0.0.1", "::1"] {
            let found = lookup(host, 80).await.expect(host);
            assert!(
                !found.is_empty() && found.iter().all(|a| a.ip().is_loopback()),
                "{host}: {found:?}"
            );
        }
        for host in [
            "registry.modelcontextprotocol.io",
            "github.com",
            "example.com",
        ] {
            assert!(lookup(host, 443).await.is_err(), "{host} resolved");
        }
        // The registry's host is allowed by default: what stops the fetch is
        // the resolver, before any packet.
        let e = policy(&[], false, false);
        let err = e
            .resolve(
                "https://registry.modelcontextprotocol.io/v0.1/servers",
                Purpose::Registry,
            )
            .await
            .expect_err("no network in a unit test");
        assert!(err.0.contains("cannot resolve"), "{}", err.0);
    }

    #[tokio::test]
    async fn the_global_list_and_loopback_switch() {
        let e = policy(&["127.0.0.1"], false, false);
        let err = e
            .resolve("http://127.0.0.1:9/x", Purpose::Assist)
            .await
            .expect_err("loopback refused");
        assert!(err.0.contains("RUSTYBIN_EGRESS_ALLOW_LOOPBACK"), "{err}");
        let e = policy(&["127.0.0.1"], true, false);
        let p = e
            .resolve("http://127.0.0.1:9/x?token=t", Purpose::Assist)
            .await
            .expect("allowed");
        assert_eq!(p.addrs, vec!["127.0.0.1:9".parse().expect("addr")]);
        let err = e
            .resolve("http://10.9.9.9/x", Purpose::Assist)
            .await
            .expect_err("not listed");
        assert!(err.0.contains("not in RUSTYBIN_EGRESS_ALLOW"), "{err}");
        assert!(err.0.contains("purpose assist"), "{err}");
        let d = e.decisions();
        assert_eq!(d.len(), 2, "newest first");
        assert_eq!(d[0].origin, "http://10.9.9.9");
        assert!(!d[0].allowed);
        assert_eq!(d[1].origin, "http://127.0.0.1:9", "no path or query kept");
        assert!(d[1].allowed);
        assert_eq!(d[1].addrs, vec!["127.0.0.1:9"]);
    }

    #[tokio::test]
    async fn nothing_allowed_refuses_and_names_the_variable() {
        let e = policy(&[], true, false);
        let err = e
            .resolve("https://api.example.com/v1", Purpose::McpRelay)
            .await
            .expect_err("empty");
        assert!(err.0.contains("set RUSTYBIN_EGRESS_ALLOW"), "{err}");
        let err = e
            .resolve("http://169.254.169.254/latest", Purpose::McpRelay)
            .await
            .expect_err("metadata");
        assert!(err.0.contains("RUSTYBIN_EGRESS_ALLOW"), "{err}");
        let err = e
            .resolve("http://127.0.0.1:8080/_rustybin/config", Purpose::McpRelay)
            .await
            .expect_err("control plane");
        assert!(err.0.contains("control plane"), "{err}");
        let err = e
            .resolve("http://user:pw@127.0.0.1/x", Purpose::McpRelay)
            .await
            .expect_err("credentials");
        assert!(err.0.contains("credentials"), "{err}");
    }

    #[tokio::test]
    async fn feature_rules_add_to_the_global_list_and_any_never_in_public_mode() {
        let e = policy(&[], false, false);
        // A legacy feature: its own list allows loopback.
        e.permit(
            Purpose::Leads,
            Rule {
                allow: Allowlist::parse(&["127.0.0.1:7777".into()]).0,
                any: false,
                loopback: true,
            },
        );
        assert!(e
            .resolve("http://127.0.0.1:7777/hook", Purpose::Leads)
            .await
            .is_ok());
        assert!(e
            .resolve("http://127.0.0.1:7778/hook", Purpose::Leads)
            .await
            .is_err());
        assert!(
            e.resolve("http://127.0.0.1:7777/hook", Purpose::Assist)
                .await
                .is_err(),
            "a rule is per purpose"
        );
        // `any` skips the lists but not the forbidden addresses.
        e.permit(
            Purpose::A2aPush,
            Rule {
                any: true,
                loopback: true,
                ..Rule::default()
            },
        );
        assert!(e
            .resolve("http://127.0.0.1:1/x", Purpose::A2aPush)
            .await
            .is_ok());
        let err = e
            .resolve("http://169.254.169.254/x", Purpose::A2aPush)
            .await
            .expect_err("metadata");
        assert!(err.0.contains("metadata"), "{err}");
        let public = policy(&[], false, true);
        public.permit(
            Purpose::A2aPush,
            Rule {
                any: true,
                loopback: true,
                ..Rule::default()
            },
        );
        assert!(public
            .resolve("http://127.0.0.1:1/x", Purpose::A2aPush)
            .await
            .is_err());
        assert_eq!(public.view()["purposes"][4]["any"], false);
    }

    #[test]
    fn the_configured_features_get_their_rules() {
        let mut config = Config::for_tests();
        config.a2a_push_allowlist = vec!["hooks.example.com".into(), "bad entry".into()];
        config.keys_url = Some("https://keys.example.net:8443/registry?x=1".into());
        config.self_service.enabled = true;
        config.self_service.leads_webhook_url = Some("http://[::1]:9000/leads".into());
        config.self_service.privacy_url = Some("https://example.com/p".into());
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert_eq!(
            e.rule(Purpose::A2aPush).allow.describe(),
            vec!["hooks.example.com"]
        );
        assert_eq!(
            e.rule(Purpose::KeyRegistry).allow.describe(),
            vec!["keys.example.net:8443"]
        );
        assert_eq!(e.rule(Purpose::Leads).allow.describe(), vec!["[::1]:9000"]);
        assert!(e.rule(Purpose::Leads).loopback);
        assert_eq!(
            e.rule(Purpose::Registry).allow.describe(),
            vec!["registry.modelcontextprotocol.io"]
        );
        assert!(e.rule(Purpose::McpRelay).allow.is_empty());
        assert_eq!(
            url_entry("http://example.org/x"),
            Some("example.org:80".into())
        );
        assert_eq!(url_entry("nope"), None);
    }

    #[test]
    fn a_purpose_permits_something_only_when_a_host_is_named() {
        // No default and an empty allowlist: nothing, whatever the URL.
        let config = Config::for_tests();
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert!(!e.permits_any(Purpose::ClientMetadata));
        assert!(!e.permits_any(Purpose::McpRelay));
        // A purpose with a default of its own does.
        assert!(e.permits_any(Purpose::Registry));
        // The loopback switch names no host.
        let mut config = Config::for_tests();
        config.egress_allow_loopback = true;
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert!(!e.permits_any(Purpose::ClientMetadata));
        // The global allowlist counts for every purpose.
        let mut config = Config::for_tests();
        config.egress_allow = vec!["clients.example".into()];
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert!(e.permits_any(Purpose::ClientMetadata));
        // A rule that reaches any host does, but never in public mode.
        let mut config = Config::for_tests();
        config.a2a_push_allowlist = Vec::new();
        config.a2a_push_allow_all = true;
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert!(e.permits_any(Purpose::A2aPush));
        config.public_mode = true;
        let e = Egress::new(&config, Arc::new(Settings::new(&config)));
        assert!(!e.permits_any(Purpose::A2aPush));
        // It agrees with what a dry check says of a URL.
        assert_eq!(
            e.dry_check("https://clients.example/c.json", Purpose::A2aPush)["allowed"],
            false
        );
    }

    #[tokio::test]
    async fn the_setting_overrides_the_environment_and_is_validated() {
        let e = policy(&["env.example.com"], false, false);
        assert_eq!(e.view()["allow"], json!(["env.example.com"]));
        assert_eq!(e.view()["allow_source"], "env");
        e.settings()
            .update(
                [(
                    "egress.allow".to_string(),
                    json!(["stored.example.com:443"]),
                )]
                .into_iter()
                .collect(),
                Default::default(),
                "test",
            )
            .expect("set");
        assert_eq!(e.view()["allow"], json!(["stored.example.com:443"]));
        assert_eq!(e.view()["allow_source"], "stored");
        let err = e
            .settings()
            .update(
                [("egress.allow".to_string(), json!(["not a host"]))]
                    .into_iter()
                    .collect(),
                Default::default(),
                "test",
            )
            .expect_err("invalid");
        assert!(format!("{err:?}").contains("not a host"));
    }

    #[tokio::test]
    async fn the_ring_is_bounded() {
        let e = policy(&[], false, false);
        for i in 0..(MAX_DECISIONS + 20) {
            let _ = e
                .resolve(&format!("http://10.0.0.{}/x", i % 250), Purpose::Git)
                .await;
        }
        assert_eq!(e.decisions().len(), MAX_DECISIONS);
    }

    #[test]
    fn a_pinned_client_builds() {
        let e = policy(&["example.com"], false, false);
        let pinned = Pinned {
            url: "https://example.com/".into(),
            target: parse_target_url("https://example.com/").expect("target"),
            addrs: vec!["192.0.2.1:443".parse().expect("addr")],
        };
        assert!(e.client(&pinned, Duration::from_secs(5)).is_ok());
    }

    #[tokio::test]
    async fn the_route_needs_the_admin_token() {
        let mut config = Config::for_tests();
        config.admin_token = Some("adm".into());
        config.egress_allow = vec!["*.example.com".into()];
        let app = test_app_with(test_state_with(config));
        let resp = app
            .clone()
            .oneshot(get_request("/_rustybin/egress"))
            .await
            .expect("resp");
        assert_eq!(resp.status(), axum::http::StatusCode::UNAUTHORIZED);
        let mut req = get_request("/_rustybin/egress");
        req.headers_mut().insert(
            "x-rustybin-admin-token",
            axum::http::HeaderValue::from_static("adm"),
        );
        let v = body_json(app.oneshot(req).await.expect("resp")).await;
        assert_eq!(v["allow"], json!(["*.example.com"]));
        assert_eq!(
            v["purposes"].as_array().expect("purposes").len(),
            Purpose::ALL.len()
        );
    }

    #[tokio::test]
    async fn the_dry_check_says_what_a_call_would_meet() {
        let mut config = Config::for_tests();
        config.admin_token = Some("adm".into());
        config.egress_allow = vec!["*.example.com".into()];
        let app = test_app_with(test_state_with(config));
        let check = |query: &'static str, token: bool| {
            let app = app.clone();
            async move {
                let mut req = get_request(&format!("/_rustybin/egress/check?{query}"));
                if token {
                    req.headers_mut().insert(
                        "x-rustybin-admin-token",
                        axum::http::HeaderValue::from_static("adm"),
                    );
                }
                let resp = app.oneshot(req).await.expect("resp");
                (resp.status().as_u16(), body_json(resp).await)
            }
        };
        let (status, _) = check("url=https://api.example.com/", false).await;
        assert_eq!(status, 401);

        let (status, v) = check("url=https://api.example.com/v1&purpose=git", true).await;
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["allowed"], true, "{v}");
        assert_eq!(v["purpose"], "git");
        assert_eq!(v["origin"], "https://api.example.com");

        // The relay is the default purpose, as in `check_egress`.
        let (status, v) = check("url=https://other.test/", true).await;
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["allowed"], false);
        assert_eq!(v["purpose"], "mcp_relay");
        assert!(v["reasons"][0]
            .as_str()
            .expect("a reason")
            .contains("allowlist"));

        // A refusal the allowlist cannot lift, and one that names its switch.
        let (_, v) = check("url=http://169.254.169.254/", true).await;
        assert_eq!(v["allowed"], false);
        assert!(v.to_string().contains("always refused"), "{v}");
        let (_, v) = check("url=http://127.0.0.1:1/", true).await;
        assert!(v.to_string().contains("loopback"), "{v}");

        // Not a URL is an answer about the URL; a wrong purpose is the caller's.
        let (status, v) = check("url=not%20a%20url", true).await;
        assert_eq!(status, 200, "{v}");
        assert_eq!(v["allowed"], false);
        let (status, v) = check("url=https://a.example.com/&purpose=nope", true).await;
        assert_eq!(status, 400, "{v}");
        assert!(v["error"].as_str().expect("error").contains("git"), "{v}");
        let (status, _) = check("purpose=git", true).await;
        assert_eq!(status, 400);
    }

    /// The "verify first" finding: a name with a trailing dot must connect to
    /// the pinned address, never re-resolve through the system's DNS, and a
    /// client answers no name but the pinned one.
    #[tokio::test]
    async fn a_trailing_dot_still_connects_to_the_pinned_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        const ROOT: &str = "/";
        tokio::spawn(async move {
            let app = axum::Router::new().route(ROOT, axum::routing::get(|| async { "pinned" }));
            let _ = axum::serve(listener, app).await;
        });
        let e = policy(&["rebind.invalid"], true, false);
        let target =
            parse_url(&format!("http://rebind.invalid.:{}/", addr.port()), true).expect("parse");
        assert_eq!(target.host, "rebind.invalid");
        let pinned = Pinned {
            url: format!("http://rebind.invalid.:{}/", addr.port()),
            target,
            addrs: vec![addr],
        };
        let client = e.client(&pinned, Duration::from_secs(5)).expect("client");
        let body = client
            .get(&pinned.url)
            .send()
            .await
            .expect("sent to the pinned address")
            .text()
            .await
            .expect("body");
        assert_eq!(body, "pinned");
        // Another name through the same client: refused by the resolver.
        let err = client
            .get(format!("http://elsewhere.invalid:{}/", addr.port()))
            .send()
            .await
            .expect_err("not pinned");
        assert!(
            err.is_connect() || err.to_string().contains("error"),
            "{err}"
        );
    }

    #[test]
    fn addresses_embedding_a_forbidden_ipv4_are_forbidden() {
        for (ip, why) in [
            ("64:ff9b::a9fe:a9fe", "metadata"),
            ("2002:a9fe:a9fe::1", "metadata"),
            ("::a9fe:a9fe", "metadata"),
            ("100.100.100.200", "metadata"),
            ("192.0.0.192", "metadata"),
            ("168.63.129.16", "metadata"),
            ("::ffff:168.63.129.16", "metadata"),
            ("64:ff9b::a9fe:1", "link-local"),
            ("2002:e000:1::", "multicast"),
        ] {
            let ip: IpAddr = ip.parse().expect("ip");
            let got = forbidden_address(ip).unwrap_or("allowed");
            assert!(got.contains(why), "{ip}: {got}");
        }
        assert!(canonical("64:ff9b::7f00:1".parse().expect("ip")).is_loopback());
        assert!(canonical("::1".parse().expect("ip")).is_loopback());
        assert_eq!(forbidden_address("2001:db8::1".parse().expect("ip")), None);
        assert!(private_address("10.1.2.3".parse().expect("ip")));
        assert!(private_address("100.64.0.1".parse().expect("ip")));
        assert!(private_address("fd12::1".parse().expect("ip")));
        assert!(private_address("64:ff9b::c0a8:101".parse().expect("ip")));
        assert!(!private_address("93.184.216.34".parse().expect("ip")));
        let (list, _) = Allowlist::parse(&["*.example.com".into(), "api.example.org".into()]);
        assert_eq!(list.host_match("a.example.com", 443), Some(true));
        assert_eq!(list.host_match("api.example.org", 443), Some(false));
        assert_eq!(list.host_match("example.com", 443), None);
    }

    #[test]
    fn dot_segments_cannot_reach_the_control_plane() {
        for p in [
            "/api/../_rustybin/x",
            "/a/./b/../../_rustybin",
            "/%2e%2e/_rustybin",
            "/x/..%2f_rustybin",
            "/UI/../ui/",
            "/a\\..\\_rustybin",
        ] {
            assert!(is_control_prefix(p), "{p}");
        }
        assert!(!is_control_prefix("/api/_rustybinish"));
        assert_eq!(normalise_path("/a/b/../c?x=/_rustybin"), "/a/c");
    }

    #[test]
    fn a_reqwest_client_builds_without_starting_a_server() {
        install_crypto_provider();
        reqwest::Client::builder().build().expect("reqwest client");
    }
}
