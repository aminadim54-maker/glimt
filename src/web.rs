//! Spotify on the web in a window of its own, where ads are over in a moment. No program may add an extension to the user's
//! browser, so Glimt starts one with a profile of its own and gives it the same script through a pipe that only the two of them have.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Release};
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows::Win32::System::Pipes::CreatePipe;

const SPOTIFY: &str = "https://open.spotify.com/";
const SKIP: &str = include_str!("../spotify-web/skip.js");

/// Edge is there on every Windows 11.
fn browser() -> Option<PathBuf> {
    let places = [("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"), ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"), ("ProgramFiles", r"Google\Chrome\Application\chrome.exe")];
    places.into_iter().filter_map(|(root, path)| Some(PathBuf::from(std::env::var_os(root)?).join(path))).find(|path| path.is_file())
}

/// False if there is no browser to open it in.
/// `ads` is `State::ads`. A choice that changes meets the next window.
pub fn open_spotify(folder: &Path, ads: usize) -> bool {
    static OPEN: AtomicBool = AtomicBool::new(false);
    let Some(browser) = browser() else { return false };
    let mut command = Command::new(browser);
    command.arg(format!("--app={SPOTIFY}")).arg(format!("--user-data-dir={}", folder.join("spotify-profil").display())).args(["--no-first-run", "--no-default-browser-check"]);
    std::thread::spawn(move || {
        if OPEN.swap(true, AcqRel) {
            _ = command.spawn(); // the one that is open takes care of the new window too
            return;
        }
        _ = guide(command, "open.spotify.com", ads);
        OPEN.store(false, Release);
    });
    true
}

/// Both ends of a pipe. The browser may have the one it is told about.
fn pipe(theirs_reads: bool) -> windows::core::Result<(File, File)> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut read, &mut write, None, 0)?;
        let (ours, theirs) = if theirs_reads { (write, read) } else { (read, write) };
        let ends = (File::from_raw_handle(ours.0), File::from_raw_handle(theirs.0));
        SetHandleInformation(theirs, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        Ok(ends)
    }
}

/// Starts the browser and puts the script in every page of `host`, until it is closed. The browser closes with Glimt.
fn guide(mut command: Command, host: &str, ads: usize) -> std::io::Result<()> {
    let ((mut tell, hears), (listen, says)) = (pipe(true)?, pipe(false)?);
    // Edge would otherwise begin by starting itself again, without the pipe.
    command.args(["--edge-skip-compat-layer-relaunch", "--remote-debugging-pipe"]).arg(format!("--remote-debugging-io-pipes={},{}", hears.as_raw_handle() as usize, says.as_raw_handle() as usize));
    let started = command.spawn();
    drop((hears, says)); // or the end would never be heard
    started?;
    // Rust's way to write a string is JSON's too, as long as there is nothing but ASCII in it.
    let script = format!("{:?}", format!("if (location.hostname === '{host}') {{\n{}\n}}", script_for(ads)));
    let mut send = |text: String| tell.write_all(text.as_bytes()).and_then(|_| tell.write_all(&[0]));
    send(r#"{"id":1,"method":"Target.setAutoAttach","params":{"autoAttach":true,"waitForDebuggerOnStart":true,"flatten":true}}"#.into())?;
    for message in BufReader::new(listen).split(0) {
        let message = String::from_utf8_lossy(&message?).into_owned();
        let Some((session, page, waits)) = arrived(&message) else { continue };
        let mut order = |id: u32, method: &str, with: &str| send(format!(r#"{{"id":{id},"sessionId":"{session}","method":"{method}","params":{{{with}}}}}"#));
        if page {
            order(2, "Page.enable", "")?;
            order(3, "Page.addScriptToEvaluateOnNewDocument", &format!(r#""source":{script}"#))?;
        }
        order(4, "Runtime.runIfWaitingForDebugger", "")?;
        // The first window may have begun before anybody asked.
        if page && !waits {
            order(5, "Page.reload", "")?;
        }
    }
    Ok(())
}

/// Silent ads are played at the speed they have.
fn script_for(ads: usize) -> String {
    match ads {
        0 => String::new(),
        1 => SKIP.replace("const FASTEST = 16;", "const FASTEST = 1;"),
        _ => SKIP.into(),
    }
    .replace('\r', "")
}

/// Something new in the browser: how to reach it, whether it is a page, and whether it waits to begin.
fn arrived(message: &str) -> Option<(&str, bool, bool)> {
    let after = message.strip_prefix(r#"{"method":"Target.attachedToTarget""#)?;
    let session = after.split_once(r#""sessionId":""#)?.1.split_once('"')?.0;
    session.bytes().all(|b| b.is_ascii_alphanumeric()).then_some((session, after.contains(r#""type":"page""#), after.contains(r#""waitingForDebugger":true"#)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::time::Duration;

    #[test]
    fn the_browser_is_understood() {
        let page = r#"{"method":"Target.attachedToTarget","params":{"sessionId":"AB12","targetInfo":{"targetId":"X","type":"page","title":"","url":""},"waitingForDebugger":true}}"#;
        assert_eq!(arrived(page), Some(("AB12", true, true)));
        assert_eq!(arrived(&page.replace(r#""page""#, r#""service_worker""#).replace("true", "false")), Some(("AB12", false, false)));
        assert!(arrived(r#"{"id":1,"result":{}}"#).is_none() && arrived(&page.replace("AB12", r"A\u0022")).is_none());
        assert!(script_for(0).is_empty() && script_for(1).contains("FASTEST = 1;") && script_for(2).contains("FASTEST = 16;"));
        assert!(SKIP.is_ascii(), "or it would not be JSON");
    }

    /// An ad of thirty seconds on a page that looks like Spotify's, in a browser that nobody sees.
    #[test]
    #[ignore = "starts a browser"]
    fn an_ad_is_over_in_a_moment() {
        const PAGE: &str = r#"<!doctype html><div id=bar data-testadtype="ad-type-none"></div><script>
            const n = 240000, b = new DataView(new ArrayBuffer(44 + n)), s = (o, t) => [...t].forEach((c, i) => b.setUint8(o + i, c.charCodeAt(0)));
            s(0, 'RIFF'); b.setUint32(4, 36 + n, true); s(8, 'WAVEfmt '); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true);
            b.setUint32(24, 8000, true); b.setUint32(28, 8000, true); b.setUint16(32, 1, true); b.setUint16(34, 8, true); s(36, 'data'); b.setUint32(40, n, true);
            for (let i = 0; i < n; i++) b.setUint8(44 + i, 128);
            const a = document.createElement('audio'); a.src = URL.createObjectURL(new Blob([b], { type: 'audio/wav' }));
            bar.dataset.testadtype = 'ad-type-ad'; const t = performance.now();
            a.onended = () => fetch('/took/' + Math.round(performance.now() - t)); a.play().catch(e => fetch('/failed/' + e.name));
        </script>"#;
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", server.local_addr().unwrap());
        let profile = std::env::temp_dir().join(format!("glimt-web-{}", std::process::id()));
        let mut command = Command::new(browser().unwrap());
        command.args(["--headless=new", "--mute-audio", "--autoplay-policy=no-user-gesture-required", "--no-first-run"]).arg(format!("--user-data-dir={}", profile.display())).arg(&address);
        std::thread::spawn(move || guide(command, "127.0.0.1", 2).unwrap());
        let (send, receive) = std::sync::mpsc::channel();
        // A browser may open a connection and say nothing on it, so each has a thread.
        std::thread::spawn(move || for stream in server.incoming() {
            let (mut stream, send) = (stream.unwrap(), send.clone());
            std::thread::spawn(move || {
            let mut asked = [0; 2048];
            let size = stream.read(&mut asked).unwrap();
            let asked = String::from_utf8_lossy(&asked[..size]).split(' ').nth(1).unwrap_or_default().to_string();
            _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE}", PAGE.len());
            if asked.starts_with("/took/") || asked.starts_with("/failed/") {
                _ = send.send(asked);
            }
            });
        });
        let answer = receive.recv_timeout(Duration::from_secs(60)).expect("the page never answered");
        println!("{answer}");
        assert!(answer.strip_prefix("/took/").is_some_and(|ms| ms.parse::<u32>().unwrap() < 5000), "{answer}");
    }
}
