//! Sony's memory card library `libmc` hosted on a folder of the PC (board row E1k2a): the `sceMc*` calls the
//! game's card driver `cPS2MemCard` (`crate::memcard`) makes, answered the way the library answers them, so the
//! driver, the start screen and the save screens run unchanged on a "card" that is a folder.
//!
//! Like the real library every call only starts the work and answers 0; [`MC_SYNC`] then hands back the result
//! (1 = finished, its result written where the game asked). Here the work is done at once, so the first
//! `sceMcSync` after a call finds it finished. Port 0 holds the card, port 1 none.
//!
//! The answers (libmc's documented codes): `sceMcGetInfo` -1 the first time (a new formatted card), 0 after,
//! type 2 (a PS2 card), free space in 1 KB clusters, formatted 1; `sceMcOpen` the file handle or -4 (not found);
//! `sceMcRead` / `sceMcWrite` the bytes moved; `sceMcClose`, `sceMcFormat` 0; `sceMcMkdir` 0 or -4 (already
//! there); `sceMcDelete` 0, -4 (not found) or -5 (a folder not empty); `sceMcGetDir` the entries found (0x40 bytes
//! each), -4 when the folder looked in is missing; no card: -10.
//!
//! STANDIN: a folder of the PC for the PS2's memory card in port 0 and its I/O processor driver (`sceMc*`
//! 0x2f1428..0x2f2180, Sony's library, not the game's code). Inferred, not read: `sceMcGetDir` on a missing
//! folder answers -4 (the driver's `update` 0x23edc8 treats it as "no such file"); the free space is 8 MB less
//! what the folder holds.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use crate::pf::Mem;

/// `sceMcOpen` 0x2f1428(port, slot, name, mode)
pub const MC_OPEN: u32 = 0x2f1428;
/// `sceMcClose` 0x2f1598(fd)
pub const MC_CLOSE: u32 = 0x2f1598;
/// `sceMcMkdir` 0x2f1560(port, slot, name)
pub const MC_MKDIR: u32 = 0x2f1560;
/// `sceMcRead` 0x2f17b8(fd, buf, size)
pub const MC_READ: u32 = 0x2f17b8;
/// `sceMcWrite` 0x2f18d8(fd, buf, size)
pub const MC_WRITE: u32 = 0x2f18d8;
/// `sceMcDelete` 0x2f2180(port, slot, name)
pub const MC_DELETE: u32 = 0x2f2180;
/// `sceMcGetDir` 0x2f1d88(port, slot, name, mode, max, table)
pub const MC_GET_DIR: u32 = 0x2f1d88;
/// `sceMcFormat` 0x2f20b8(port, slot)
pub const MC_FORMAT: u32 = 0x2f20b8;
/// `sceMcGetInfo` 0x2f1c00(port, slot, &type, &free, &format)
pub const MC_GET_INFO: u32 = 0x2f1c00;
/// `sceMcSync` 0x2f1ac8(mode, &cmd, &result)
pub const MC_SYNC: u32 = 0x2f1ac8;

/// Every `sceMc*` address answered here
pub const CALLS: [u32; 10] =
    [MC_OPEN, MC_CLOSE, MC_MKDIR, MC_READ, MC_WRITE, MC_DELETE, MC_GET_DIR, MC_FORMAT, MC_GET_INFO, MC_SYNC];

const NO_CARD: i32 = -10;
const NOT_FOUND: i32 = -4;
const NOT_EMPTY: i32 = -5;
/// libmc's open flags
const O_WRITE: u32 = 2;
const O_CREAT: u32 = 0x200;
/// An 8 MB card in 1 KB clusters
const CLUSTERS: u64 = 8 * 1024;

/// The card in port 0: a folder, its open files, the answer waiting for `sceMcSync`
pub struct VirtualCard {
    root: PathBuf,
    files: Vec<Option<File>>,
    pending: Option<(u32, i32)>,
    seen: bool,
}

impl VirtualCard {
    /// The card kept in `root` (made when missing)
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let _ = fs::create_dir_all(&root);
        Self { root, files: Vec::new(), pending: None, seen: false }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// One `sceMc*` call by its address; `None` when `f` is not one
    pub fn call(&mut self, m: &mut Mem, f: u32, a: &[u32]) -> Option<u32> {
        let arg = |k: usize| a.get(k).copied().unwrap_or(0);
        if f == MC_SYNC {
            return Some(match self.pending.take() {
                Some((cmd, r)) => {
                    if arg(1) != 0 {
                        m.w32(arg(1), cmd);
                    }
                    if arg(2) != 0 {
                        m.w32(arg(2), r as u32);
                    }
                    1
                }
                None => u32::MAX,
            });
        }
        let r = match f {
            MC_GET_INFO => self.get_info(m, arg(0), arg(2), arg(3), arg(4)),
            MC_OPEN => self.open(m, arg(0), arg(2), arg(3)),
            MC_CLOSE => self.close(arg(0)),
            MC_READ => self.read(m, arg(0), arg(1), arg(2)),
            MC_WRITE => self.write(m, arg(0), arg(1), arg(2)),
            MC_MKDIR => self.mkdir(m, arg(0), arg(2)),
            MC_DELETE => self.delete(m, arg(0), arg(2)),
            MC_GET_DIR => self.get_dir(m, arg(0), arg(2), arg(4), arg(5)),
            MC_FORMAT => self.format(arg(0)),
            _ => return None,
        };
        self.pending = Some((f, r));
        Some(0)
    }

    fn path(&self, m: &Mem, name: u32) -> Option<PathBuf> {
        let s = cstr(m, name);
        let mut p = self.root.clone();
        for c in Path::new(s.trim_start_matches('/')).components() {
            match c {
                Component::Normal(x) => p.push(x),
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some(p)
    }

    fn get_info(&mut self, m: &mut Mem, port: u32, ty: u32, free: u32, format: u32) -> i32 {
        if port != 0 {
            put(m, ty, 0);
            return NO_CARD;
        }
        put(m, ty, 2);
        put(m, free, CLUSTERS.saturating_sub(used(&self.root).div_ceil(1024)) as u32);
        put(m, format, 1);
        if self.seen { 0 } else {
            self.seen = true;
            -1
        }
    }

    fn open(&mut self, m: &Mem, port: u32, name: u32, mode: u32) -> i32 {
        if port != 0 {
            return NO_CARD;
        }
        let Some(p) = self.path(m, name) else { return NOT_FOUND };
        let file = OpenOptions::new().read(true).write(mode & O_WRITE != 0).create(mode & O_CREAT != 0).open(&p);
        let Ok(file) = file else { return NOT_FOUND };
        let fd = self.files.iter().position(Option::is_none).unwrap_or(self.files.len());
        if fd == self.files.len() {
            self.files.push(None);
        }
        self.files[fd] = Some(file);
        fd as i32
    }

    fn close(&mut self, fd: u32) -> i32 {
        match self.files.get_mut(fd as usize).and_then(Option::take) {
            Some(_) => 0,
            None => NOT_FOUND,
        }
    }

    fn read(&mut self, m: &mut Mem, fd: u32, buf: u32, size: u32) -> i32 {
        let Some(Some(f)) = self.files.get_mut(fd as usize) else { return NOT_FOUND };
        let mut b = vec![0u8; size as usize];
        let mut n = 0;
        while n < b.len() {
            match f.read(&mut b[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
        for (k, x) in b[..n].iter().enumerate() {
            m.w8(buf + k as u32, *x);
        }
        n as i32
    }

    fn write(&mut self, m: &Mem, fd: u32, buf: u32, size: u32) -> i32 {
        let Some(Some(f)) = self.files.get_mut(fd as usize) else { return NOT_FOUND };
        let b: Vec<u8> = (0..size).map(|k| m.r8(buf + k)).collect();
        match f.write_all(&b).and_then(|_| f.flush()) {
            Ok(()) => size as i32,
            Err(_) => NO_CARD,
        }
    }

    fn mkdir(&mut self, m: &Mem, port: u32, name: u32) -> i32 {
        if port != 0 {
            return NO_CARD;
        }
        match self.path(m, name) {
            Some(p) if !p.exists() && fs::create_dir(&p).is_ok() => 0,
            _ => NOT_FOUND,
        }
    }

    fn delete(&mut self, m: &Mem, port: u32, name: u32) -> i32 {
        if port != 0 {
            return NO_CARD;
        }
        let Some(p) = self.path(m, name) else { return NOT_FOUND };
        if p.is_dir() {
            if fs::read_dir(&p).map(|mut d| d.next().is_some()).unwrap_or(true) {
                return NOT_EMPTY;
            }
            return if fs::remove_dir(&p).is_ok() { 0 } else { NOT_FOUND };
        }
        if fs::remove_file(&p).is_ok() { 0 } else { NOT_FOUND }
    }

    fn format(&mut self, port: u32) -> i32 {
        if port != 0 {
            return NO_CARD;
        }
        self.files.clear();
        if let Ok(d) = fs::read_dir(&self.root) {
            for e in d.flatten() {
                let p = e.path();
                let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            }
        }
        0
    }

    /// The entries matching the last part of `name` (`*` and `?` as wildcards) in its folder, written as
    /// `sceMcTblGetDir` (0x40 bytes: created and modified times +0 / +8, the size +0x10, the attributes +0x14,
    /// the name +0x20)
    fn get_dir(&mut self, m: &mut Mem, port: u32, name: u32, max: u32, table: u32) -> i32 {
        if port != 0 {
            return NO_CARD;
        }
        let s = cstr(m, name);
        let s = s.trim_start_matches('/');
        let (dir, pat) = match s.rfind('/') {
            Some(k) => (&s[..k], &s[k + 1..]),
            None => ("", s),
        };
        let Some(folder) = self.path_str(dir) else { return NOT_FOUND };
        let Ok(rd) = fs::read_dir(&folder) else { return NOT_FOUND };
        let mut names: Vec<(String, fs::Metadata)> = Vec::new();
        if !dir.is_empty() && glob(pat, ".") {
            for n in [".", ".."] {
                if let Ok(md) = fs::metadata(&folder) {
                    names.push((n.into(), md));
                }
            }
        }
        let mut found: Vec<(String, fs::Metadata)> =
            rd.flatten().filter_map(|e| Some((e.file_name().into_string().ok()?, e.metadata().ok()?))).collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        names.extend(found.into_iter().filter(|(n, _)| glob(pat, n)));
        let mut n = 0u32;
        for (name, md) in names.into_iter().take(max as usize) {
            let e = table + 0x40 * n;
            for k in 0..0x40 {
                m.w8(e + k, 0);
            }
            let t = md.modified().ok().map(card_time).unwrap_or([0; 8]);
            for (k, x) in t.iter().enumerate() {
                m.w8(e + k as u32, *x);
                m.w8(e + 8 + k as u32, *x);
            }
            m.w32(e + 0x10, if md.is_dir() { 0 } else { md.len() as u32 });
            // readable, writable, executable, closed, exists; a folder's subdirectory bit
            m.w16(e + 0x14, if md.is_dir() { 0x8427 } else { 0x8497 });
            for (k, b) in name.bytes().take(31).enumerate() {
                m.w8(e + 0x20 + k as u32, b);
            }
            n += 1;
        }
        n as i32
    }

    fn path_str(&self, s: &str) -> Option<PathBuf> {
        let mut p = self.root.clone();
        for c in Path::new(s).components() {
            match c {
                Component::Normal(x) => p.push(x),
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some(p)
    }
}

fn put(m: &mut Mem, at: u32, v: u32) {
    if at != 0 {
        m.w32(at, v);
    }
}

fn cstr(m: &Mem, at: u32) -> String {
    let mut b = Vec::new();
    while b.len() < 0x400 {
        let c = m.r8(at + b.len() as u32);
        if c == 0 {
            break;
        }
        b.push(c);
    }
    String::from_utf8_lossy(&b).into_owned()
}

fn glob(p: &str, s: &str) -> bool {
    fn go(p: &[u8], s: &[u8]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some(b'*'), _) => go(&p[1..], s) || (!s.is_empty() && go(p, &s[1..])),
            (Some(b'?'), Some(_)) => go(&p[1..], &s[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &s[1..]),
            _ => false,
        }
    }
    go(p.as_bytes(), s.as_bytes())
}

fn used(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| match e.metadata() {
                    Ok(md) if md.is_dir() => used(&e.path()),
                    Ok(md) => md.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

/// `sceMcStDateTime`: reserved, second, minute, hour, day, month, year (u16), from a file's time (UTC)
fn card_time(t: std::time::SystemTime) -> [u8; 8] {
    let s = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (days, rem) = (s / 86400, s % 86400);
    // days to a civil date (Howard Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
    let y = year.to_le_bytes();
    [0, (rem % 60) as u8, (rem / 60 % 60) as u8, (rem / 3600) as u8, day, month, y[0], y[1]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Mem {
        Mem { regions: vec![(0x0100_0000, vec![0; 0x10000])] }
    }
    fn s(m: &mut Mem, at: u32, t: &str) {
        for (k, b) in t.bytes().chain([0]).enumerate() {
            m.w8(at + k as u32, b);
        }
    }
    fn run(c: &mut VirtualCard, m: &mut Mem, f: u32, a: &[u32]) -> i32 {
        assert_eq!(c.call(m, f, a), Some(0));
        assert_eq!(c.call(m, MC_SYNC, &[1, 0, 0x0100_0000]), Some(1));
        assert_eq!(c.call(m, MC_SYNC, &[1, 0, 0]), Some(u32::MAX));
        m.r32(0x0100_0000) as i32
    }

    #[test]
    fn a_folder_answers_as_a_card() {
        let root = std::env::temp_dir().join(format!("libmc-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut c = VirtualCard::new(&root);
        let mut m = mem();
        let (name, file, buf, tbl) = (0x0100_0100, 0x0100_0200, 0x0100_1000, 0x0100_2000);
        assert_eq!(run(&mut c, &mut m, MC_GET_INFO, &[0, 0, 0x0100_0010, 0x0100_0014, 0x0100_0018]), -1);
        assert_eq!((m.r32(0x0100_0010), m.r32(0x0100_0018)), (2, 1));
        assert_eq!(run(&mut c, &mut m, MC_GET_INFO, &[0, 0, 0x0100_0010, 0x0100_0014, 0x0100_0018]), 0);
        assert_eq!(run(&mut c, &mut m, MC_GET_INFO, &[1, 0, 0x0100_0010, 0x0100_0014, 0x0100_0018]), -10);
        s(&mut m, name, "/BASLUS-20326");
        assert_eq!(run(&mut c, &mut m, MC_MKDIR, &[0, 0, name]), 0);
        assert_eq!(run(&mut c, &mut m, MC_MKDIR, &[0, 0, name]), -4);
        s(&mut m, file, "/BASLUS-20326/SAVE");
        assert_eq!(run(&mut c, &mut m, MC_OPEN, &[0, 0, file, 1]), -4);
        let fd = run(&mut c, &mut m, MC_OPEN, &[0, 0, file, 0x203]) as u32;
        for k in 0..0x100 {
            m.w8(buf + k, k as u8);
        }
        assert_eq!(run(&mut c, &mut m, MC_WRITE, &[fd, buf, 0x100]), 0x100);
        assert_eq!(run(&mut c, &mut m, MC_CLOSE, &[fd]), 0);
        let fd = run(&mut c, &mut m, MC_OPEN, &[0, 0, file, 1]) as u32;
        assert_eq!(run(&mut c, &mut m, MC_READ, &[fd, buf + 0x200, 0x200]), 0x100);
        assert!((0..0x100).all(|k| m.r8(buf + 0x200 + k) == k as u8));
        assert_eq!(run(&mut c, &mut m, MC_CLOSE, &[fd]), 0);
        s(&mut m, name, "/BASLUS-20326/*");
        assert_eq!(run(&mut c, &mut m, MC_GET_DIR, &[0, 0, name, 0, 8, tbl]), 3);
        assert_eq!(m.r32(tbl + 0x80 + 0x10), 0x100);
        assert_eq!(m.r8(tbl + 0x80 + 0x20), b'S');
        s(&mut m, name, "/NOPE/*");
        assert_eq!(run(&mut c, &mut m, MC_GET_DIR, &[0, 0, name, 0, 8, tbl]), -4);
        s(&mut m, name, "/BASLUS-20326");
        assert_eq!(run(&mut c, &mut m, MC_DELETE, &[0, 0, name]), -5);
        assert_eq!(run(&mut c, &mut m, MC_DELETE, &[0, 0, file]), 0);
        assert_eq!(run(&mut c, &mut m, MC_DELETE, &[0, 0, name]), 0);
        s(&mut m, name, "../escape");
        assert_eq!(run(&mut c, &mut m, MC_MKDIR, &[0, 0, name]), -4);
        let _ = fs::remove_dir_all(&root);
    }
}
