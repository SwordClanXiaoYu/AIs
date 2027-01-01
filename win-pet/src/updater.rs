//! Manual GitHub Releases updater. Only the main thread replaces the executable.
use crate::tray;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Cursor, Read, Write},
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LIMIT: u64 = 32 * 1024 * 1024;
const NETWORK: &str = "无法从 GitHub 获取更新，请检查网络后重试。";
const INVALID: &str = "发布包不完整或校验失败，已取消更新。";
type Result<T> = std::result::Result<T, &'static str>;

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
    fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
}

pub fn wait_for_previous() -> bool {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--ais-restart")) {
        return true;
    }
    let Some(pid) = args.next().and_then(|s| s.to_str()?.parse().ok()) else {
        return false;
    };
    unsafe {
        let handle = OpenProcess(0x100000, 0, pid);
        if handle == 0 {
            return true;
        }
        let done = WaitForSingleObject(handle, 20000) == 0;
        CloseHandle(handle);
        done
    }
}

fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    let mut buf = [0u16; 512];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), 512) } as usize;
    if len == 0 || len >= 512 {
        return Err(NETWORK);
    }
    let curl =
        PathBuf::from(String::from_utf16(&buf[..len]).map_err(|_| NETWORK)?).join("curl.exe");
    let mut child = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "8",
            "--max-time",
            "75",
            "--max-filesize",
            &limit.to_string(),
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NETWORK)?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or(NETWORK)?
        .take(limit + 1)
        .read_to_end(&mut data);
    if !child.wait().map_err(|_| NETWORK)?.success() || read.is_err() || data.len() as u64 > limit {
        return Err(NETWORK);
    }
    Ok(data)
}

struct Release {
    tag: String,
    notes: String,
    digest: String,
    size: u64,
    url: String,
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut v = [0; 3];
    for n in &mut v {
        let p = parts.next()?;
        *n = p.parse().ok()?;
        if n.to_string() != p {
            return None;
        }
    }
    parts.next().is_none().then_some(v)
}
enum Comparison {
    Ahead,
    Equal,
    Available(Release),
}
fn release(bytes: &[u8], current: &str) -> Result<Comparison> {
    let j: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let tag = j["tag_name"].as_str().ok_or(INVALID)?;
    if j["draft"] != false || j["prerelease"] != false {
        return Err(INVALID);
    }
    let remote = tag.strip_prefix('v').and_then(version).ok_or(INVALID)?;
    match remote.cmp(&version(current).ok_or(INVALID)?) {
        std::cmp::Ordering::Less => return Ok(Comparison::Ahead),
        std::cmp::Ordering::Equal => return Ok(Comparison::Equal),
        std::cmp::Ordering::Greater => {}
    }
    let file = format!("AIs-{tag}-Windows-x64.zip");
    let url = format!("https://github.com/SwordClanXiaoYu/AIs/releases/download/{tag}/{file}");
    let asset = j["assets"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|x| x["name"] == file && x["browser_download_url"] == url)
        })
        .ok_or("新版暂未提供 Windows x64 安装包。")?;
    let digest = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(INVALID)?;
    let size = asset["size"]
        .as_u64()
        .filter(|s| (1..=LIMIT).contains(s))
        .ok_or(INVALID)?;
    let notes = j["body"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(480)
        .collect();
    Ok(Comparison::Available(Release {
        tag: tag.into(),
        notes,
        url,
        digest: digest.into(),
        size,
    }))
}
fn unpack(bytes: &[u8], r: &Release) -> Result<Vec<u8>> {
    if bytes.len() as u64 != r.size || format!("{:x}", Sha256::digest(bytes)) != r.digest {
        return Err(INVALID);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    let file = zip.by_name("AIs.exe").map_err(|_| INVALID)?;
    let len = file.size();
    if !file.is_file() || len > LIMIT {
        return Err(INVALID);
    }
    let mut exe = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut exe)
        .map_err(|_| INVALID)?;
    if exe.len() as u64 != len || len < 64 || !exe.starts_with(b"MZ") {
        return Err(INVALID);
    }
    let pe = u32::from_le_bytes(exe[60..64].try_into().unwrap()) as usize;
    if exe.get(pe..pe + 6) != Some(b"PE\0\0\x64\x86") {
        return Err(INVALID);
    }
    Ok(exe)
}

fn move_new(src: &Path, dst: &Path) -> bool {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (src, dst) = (wide(src), wide(dst));
    // Windows scanners can briefly hold an image open after a rename.
    for attempt in 0..=10 {
        if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } != 0 {
            return true;
        }
        let err = std::io::Error::last_os_error();
        if attempt == 10 || !matches!(err.raw_os_error(), Some(5 | 32 | 33)) {
            #[cfg(test)]
            eprintln!("move: {err}");
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}
fn replace(path: &Path, data: &[u8], launch: impl FnOnce(&Path) -> bool) -> Result<()> {
    let staged = path.with_file_name(format!(".AIs-{}.new", process::id()));
    let backup = path.with_file_name(format!("AIs-v{CURRENT}.previous.exe"));
    let error = "无法写入程序目录，请检查权限或手动更新。";
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)
        .map_err(|_| error)?;
    let written = f.write_all(data).and_then(|_| f.sync_all()).is_ok();
    drop(f);
    let restore = "自动恢复失败，请从程序目录运行 previous.exe 结尾的备份。";
    let result = if !written {
        Err(error)
    } else if !move_new(path, &backup) {
        Err("无法备份当前版本，请检查目录权限或是否有同名备份。")
    } else if !move_new(&staged, path) {
        if move_new(&backup, path) {
            Err(error)
        } else {
            Err(restore)
        }
    } else if launch(path) {
        return Ok(());
    } else if move_new(path, &staged) && move_new(&backup, path) {
        Err("新版无法启动，已恢复旧版。")
    } else {
        return Err(restore);
    };
    let _ = fs::remove_file(staged);
    result
}

enum Event {
    Checked(Comparison),
    Downloaded(Vec<u8>),
}
#[derive(Default)]
pub struct Updater(Option<Receiver<Result<Event>>>);
impl Updater {
    fn run(&mut self, task: impl FnOnce() -> Result<Event> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.0 = Some(rx);
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = tx.send(task());
        });
    }
    pub fn check(&mut self) {
        if self.0.is_none() {
            self.run(|| {
                Ok(Event::Checked(release(
                    &fetch(
                        "https://api.github.com/repos/SwordClanXiaoYu/AIs/releases/latest",
                        1024 * 1024,
                    )?,
                    CURRENT,
                )?))
            })
        }
    }
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.0 else { return false };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(_) => Err(NETWORK),
        };
        self.0 = None;
        match result {
            Ok(Event::Checked(Comparison::Ahead | Comparison::Equal)) => {
                tray::update_dialog(&format!("当前版本 v{CURRENT}，暂无可用更新。"), false);
            }
            Ok(Event::Checked(Comparison::Available(r))) => {
                let message = format!("发现新版本  v{CURRENT} → {}\n\n{}\n\n现在下载并重启 AIs 吗？旧版将保留在程序目录。", r.tag, r.notes);
                if tray::update_dialog(&message, true) {
                    self.run(move || Ok(Event::Downloaded(unpack(&fetch(&r.url, r.size)?, &r)?)));
                }
            }
            Ok(Event::Downloaded(data)) => {
                let installed =
                    env::current_exe()
                        .map_err(|_| "找不到当前程序。")
                        .and_then(|path| {
                            replace(&path, &data, |exe| {
                                Command::new(exe)
                                    .arg("--ais-restart")
                                    .arg(process::id().to_string())
                                    .spawn()
                                    .is_ok()
                            })
                        });
                match installed {
                    Ok(()) => return true,
                    Err(e) => unsafe { tray::warn(e) },
                }
            }
            Err(e) => unsafe { tray::warn(e) },
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_stable_only() {
        assert!(version("0.10.0") > version("0.9.9"));
        for bad in ["1.2", "0.4.2-rc1", "0.4.3/../", "01.2.0"] {
            assert!(version(bad).is_none())
        }
        let metadata = br#"{"draft":false,"prerelease":false,"tag_name":"v0.4.1"}"#;
        assert!(matches!(release(metadata, "0.4.1"), Ok(Comparison::Equal)));
        assert!(matches!(release(metadata, "0.5.0"), Ok(Comparison::Ahead)));
        assert!(release(metadata, "0.4.0").is_err());
    }
    #[test]
    fn swap_and_rollback() {
        if env::var_os("AIS_TEST_SLEEP").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(3));
            return;
        }
        let dir = env::temp_dir().join(format!(
            "AIs-test-{}-{}",
            process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("AIs.exe");
        let backup = dir.join(format!("AIs-v{CURRENT}.previous.exe"));
        let old = fs::read(env::current_exe().unwrap()).unwrap();
        fs::write(&exe, &old).unwrap();
        let mut child = Command::new(&exe)
            .args(["--exact", "updater::tests::swap_and_rollback"])
            .env("AIS_TEST_SLEEP", "1")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        assert!(child.try_wait().unwrap().is_none());
        assert!(replace(&exe, b"bad", |_| false)
            .unwrap_err()
            .contains("已恢复"));
        assert!(fs::read(&exe).unwrap() == old);
        replace(&exe, b"new", |p| fs::read(p).unwrap() == b"new").unwrap();
        assert!(replace(&exe, b"third", |_| true).is_err());
        assert!(fs::read(&backup).unwrap() == old);
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert!(child.wait().unwrap().success());
        fs::remove_file(exe).unwrap();
        fs::remove_file(backup).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn verify_archive() {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .start_file("AIs.exe", zip::write::SimpleFileOptions::default())
            .unwrap();
        let mut pe = [0; 100];
        pe[..2].copy_from_slice(b"MZ");
        pe[60] = 64;
        pe[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        writer.write_all(&pe).unwrap();
        let mut archive = writer.finish().unwrap().into_inner();
        let metadata = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v0.4.2","assets":[{"name":"AIs-v0.4.2-Windows-x64.zip","browser_download_url":"https://github.com/SwordClanXiaoYu/AIs/releases/download/v0.4.2/AIs-v0.4.2-Windows-x64.zip","digest":format!("sha256:{:x}",Sha256::digest(&archive)),"size":archive.len()}]});
        let Comparison::Available(r) =
            release(&serde_json::to_vec(&metadata).unwrap(), "0.4.1").unwrap()
        else {
            panic!("new release expected")
        };
        assert_eq!(unpack(&archive, &r).unwrap(), pe);
        archive[4] ^= 1;
        assert!(unpack(&archive, &r).is_err());
    }
}
