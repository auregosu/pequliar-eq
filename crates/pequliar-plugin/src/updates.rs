// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Looks for a newer version on GitHub. This only happens when the user opens the
//! "about" window, and once is enough for all instances of the plugin.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use rustls::crypto::{CryptoProvider, ring};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

/// Where the source code is.
pub const SOURCE: &str = "https://github.com/auregosu/pequliar-eq";
/// Where people can download the newest version.
pub const DOWNLOADS: &str = "https://github.com/auregosu/pequliar-eq/releases/latest";
/// The same page for programs.
const NEWEST: &str = "https://api.github.com/repos/auregosu/pequliar-eq/releases/latest";
const OWN_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The DAW may have to wait this long if the user closes it in the meantime.
const PATIENCE: Duration = Duration::from_secs(4);

/// What is known about newer versions.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// Nobody has asked yet.
    Unknown,
    /// Somebody has asked at this time.
    Looking(Instant),
    /// This is the newest version.
    UpToDate,
    /// There is a newer version, with this name.
    Newer(String),
    /// GitHub didn't answer.
    Failed,
}

static UPDATE: Mutex<Update> = Mutex::new(Update::Unknown);

fn set(update: Update) {
    *UPDATE.lock().unwrap_or_else(PoisonError::into_inner) = update;
}

pub fn current() -> Update {
    let update = UPDATE.lock().unwrap_or_else(PoisonError::into_inner);
    update.clone()
}

/// Whether somebody should call [`look`] now. After that, everybody else can wait for
/// the answer.
pub fn start() -> bool {
    let is_needed = match current() {
        Update::Unknown | Update::Failed => true,
        // The instance that wanted to look may be gone.
        Update::Looking(since) => since.elapsed() > 2 * PATIENCE,
        Update::UpToDate | Update::Newer(_) => false,
    };
    if is_needed {
        set(Update::Looking(Instant::now()));
    }
    is_needed
}

/// Asks GitHub. This can take some seconds, so only call it on a thread that has time.
pub fn look() {
    set(match newest_version(NEWEST, PATIENCE) {
        Some(newest) if is_newer(&newest, OWN_VERSION) => Update::Newer(newest),
        Some(_) => Update::UpToDate,
        None => Update::Failed,
    });
}

/// The name of the newest version, without the "v".
fn newest_version(address: &str, patience: Duration) -> Option<String> {
    let certificates = TlsConfig::builder()
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(cryptography())
        .build();
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(patience))
        // GitHub only answers programs that say who they are.
        .user_agent(format!("pequliar-eq/{OWN_VERSION}"))
        .tls_config(certificates)
        .build()
        .into();
    let mut answer = agent.get(address).call().ok()?;
    let answer = answer.body_mut().read_to_string().ok()?;
    let release: serde_json::Value = serde_json::from_str(&answer).ok()?;
    let name = release.get("tag_name")?.as_str()?;
    // Whatever else this could be, it isn't a version.
    let name = name.trim_start_matches('v');
    numbers(name).map(|_| name.to_owned())
}

#[expect(
    deprecated,
    reason = "It isn't safe against the quantum computers of the future. That matters for \
              secrets, but not for a public version number, and the alternative is 2 MB larger."
)]
fn cryptography() -> Arc<CryptoProvider> {
    Arc::new(ring::default_provider())
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version) > numbers(than)
}

/// The three numbers of a version such as "0.2.0".
fn numbers(version: &str) -> Option<[u32; 3]> {
    let numbers: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    numbers.ok()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Stands in for GitHub, and answers one question. Returns its address, and later
    /// the question.
    fn server(answer: Option<String>) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/latest", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let mut question = Vec::new();
            let mut part = [0; 1024];
            while !question.ends_with(b"\r\n\r\n") {
                let length = connection.read(&mut part).unwrap();
                question.extend(&part[..length]);
            }
            match answer {
                Some(answer) => connection.write_all(answer.as_bytes()).unwrap(),
                // Waits until the other side gives up.
                None => drop(connection.read(&mut part)),
            }
            String::from_utf8(question).unwrap()
        });
        (address, thread)
    }

    fn page(status: &str, body: &str) -> Option<String> {
        let length = body.len();
        let head = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n");
        Some(head + body)
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(is_newer("0.2.0", "0.1.5"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.1.5", "0.1.5"));
        assert!(!is_newer("0.1.4", "0.1.5"));
        assert!(numbers(OWN_VERSION).is_some());
    }

    #[test]
    fn the_newest_version_is_found() {
        let body = r#"{"tag_name": "v1.2.3", "name": "Something else"}"#;
        let (address, server) = server(page("200 OK", body));
        let newest = newest_version(&address, PATIENCE);
        assert_eq!(newest.as_deref(), Some("1.2.3"));
        let question = server.join().unwrap().to_lowercase();
        assert!(question.contains("user-agent: pequliar-eq/"), "{question}");
    }

    #[test]
    fn strange_answers_do_no_harm() {
        for answer in [
            page("404 Not Found", r#"{"message": "Not Found"}"#),
            page("200 OK", "<html>Please log in to this network</html>"),
            page("200 OK", r#"{"tag_name": "v1.2.3<b>"}"#),
            page("200 OK", r#"{"tag_name": 7}"#),
        ] {
            let (address, server) = server(answer);
            assert_eq!(newest_version(&address, PATIENCE), None);
            server.join().unwrap();
        }
    }

    #[test]
    fn nobody_waits_forever() {
        let (address, server) = server(None);
        let start = Instant::now();
        assert_eq!(newest_version(&address, Duration::from_millis(200)), None);
        assert!(start.elapsed() < Duration::from_secs(2));
        server.join().unwrap();
    }
}
