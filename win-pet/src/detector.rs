//! Read-only request metadata and filesystem timestamps. No prompt access.
use std::env;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fs;

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

const ACTIVE_WINDOW_SECS: u64 = 45;

const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
const SQLITE_ROW: c_int = 100;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(lp_lib_file_name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
}

type FnOpenV2 =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type FnCloseV2 = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnPrepareV2 = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    c_int,
    *mut *mut c_void,
    *mut *const c_char,
) -> c_int;
type FnStep = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnFinalize = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnColText = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char;
type FnColInt64 = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
type FnBusyTimeout = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

struct SqliteApi {
    open_v2: FnOpenV2,
    close_v2: FnCloseV2,
    prepare_v2: FnPrepareV2,
    step: FnStep,
    finalize: FnFinalize,
    col_text: FnColText,
    col_int64: FnColInt64,
    busy_timeout: FnBusyTimeout,
}

impl SqliteApi {
    fn load() -> Option<Self> {
        unsafe {
            let name: Vec<u16> = "winsqlite3.dll\0".encode_utf16().collect();
            let h = LoadLibraryExW(name.as_ptr(), null_mut(), 0x800);
            if h.is_null() {
                return None;
            }
            let sym = |s: &[u8]| -> Option<*mut c_void> {
                let p = GetProcAddress(h, s.as_ptr() as *const c_char);
                if p.is_null() {
                    None
                } else {
                    Some(p)
                }
            };
            Some(Self {
                open_v2: std::mem::transmute::<*mut c_void, FnOpenV2>(sym(b"sqlite3_open_v2\0")?),
                close_v2: std::mem::transmute::<*mut c_void, FnCloseV2>(sym(
                    b"sqlite3_close_v2\0",
                )?),
                prepare_v2: std::mem::transmute::<*mut c_void, FnPrepareV2>(sym(
                    b"sqlite3_prepare_v2\0",
                )?),
                step: std::mem::transmute::<*mut c_void, FnStep>(sym(b"sqlite3_step\0")?),
                finalize: std::mem::transmute::<*mut c_void, FnFinalize>(sym(
                    b"sqlite3_finalize\0",
                )?),
                col_text: std::mem::transmute::<*mut c_void, FnColText>(sym(
                    b"sqlite3_column_text\0",
                )?),
                col_int64: std::mem::transmute::<*mut c_void, FnColInt64>(sym(
                    b"sqlite3_column_int64\0",
                )?),
                busy_timeout: std::mem::transmute::<*mut c_void, FnBusyTimeout>(sym(
                    b"sqlite3_busy_timeout\0",
                )?),
            })
        }
    }
}

fn read_col_str(api: &SqliteApi, stmt: *mut c_void, col: c_int) -> String {
    unsafe {
        let p = (api.col_text)(stmt, col);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

// DSH keeps both *.jsonl.zstd and *.v4.jsonl.zstd. Read timestamps only.
fn session_file(path: &Path, dsh: bool) -> bool {
    let ext = |p: &Path, s: &str| p.extension().is_some_and(|e| e == s);
    ext(path, "jsonl")
        || (dsh
            && ext(path, "zstd")
            && path
                .file_stem()
                .is_some_and(|stem| ext(Path::new(stem), "jsonl")))
}

fn find_latest_jsonl(dir: &Path, max_depth: usize, dsh: bool) -> Option<(PathBuf, SystemTime)> {
    if max_depth == 0 {
        return None;
    }
    let mut best: Option<(PathBuf, SystemTime)> = None;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        // On Windows the directory enumeration already supplies file type.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if let Some(sub) = find_latest_jsonl(&p, max_depth - 1, dsh) {
                if best.as_ref().map(|b| sub.1 > b.1).unwrap_or(true) {
                    best = Some(sub);
                }
            }
        } else if session_file(&p, dsh) {
            if let Ok(meta) = entry.metadata() {
                if let Ok(mtime) = meta.modified() {
                    if best.as_ref().map(|b| mtime > b.1).unwrap_or(true) {
                        best = Some((p, mtime));
                    }
                }
            }
        }
    }
    best
}

// Indexed by Species discriminant. SaltyFish is always local.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Recent,
    Waiting,
    Error,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Stats {
    pub model: [u8; 32],
    pub latency: i64,
    pub requests: i64,
    pub input: i64,
    pub output: i64,
    pub errors: i64,
    pub valid: bool,
    pub direct: bool,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct AiSnapshot {
    pub status: [Activity; 6],
    pub connected: bool,
    pub working: [bool; 6],
    pub activity_at: [u64; 6],
    pub stats: [Stats; 5],
    pub latest: usize,
    pub intense: [bool; 6],
}
const APPS: [&str; 5] = ["claude", "agy", "codex", "dsh", "workbuddy"];
fn classify(age: u64, error: bool) -> Activity {
    if age > ACTIVE_WINDOW_SECS {
        Activity::Idle
    } else if error {
        Activity::Error
    } else {
        Activity::Recent
    }
}
fn read_cc(
    path: &Path,
    api: &SqliteApi,
    stats: &mut [Stats; 5],
    refresh: bool,
) -> Option<[(u64, bool, bool); 5]> {
    let path = CString::new(path.to_str()?).ok()?;
    let mut events = [(0, false, false); 5];
    unsafe {
        let mut db = null_mut();
        if (api.open_v2)(path.as_ptr(), &mut db, SQLITE_OPEN_READONLY, null()) != 0 || db.is_null()
        {
            if !db.is_null() {
                (api.close_v2)(db);
            }
            return None;
        }
        (api.busy_timeout)(db, 100);
        let mut ok = true;
        for (i, app) in APPS.iter().enumerate() {
            let sql=CString::new(format!("SELECT created_at,status_code>=400 OR length(error_message)>0,reasoning_effort,model,coalesce(latency_ms,-1) FROM proxy_request_logs WHERE app_type='{app}' ORDER BY created_at DESC,rowid DESC LIMIT 1")).unwrap();
            let mut stmt = null_mut();
            let rc = (api.prepare_v2)(db, sql.as_ptr(), -1, &mut stmt, null_mut());
            if rc != 0 || stmt.is_null() {
                ok = false;
            } else {
                match (api.step)(stmt) {
                    SQLITE_ROW => {
                        let mut timestamp = (api.col_int64)(stmt, 0).max(0) as u64;
                        if timestamp > 100_000_000_000 {
                            timestamp /= 1000;
                        }
                        let model = read_col_str(api, stmt, 3);
                        stats[i].model.fill(0);
                        for (dst, b) in stats[i]
                            .model
                            .iter_mut()
                            .zip(model.bytes().filter(|b| b.is_ascii_graphic()))
                        {
                            *dst = b;
                        }
                        stats[i].latency = (api.col_int64)(stmt, 4);
                        events[i] = (
                            timestamp,
                            (api.col_int64)(stmt, 1) != 0,
                            matches!(
                                read_col_str(api, stmt, 2).as_str(),
                                "high" | "xhigh" | "max"
                            ),
                        );
                    }
                    101 => {}
                    _ => ok = false,
                }
            }
            if !stmt.is_null() {
                (api.finalize)(stmt);
            }
        }
        if refresh {
            // Let SQLite apply the local day boundary, including DST.
            let mut st = null_mut();
            let mut totals = [(0, 0, 0, 0); 5];
            let mut valid = false;
            // Older CC Switch databases predate cache semantics.
            for query in [include_str!("tokens.sql"),"SELECT app_type,count(*),sum(input_tokens),sum(output_tokens),sum(CASE WHEN status_code>=400 OR length(error_message)>0 THEN 1 ELSE 0 END) FROM proxy_request_logs WHERE created_at>=strftime('%s','now','localtime','start of day','utc') GROUP BY app_type"] {
                let sql=CString::new(query).unwrap();
                if (api.prepare_v2)(db,sql.as_ptr(),-1,&mut st,null_mut())==0 && !st.is_null(){break}
                if !st.is_null(){(api.finalize)(st);st=null_mut();}
            }
            if !st.is_null() {
                loop {
                    match (api.step)(st) {
                        SQLITE_ROW => {
                            let app = read_col_str(api, st, 0);
                            if let Some(i) = APPS.iter().position(|a| *a == app) {
                                let col = |n| (api.col_int64)(st, n);
                                totals[i] = (col(1), col(2), col(3), col(4));
                            }
                        }
                        101 => {
                            valid = true;
                            break;
                        }
                        _ => break,
                    }
                }
            }
            if !st.is_null() {
                (api.finalize)(st);
            }
            for (s, t) in stats.iter_mut().zip(totals) {
                (s.requests, s.input, s.output, s.errors) = t;
                s.valid = valid;
            }
        }
        (api.close_v2)(db);
        ok.then_some(events)
    }
}
// Native metadata notifications catch writes to long-lived open session
// files even when directory enumeration still reports an old timestamp.
#[link(name = "kernel32")]
extern "system" {
    fn FindFirstChangeNotificationW(path: *const u16, tree: i32, filter: u32) -> isize;
    fn FindNextChangeNotification(handle: isize) -> i32;
    fn FindCloseChangeNotification(handle: isize) -> i32;
    fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
}
pub(crate) struct SessionWatch(isize);
impl SessionWatch {
    fn open(path: &Path) -> Option<Self> {
        Self::new(path, 1, 0x18)
    }
    pub(crate) fn signals(path: &Path) -> Option<Self> {
        Self::new(path, 0, 0x11)
    }
    fn new(path: &Path, tree: i32, filter: u32) -> Option<Self> {
        use std::os::windows::ffi::OsStrExt;
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let handle = unsafe { FindFirstChangeNotificationW(name.as_ptr(), tree, filter) };
        (handle != -1 && handle != 0).then(|| Self(handle))
    }
    fn changed(&self) -> Option<bool> {
        self.wait(0)
    }
    pub(crate) fn wait(&self, ms: u32) -> Option<bool> {
        unsafe {
            match WaitForSingleObject(self.0, ms) {
                0 if FindNextChangeNotification(self.0) != 0 => Some(true),
                258 => Some(false),
                _ => None,
            }
        }
    }
}
impl Drop for SessionWatch {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.0);
        }
    }
}

fn local_activity(i: usize, age: u64, error: bool) -> Activity {
    if i == 2 && !error && age <= 120 {
        Activity::Recent
    } else {
        classify(age, error)
    }
}

pub struct Detector {
    home: PathBuf,
    sqlite: Option<SqliteApi>,
    local: [u64; 5],
    next_scan: u64,
    sessions: PathBuf,
    watch: Option<SessionWatch>,
    dsh_watch: Option<SessionWatch>,
    stats: [Stats; 5],
    next_stats: u64,
}
impl Detector {
    pub fn new() -> Self {
        let home = PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default());
        let sessions = env::var_os("CODEX_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".codex"))
            .join("sessions");
        Self {
            home,
            sessions,
            watch: None,
            dsh_watch: None,
            sqlite: SqliteApi::load(),
            local: [0; 5],
            next_scan: 0,
            stats: [Stats::default(); 5],
            next_stats: 0,
        }
    }
    pub fn poll(&mut self) -> AiSnapshot {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let cc = self.sqlite.as_ref().and_then(|api| {
            read_cc(
                &self.home.join(".cc-switch/cc-switch.db"),
                api,
                &mut self.stats,
                now >= self.next_stats,
            )
        });
        if cc.is_some() && now >= self.next_stats {
            self.next_stats = now + 8;
        }
        let mut snap = AiSnapshot {
            connected: cc.is_some(),
            stats: self.stats,
            ..Default::default()
        };
        if self.watch.is_none() && now >= self.next_scan {
            self.watch = SessionWatch::open(&self.sessions);
        }
        match self.watch.as_ref().and_then(SessionWatch::changed) {
            Some(true) => self.local[2] = now,
            Some(false) => {}
            None => self.watch = None,
        }
        let dsh_dir = self.home.join(".dsh/sessions");
        if self.dsh_watch.is_none() && now >= self.next_scan {
            // Name changes also catch atomic replacement of a compressed session.
            self.dsh_watch = SessionWatch::new(&dsh_dir, 1, 0x19);
        }
        let dsh_changed = match self.dsh_watch.as_ref().and_then(SessionWatch::changed) {
            Some(changed) => changed,
            None => {
                self.dsh_watch = None;
                false
            }
        };
        let mut newest = 0;
        for (i, dir) in [
            ".claude/projects",
            ".gemini/antigravity/brain",
            ".codex/sessions",
            ".dsh/sessions",
            ".workbuddy/projects",
        ]
        .iter()
        .enumerate()
        {
            let (ts, err, strong) = cc.unwrap_or_default()[i];
            if (now >= self.next_scan || i == 3 && dsh_changed)
                && now.saturating_sub(ts) > ACTIVE_WINDOW_SECS
            {
                let path = if i == 2 {
                    self.sessions.clone()
                } else {
                    self.home.join(dir)
                };
                let modified = find_latest_jsonl(&path, 5, i == 3)
                    .and_then(|(_, t)| t.duration_since(UNIX_EPOCH).ok())
                    .unwrap_or_default()
                    .as_secs();
                if modified <= now + 5 {
                    self.local[i] = self.local[i].max(modified);
                }
            }
            let time = ts.max(self.local[i]);
            if time == 0 || time > now + 5 {
                continue;
            }
            snap.activity_at[i] = time;
            snap.status[i] =
                local_activity(i, now.saturating_sub(time), err && ts >= self.local[i]);
            snap.intense[i] = strong && ts >= self.local[i];
            if time > newest {
                newest = time;
                snap.latest = i;
            }
        }
        if now >= self.next_scan {
            self.next_scan = now + 8;
        }
        snap
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry() {
        assert_eq!(classify(46, true), Activity::Idle);
        assert_eq!(classify(1, true), Activity::Error);
        assert_eq!(classify(5, false), Activity::Recent);
    }
    #[test]
    #[ignore]
    fn local_integration() {
        let snap = Detector::new().poll();
        assert!(snap.connected);
        assert!(snap.stats.iter().all(|s| s.valid));
    }
}

#[test]
fn standalone_codex_notices_session_growth() {
    use std::io::Write;
    let root = env::temp_dir().join(format!("ais-session-test-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("sample.jsonl");
    let mut writer = fs::File::create(&file).unwrap();
    let mut detector = Detector::new();
    detector.sqlite = None;
    detector.home = root.clone();
    detector.sessions = root.clone();
    detector.poll();
    detector.local[2] = 0;
    writer.write_all(b"{}\n").unwrap();
    writer.sync_all().unwrap();
    let mut seen = false;
    for _ in 0..20 {
        if detector.poll().status[2] == Activity::Recent {
            seen = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(writer);
    drop(detector);
    fs::remove_file(file).unwrap();
    fs::remove_dir(root).unwrap();
    assert!(seen);
    assert_eq!(local_activity(2, 80, false), Activity::Recent);
    assert_eq!(local_activity(2, 121, false), Activity::Idle);
}

#[test]
fn standalone_dsh_sees_compressed_sessions() {
    assert!(session_file(Path::new("sample.jsonl.zstd"), true));
    assert!(session_file(Path::new("sample.v4.jsonl.zstd"), true));
    assert!(!session_file(Path::new("cache.zstd"), true));
    assert!(!session_file(Path::new("sample.jsonl.zstd"), false));
    let home = env::temp_dir().join(format!(
        "ais-dsh-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir = home.join(".dsh/sessions/example/session");
    fs::create_dir_all(&dir).unwrap();
    let mut d = Detector::new();
    d.sqlite = None;
    d.home = home.clone();
    d.sessions = home.join(".codex/sessions");
    let other = dir.join("other.zstd");
    fs::write(&other, b"irrelevant").unwrap();
    assert_eq!(d.poll().status[3], Activity::Idle);
    let f = dir.join("sample.v4.jsonl.zstd");
    fs::write(&f, b"metadata only").unwrap();
    let noticed = (0..20).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(15));
        d.poll().status[3] == Activity::Recent
    });
    let fresh = d.poll();
    drop(d);
    fs::remove_file(f).unwrap();
    fs::remove_file(other).unwrap();
    for path in dir.ancestors().take(5) {
        fs::remove_dir(path).unwrap();
    }
    assert!(noticed);
    assert_eq!(fresh.latest, 3);
    assert_eq!(fresh.status[2], Activity::Idle);
}
