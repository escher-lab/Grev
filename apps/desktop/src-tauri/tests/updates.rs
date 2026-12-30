//! Looking for a new version, fetching it and checking it, with a small server on this computer in the
//! place of GitHub.
//!
//! These have a program of their own, as they start a stand-in for the app. What they are linked with
//! then needs a manifest, which `build.rs` gives to the programs in this folder only.
//!
//! What is offered here is for Windows, and so only Windows finds it in the list.
#![cfg(windows)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use grev_app::{AppError, Moment, Releases, Updates, Version};
use grev_desktop_lib::OnGitHub;
use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

/// The public half of a key that was made for these tests alone, and has signed this file, once
/// as version 0.2.0 and once as 0.1.0. The other half is gone.
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDMzQzU1QUUwOTZGNUE5RDAKUldUUXFmV1c0RnJGTTBNNG4vMFh3MXlscTYyMFJLN05BRzNHdHRMVGdQSnBsTHpBUFpUd3d3d0MK";
const FILE: &[u8] = b"made for the tests of updates\n";
const AS_0_2_0: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUUXFmV1c0RnJGTXloVFNlVDQyYkw3Y0liaWlKVWY4dkpZU1ZQdzFZZno2VVZYYmp5Z3p3QzdvTWJ4SUUvV2xzci9NbzJjTlFoZjM2REJuV0FJZEVrVWtrZ0ZwcTRaVEEwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTkzMzUxCWZpbGU6dGVzdGVkLmV4ZQl2ZXJzaW9uOjAuMi4wCmpLdkZFaFQ4WVRjVldLeldhQUpqeEhOak5VWjJuNVc3NkltanZwRjJWcVJUOS9rbk02Tm04ajYzNEZMdGMzS1Z0K0tVSng2YmFUNDdQNi9UajIzdEJBPT0K";
const AS_0_1_0: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUUXFmV1c0RnJGTXdtanVyYkdMMFF6cUNHdkZ4RGUxL0JiNldkZU1aTklzR1EySlN5V2tPMnZjOHNtVnpkRllVelN4WXh6eitiL2UvYTNEK2RkUFhqTUVPQmt6NU85NlFrPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTkzMzUyCWZpbGU6dGVzdGVkLmV4ZQl2ZXJzaW9uOjAuMS4wCnFZaTR4c3pNWnRGcnA0RXFIMCtkWUVPcEFnZUJiOENzK1dGckNsa3BKSVl2ZlJDYWNXOHJMT2JPMEpwTHZiZisrRGV5K1FiQllpWG96VG5DR3F3bkFBPT0K";

/// A server on this computer in the place of GitHub.
struct Server {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Answers what `answer` does, which is given the server's own address and what was asked
    /// for.
    fn start(answer: impl Fn(&str, &str) -> (u16, Vec<u8>) + Send + 'static) -> Self {
        Self::with(move |address, path, stream| {
            let (status, body) = answer(address, path);
            let head = head(status, body.len());
            let _ = stream.write_all(&[head.as_bytes(), &body].concat());
        })
    }

    fn with(answer: impl Fn(&str, &str, &mut TcpStream) + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let (own, heard) = (address.clone(), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(first)) = lines.next() else {
                    continue;
                };
                while lines
                    .next()
                    .is_some_and(|line| line.is_ok_and(|line| !line.is_empty()))
                {}
                let path = first.split(' ').nth(1).unwrap_or_default().to_owned();
                heard.lock().unwrap().push(path.clone());
                answer(&own, &path, &mut stream);
            }
        });
        Self { address, asked }
    }

    /// One that offers `version`, whose installer has this signature.
    fn offering(version: &'static str, signature: &'static str, file: &'static [u8]) -> Self {
        Self::start(move |address, path| match path {
            "/latest.json" => (200, list(address, version, signature)),
            "/Grev.exe" => (200, file.to_vec()),
            _ => (404, Vec::new()),
        })
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// Grev, as it would look for new versions here.
    fn grev(&self, key: &str) -> tauri::App<MockRuntime> {
        let mut context = mock_context(noop_assets());
        let updater = json!({
            "endpoints": [format!("{}/latest.json", self.address)],
            "dangerousInsecureTransportProtocol": true,
            "requireSignedVersion": true,
            "pubkey": key,
        });
        let plugins = &mut context.config_mut().plugins.0;
        plugins.insert("updater".to_owned(), updater);
        mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap()
    }
}

fn head(status: u16, length: usize) -> String {
    format!("HTTP/1.1 {status} -\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
}

fn list(address: &str, version: &str, signature: &str) -> Vec<u8> {
    let list = json!({
        "version": version,
        "notes": "- Something new.",
        "pub_date": "2027-01-15T10:00:00Z",
        "platforms": {
            "windows-x86_64": { "url": format!("{address}/Grev.exe"), "signature": signature },
        },
    });
    list.to_string().into_bytes()
}

#[test]
fn a_later_version_is_found_fetched_and_checked_against_the_key() {
    let server = Server::offering("0.2.0", AS_0_2_0, FILE);
    let grev = server.grev(KEY);
    let releases = OnGitHub(grev.handle().clone());

    let found = releases.look().unwrap().expect("there is a later version");
    assert_eq!(found.version, "0.2.0");
    assert_eq!(found.came_out.as_deref(), Some("2027-01-15T10:00:00Z"));
    assert_eq!(found.notes, "- Something new.");
    assert_eq!(server.asked(), ["/latest.json"]);

    let mut went = Vec::new();
    let installer = releases
        .fetch(&found, &mut |done, all| went.push((done, all)), &|| Ok(()))
        .unwrap();
    assert_eq!(installer, FILE);
    assert_eq!(went.last(), Some(&(1, 1)));
    assert_eq!(server.asked(), ["/latest.json", "/Grev.exe"]);
}

#[test]
fn an_installer_that_was_not_signed_for_what_it_says_it_is_is_refused() {
    let configured: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let own = configured["plugins"]["updater"]["pubkey"].as_str().unwrap();
    for (what, key, signature, file) in [
        ("another file", KEY, AS_0_2_0, &b"something else\n"[..]),
        ("an older version by a later name", KEY, AS_0_1_0, FILE),
        ("another's key", own, AS_0_2_0, FILE),
        ("no signature", KEY, "bm90aGluZw==", FILE),
        ("not even that", KEY, "", FILE),
    ] {
        let server = Server::offering("0.2.0", signature, file);
        let grev = server.grev(key);
        let releases = OnGitHub(grev.handle().clone());
        let found = releases.look().unwrap().expect(what);
        let refused = releases.fetch(&found, &mut |_, _| {}, &|| Ok(()));
        assert_eq!(
            refused.unwrap_err().report().code,
            "update.refused",
            "{what}"
        );
    }
}

#[test]
fn only_a_later_version_is_one() {
    for version in ["0.1.0", "0.0.9"] {
        let server = Server::offering(version, AS_0_2_0, FILE);
        let grev = server.grev(KEY);
        assert_eq!(OnGitHub(grev.handle().clone()).look().unwrap(), None);
    }
}

#[test]
fn whether_nobody_answered_or_nothing_was_there_is_told_apart() {
    let reason = |server: &Server| {
        let grev = server.grev(KEY);
        let error = OnGitHub(grev.handle().clone()).look().unwrap_err().report();
        assert_eq!(error.code, "update.unreachable");
        error.details["reason"].clone()
    };
    // Before the first release there is no list.
    assert_eq!(reason(&Server::start(|_, _| (404, Vec::new()))), "missing");
    assert_eq!(reason(&Server::start(|_, _| (500, Vec::new()))), "missing");
    // As where a hotel asks its guests to sign in first.
    let page = b"<html>Welcome to our hotel</html>";
    assert_eq!(
        reason(&Server::start(|_, _| (200, page.to_vec()))),
        "missing"
    );
    let hangs_up = Server::with(|_, _, _| {});
    assert_eq!(reason(&hangs_up), "offline");
    let gone = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let nobody = Server {
        address: format!("http://{gone}"),
        asked: Arc::default(),
    };
    assert_eq!(reason(&nobody), "offline");
}

#[test]
fn fetching_ends_as_soon_as_somebody_stops_it() {
    const HALF: usize = 512 * 1024;
    // It sends half of the installer, and then nothing more.
    let server = Server::with(|address, path, stream| {
        if path == "/latest.json" {
            let list = list(address, "0.2.0", AS_0_2_0);
            let _ = stream.write_all(&[head(200, list.len()).as_bytes(), &list].concat());
        } else {
            let _ = stream.write_all(head(200, 2 * HALF).as_bytes());
            let _ = stream.write_all(&vec![0; HALF]);
            std::thread::sleep(Duration::from_secs(60));
        }
    });
    let grev = server.grev(KEY);
    let releases = OnGitHub(grev.handle().clone());
    let found = releases.look().unwrap().unwrap();
    let come = std::cell::Cell::new(0);
    let began = Instant::now();

    let stopped = releases.fetch(
        &found,
        &mut |done, all| {
            assert_eq!(all, 1024);
            come.set(done);
        },
        &|| match come.get() {
            512 => Err(AppError::Stopped),
            _ => Ok(()),
        },
    );

    assert!(matches!(stopped, Err(AppError::Stopped)), "{stopped:?}");
    assert!(began.elapsed() < Duration::from_secs(15));
}

#[test]
fn nothing_is_asked_of_the_network_before_somebody_says_yes_and_then_once_a_day() {
    let settings = tempfile::tempdir().unwrap();
    let server = Server::offering("0.2.0", AS_0_2_0, FILE);
    let grev = server.grev(KEY);
    let running = Version::parse("0.1.0").unwrap();
    let started = || {
        let releases = Box::new(OnGitHub(grev.handle().clone()));
        Updates::new(settings.path(), running, releases)
    };
    let now = Moment::now();

    // As often as Grev is started, and also once the answer was no.
    for _ in 0..3 {
        let updates = started();
        assert_eq!(updates.view(&now).allowed, None);
        assert!(!updates.tend(&now).unwrap());
    }
    started().allow(false).unwrap();
    assert!(!started().tend(&now).unwrap());
    assert!(server.asked().is_empty(), "{:?}", server.asked());

    started().allow(true).unwrap();
    assert!(started().tend(&now).unwrap());
    assert!(!started().tend(&now).unwrap());
    let offer = started().view(&now).offer.expect("a later version");
    assert_eq!(offer.version, "0.2.0");
    // The installer is not fetched before somebody asks for it.
    assert_eq!(server.asked(), ["/latest.json"]);
}
