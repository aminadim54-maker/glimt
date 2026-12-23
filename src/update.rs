//! A newer Glimt from GitHub: fetched when the user asks for it or has chosen that Glimt does it by itself, checked, and put in the place of this one.

use std::path::Path;
use std::process::{Command, Stdio};
use std::os::windows::process::CommandExt;
use std::time::Duration;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const HOME: &str = "https://github.com/aminadim54-maker/glimt/releases";
/// What a new one is called until it is known to be whole, and this one until it has ended.
const NEW: &str = "Glimt.new.exe";
const OLD: &str = "Glimt.old.exe";

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    /// Such as v0.11.0.
    pub tag: String,
    /// The SHA-256 of its `Glimt.exe`, as GitHub tells it. Empty when it does not, and then the user has to fetch it by hand.
    hash: String,
}

impl Release {
    /// From what GitHub answers about the newest one.
    pub fn read(answer: &str) -> Option<Release> {
        let tag = crate::logic::tag_of(answer).filter(|tag| tag.bytes().all(|b| b == b'v' || b == b'.' || b.is_ascii_digit()))?;
        let answer = answer.replace("\": \"", "\":\"");
        let hash = (|| {
            let file = &answer[answer.find("\"name\":\"Glimt.exe\"")?..];
            let hash = file[file.find("\"digest\":\"sha256:")? + 17..].get(..64)?.to_lowercase();
            hash.bytes().all(|b| b.is_ascii_hexdigit()).then_some(hash)
        })();
        Some(Release { tag, hash: hash.unwrap_or_default() })
    }

    pub fn version(&self) -> &str {
        self.tag.trim_start_matches('v')
    }

    /// GitHub has told what its file should be.
    pub fn can_be_checked(&self) -> bool {
        !self.hash.is_empty()
    }

    /// Where it tells what is new.
    pub fn page(&self) -> String {
        format!("{HOME}/tag/{}", self.tag)
    }

    /// Puts this one in the place of the Glimt that runs. Takes as long as the download.
    pub fn install(&self, exe: &Path) -> bool {
        if !self.can_be_checked() {
            return false;
        }
        // The address is made here, so nothing in an answer can send Glimt somewhere else.
        self.fetch(&format!("{HOME}/download/{}/Glimt.exe", self.tag), "=https", exe, |new| {
            Command::new(new).arg("--hello").stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output().is_ok_and(|said| String::from_utf8_lossy(&said.stdout).trim() == self.version())
        })
    }

    /// That the hash is right only says that the file is whole and the one that GitHub has, not who made it.
    fn fetch(&self, address: &str, by: &str, exe: &Path, runs: impl Fn(&Path) -> bool) -> bool {
        let (new, old) = (exe.with_file_name(NEW), exe.with_file_name(OLD));
        let fetched = crate::clean::system_program("curl.exe").is_some_and(|mut curl| curl.args(["-sfL", "--proto", by, "--proto-redir", by, "--max-filesize", "100000000", "-m", "600", "-H", "User-Agent: Glimt", "-o"])
            .arg(&new).arg(address).creation_flags(CREATE_NO_WINDOW.0).status().is_ok_and(|s| s.success()));
        let whole = fetched && std::fs::read(&new).is_ok_and(|bytes| bytes.starts_with(b"MZ") && hash(&bytes) == self.hash) && runs(&new);
        // A program that runs can be renamed but not written over. If the second step fails the first is taken back.
        let placed = whole && (!old.exists() || std::fs::remove_file(&old).is_ok()) && std::fs::rename(exe, &old).is_ok() && (std::fs::rename(&new, exe).is_ok() || { _ = std::fs::rename(&old, exe); false });
        if !placed {
            _ = std::fs::remove_file(new);
        }
        placed
    }
}

fn hash(bytes: &[u8]) -> String {
    let mut sum = [0u8; 32];
    _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut sum) };
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

/// After an update: waits for the one before and its guard, which give Windows back what is its own, and takes the old file away.
/// It cannot be deleted before both have ended, so that is also how they are waited for.
pub fn tidy(exe: &Path) {
    let old = exe.with_file_name(OLD);
    for _ in 0..100 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn an_answer_is_read() {
        let sum = "ab".repeat(32);
        let answer = format!(r#"{{"tag_name":"v1.2.0","assets":[{{"name":"other.zip","digest":"sha256:{}"}},{{"name":"Glimt.exe","digest":"sha256:{sum}"}}]}}"#, "0".repeat(64));
        assert_eq!(Release::read(&answer), Some(Release { tag: "v1.2.0".into(), hash: sum }));
        assert_eq!(Release::read(&answer.replace("v1.2.0", "../../x")), None, "it becomes a part of an address");
        assert_eq!(Release::read(&answer.replace("\":\"", "\": \"")), Release::read(&answer), "written with more air");
        let blind = Release::read(&answer.replace("sha256:ab", "sha256:")).unwrap();
        assert!(blind.hash.is_empty() && !blind.install(Path::new("nowhere")) && Release::read("{}").is_none());
    }

    /// What GitHub says about the release that is out now, and that its file can be fetched and takes the place of another.
    #[test]
    #[ignore]
    fn the_real_answer_is_read() {
        let answer = Command::new("curl.exe").args(["-s", "-m", "15", "-H", "User-Agent: Glimt", "https://api.github.com/repos/aminadim54-maker/glimt/releases/latest"]).output().unwrap();
        let release = Release::read(&String::from_utf8_lossy(&answer.stdout)).unwrap();
        println!("{} {}", release.tag, release.hash);
        assert_eq!(release.hash.len(), 64);
        let folder = std::env::temp_dir().join(format!("glimt-riktig-{}", std::process::id()));
        _ = std::fs::create_dir_all(&folder);
        let exe = folder.join("Glimt.exe");
        std::fs::write(&exe, "MZ this one").unwrap();
        assert!(release.install(&exe));
        assert_eq!(hash(&std::fs::read(&exe).unwrap()), release.hash);
        _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn only_a_whole_file_takes_the_place() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/Glimt.exe", server.local_addr().unwrap());
        std::thread::spawn(move || for stream in server.incoming() {
            let mut stream = stream.unwrap();
            _ = stream.read(&mut [0; 4096]);
            _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nMZ newer\n");
        });
        let folder = std::env::temp_dir().join(format!("glimt-uppdatera-{}", std::process::id()));
        _ = std::fs::create_dir_all(&folder);
        let exe = folder.join("Glimt.exe");
        std::fs::write(&exe, "MZ this one").unwrap();
        let files = || std::fs::read_dir(&folder).unwrap().count();
        let right = Release { tag: "v9.0.0".into(), hash: hash(b"MZ newer\n") };
        let wrong = Release { hash: "0".repeat(64), ..right.clone() };
        assert!(!wrong.fetch(&address, "=http", &exe, |_| true), "another file than the one that was promised");
        assert!(!right.fetch(&address, "=http", &exe, |_| false), "one that does not start");
        assert!(!right.fetch(&address, "=https", &exe, |_| true), "not in the open");
        assert!(std::fs::read(&exe).unwrap() == b"MZ this one" && files() == 1, "nothing has changed and nothing is left");
        assert!(right.fetch(&address, "=http", &exe, |new| new.exists()));
        assert!(std::fs::read(&exe).unwrap() == b"MZ newer\n" && files() == 2);
        tidy(&exe);
        assert_eq!(files(), 1);
        _ = std::fs::remove_dir_all(folder);
        assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
