//! Bit-for-bit runner verification for `audio_ini_check.rs` (row X3d):
//! - All 18 `IniReader_*` functions (`0x221668..0x221fd8`), zero `TRICKY_CONFIG_DIR` dependency
//! - `SpeechLib_ClearIdCounts` (`0x2badc0`), `SpeechLib_ClearSpareHooks` (`0x2baeb8`),
//!   `SpeechLib_ClearCallbacks` (`0x2baed0`)
//! - `Shape_PaletteFormatIndex` (`0x2c2040`)

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use r5900::Runner;
use tricky_game::audio_ini_check::{
    ini_reader_at_section_end, ini_reader_close, ini_reader_expect, ini_reader_find_section,
    ini_reader_find_section_matching, ini_reader_get_char, ini_reader_next_section,
    ini_reader_open, ini_reader_parse_int, ini_reader_read_float, ini_reader_read_int,
    ini_reader_read_quoted, ini_reader_read_string, ini_reader_read_token, ini_reader_skip_comment,
    ini_reader_skip_line, ini_reader_skip_space, ini_reader_skip_to_next_section,
    shape_palette_format_index, speechlib_clear_callbacks, speechlib_clear_id_counts,
    speechlib_clear_spare_hooks, IniEnv, RO_EQUALS, RO_FMT_FLOAT, RO_FMT_INT, RO_QUOTE,
    RO_RBRACKET,
};
use tricky_game::libsnd_dsp::SndMem;

const THIS_ADDR: u32 = 0x0120_0000;
const BUF_ADDR: u32 = 0x0120_1000;
const NAME_ADDR: u32 = 0x0120_3000;
const ARG_ADDR: u32 = 0x0120_3400;
const OUT_ADDR: u32 = 0x0120_3800;
const SCRATCH_ADDR: u32 = 0x0120_3c00;

#[derive(Default, Clone)]
struct Sm(HashMap<u32, u8>);
impl SndMem for Sm {
    fn r8(&self, a: u32) -> u8 {
        *self.0.get(&a).unwrap_or(&0)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.0.insert(a, v);
    }
}

fn w8_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u8) {
    r.mem.write(a, &[v]).unwrap();
    sm.w8(a, v);
}

fn w32_both(r: &mut Runner, sm: &mut Sm, a: u32, v: u32) {
    r.mem.write_u32(a, v);
    sm.w32(a, v);
}

fn write_bytes_both(r: &mut Runner, sm: &mut Sm, a: u32, bytes: &[u8]) {
    for (i, &b) in bytes.iter().enumerate() {
        w8_both(r, sm, a + i as u32, b);
    }
}

fn write_cstr_both(r: &mut Runner, sm: &mut Sm, a: u32, s: &[u8]) {
    write_bytes_both(r, sm, a, s);
    w8_both(r, sm, a + s.len() as u32, 0);
}

fn read_cstr_runner(m: &mut r5900::Mem, mut a: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut b = [0u8];
        m.read(a, &mut b).unwrap();
        if b[0] == 0 {
            return out;
        }
        out.push(b[0]);
        a = a.wrapping_add(1);
    }
}

fn read_cstr_sm(m: &dyn SndMem, mut a: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = m.r8(a);
        if b == 0 {
            return out;
        }
        out.push(b);
        a = a.wrapping_add(1);
    }
}

fn c_stricmp(a: &[u8], b: &[u8]) -> i32 {
    for i in 0..a.len().min(b.len()) {
        let ca = a[i].to_ascii_lowercase() as i32;
        let cb = b[i].to_ascii_lowercase() as i32;
        if ca != cb {
            return ca - cb;
        }
    }
    if a.len() == b.len() {
        0
    } else if a.len() < b.len() {
        -(b[a.len()].to_ascii_lowercase() as i32)
    } else {
        a[b.len()].to_ascii_lowercase() as i32
    }
}

fn c_strstr(hay_addr: u32, hay: &[u8], needle: &[u8]) -> u32 {
    if needle.is_empty() {
        return hay_addr;
    }
    hay.windows(needle.len())
        .position(|w| w == needle)
        .map(|i| hay_addr.wrapping_add(i as u32))
        .unwrap_or(0)
}

fn parse_sscanf_int(s: &[u8]) -> Option<i32> {
    let st = std::str::from_utf8(s).ok()?.trim_start();
    let mut end = 0;
    for (i, ch) in st.bytes().enumerate() {
        if (i == 0 && (ch == b'-' || ch == b'+')) || ch.is_ascii_digit() {
            end = i + 1;
        } else {
            break;
        }
    }
    st[..end].parse::<i32>().ok()
}

fn parse_sscanf_float(s: &[u8]) -> Option<f32> {
    let st = std::str::from_utf8(s).ok()?.trim_start();
    let mut end = 0;
    for (i, ch) in st.bytes().enumerate() {
        if matches!(ch, b'+' | b'-' | b'.' | b'e' | b'E') || ch.is_ascii_digit() {
            end = i + 1;
        } else {
            break;
        }
    }
    st[..end].parse::<f32>().ok()
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
struct CallLog {
    events: Vec<(u32, Vec<u32>)>,
    next_file_size: u32,
    next_alloc_ptr: u32,
    file_payload: Vec<u8>,
}

struct MockEnv(Rc<RefCell<CallLog>>);

impl IniEnv for MockEnv {
    fn file_size(&mut self, _mem: &mut dyn SndMem, name: u32) -> u32 {
        let mut l = self.0.borrow_mut();
        l.events.push((0x2c7ec8, vec![name]));
        l.next_file_size
    }
    fn alloc_flagged(
        &mut self,
        _mem: &mut dyn SndMem,
        pool: u32,
        size: u32,
        flags: u32,
        name: u32,
    ) -> u32 {
        let mut l = self.0.borrow_mut();
        l.events.push((0x23d3b0, vec![pool, size, flags, name]));
        l.next_alloc_ptr
    }
    fn alloc_std(&mut self, _mem: &mut dyn SndMem, name: u32, size: u32, flags: u32) -> u32 {
        let mut l = self.0.borrow_mut();
        l.events.push((0x2ccf70, vec![name, size, flags]));
        l.next_alloc_ptr
    }
    fn memset(&mut self, mem: &mut dyn SndMem, ptr: u32, val: u32, size: u32) {
        self.0.borrow_mut().events.push((0x2cc808, vec![ptr, val, size]));
        for i in 0..size {
            mem.w8(ptr + i, val as u8);
        }
    }
    fn read_file(&mut self, mem: &mut dyn SndMem, name: u32, dst: u32, size: u32) {
        let payload = {
            let mut l = self.0.borrow_mut();
            l.events.push((0x2c82f0, vec![name, dst, size]));
            l.file_payload.clone()
        };
        if dst != 0 {
            for (i, &b) in payload.iter().enumerate() {
                mem.w8(dst + i as u32, b);
            }
        }
    }
    fn free(&mut self, _mem: &mut dyn SndMem, ptr: u32) {
        self.0.borrow_mut().events.push((0x114f80, vec![ptr]));
    }
    fn stricmp(&mut self, mem: &mut dyn SndMem, a: u32, b: u32) -> i32 {
        c_stricmp(&read_cstr_sm(mem, a), &read_cstr_sm(mem, b))
    }
    fn strstr(&mut self, mem: &mut dyn SndMem, haystack: u32, needle: u32) -> u32 {
        c_strstr(haystack, &read_cstr_sm(mem, haystack), &read_cstr_sm(mem, needle))
    }
    fn strcpy(&mut self, mem: &mut dyn SndMem, dst: u32, src: u32) -> u32 {
        let bytes = read_cstr_sm(mem, src);
        for (i, &b) in bytes.iter().enumerate() {
            mem.w8(dst + i as u32, b);
        }
        mem.w8(dst + bytes.len() as u32, 0);
        dst
    }
    fn sscanf(&mut self, mem: &mut dyn SndMem, buf: u32, fmt: u32, out_ptr: u32) -> i32 {
        let s = read_cstr_sm(mem, buf);
        let f = read_cstr_sm(mem, fmt);
        if f == b"%d" {
            if let Some(v) = parse_sscanf_int(&s) {
                mem.w32(out_ptr, v as u32);
                return 1;
            }
        } else if f == b"%f" {
            if let Some(v) = parse_sscanf_float(&s) {
                mem.w32(out_ptr, v.to_bits());
                return 1;
            }
        }
        0
    }
}

fn setup_ini_runner(log: &Rc<RefCell<CallLog>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    for a in [
        0x2217d8u32,
        0x2217f0,
        0x2218c0,
        0x221918,
        0x221988,
        0x221a00,
        0x221af0,
        0x221b60,
        0x221be8,
        0x221c90,
        0x221d58,
        0x221da0,
        0x221de8,
        0x221e90,
        0x221ef8,
        0x221f70,
        0x221fd8,
    ] {
        r.allow(a);
    }

    let l = log.clone();
    r.stub(0x2c7ec8, move |c, _| {
        let mut lg = l.borrow_mut();
        lg.events.push((0x2c7ec8, vec![c.gpr(4) as u32]));
        c.set_gpr(2, lg.next_file_size as u64);
    });
    let l = log.clone();
    r.stub(0x23d3b0, move |c, _| {
        let mut lg = l.borrow_mut();
        lg.events.push((
            0x23d3b0,
            vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32, c.gpr(7) as u32],
        ));
        c.set_gpr(2, lg.next_alloc_ptr as u64);
    });
    let l = log.clone();
    r.stub(0x2ccf70, move |c, _| {
        let mut lg = l.borrow_mut();
        lg.events.push((0x2ccf70, vec![c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32]));
        c.set_gpr(2, lg.next_alloc_ptr as u64);
    });
    let l = log.clone();
    r.stub(0x2cc808, move |c, m| {
        let (ptr, val, sz) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
        l.borrow_mut().events.push((0x2cc808, vec![ptr, val, sz]));
        let buf = vec![val as u8; sz as usize];
        m.write(ptr, &buf).unwrap();
    });
    let l = log.clone();
    r.stub(0x2c82f0, move |c, m| {
        let (name, dst, sz) = (c.gpr(4) as u32, c.gpr(5) as u32, c.gpr(6) as u32);
        let payload = {
            let mut lg = l.borrow_mut();
            lg.events.push((0x2c82f0, vec![name, dst, sz]));
            lg.file_payload.clone()
        };
        if dst != 0 {
            m.write(dst, &payload).unwrap();
        }
    });
    let l = log.clone();
    r.stub(0x114f80, move |c, _| {
        l.borrow_mut().events.push((0x114f80, vec![c.gpr(4) as u32]));
    });
    r.stub(0x2fcc98, |c, m| {
        let a = read_cstr_runner(m, c.gpr(4) as u32);
        let b = read_cstr_runner(m, c.gpr(5) as u32);
        c.set_gpr(2, c_stricmp(&a, &b) as i64 as u64);
    });
    r.stub(0x2fd7f0, |c, m| {
        let h_addr = c.gpr(4) as u32;
        let h = read_cstr_runner(m, h_addr);
        let n = read_cstr_runner(m, c.gpr(5) as u32);
        c.set_gpr(2, c_strstr(h_addr, &h, &n) as u64);
    });
    r.stub(0x2fd14c, |c, m| {
        let dst = c.gpr(4) as u32;
        let src = read_cstr_runner(m, c.gpr(5) as u32);
        m.write(dst, &src).unwrap();
        m.write(dst + src.len() as u32, &[0]).unwrap();
        c.set_gpr(2, dst as u64);
    });
    r.stub(0x2fcaa0, |c, m| {
        let s = read_cstr_runner(m, c.gpr(4) as u32);
        let f = read_cstr_runner(m, c.gpr(5) as u32);
        let out = c.gpr(6) as u32;
        let ok = if f == b"%d" {
            if let Some(v) = parse_sscanf_int(&s) {
                m.write_u32(out, v as u32);
                1
            } else {
                0
            }
        } else if f == b"%f" {
            if let Some(v) = parse_sscanf_float(&s) {
                m.write_u32(out, v.to_bits());
                1
            } else {
                0
            }
        } else {
            0
        };
        c.set_gpr(2, ok);
    });
    Some(r)
}

fn sync_rodata(r: &mut Runner, sm: &mut Sm) {
    for addr in [RO_RBRACKET, RO_QUOTE, RO_FMT_FLOAT, RO_FMT_INT, RO_EQUALS] {
        let s = read_cstr_runner(&mut r.mem, addr);
        for (i, &b) in s.iter().enumerate() {
            sm.w8(addr + i as u32, b);
        }
        sm.w8(addr + s.len() as u32, 0);
    }
}

fn init_reader_buf(r: &mut Runner, sm: &mut Sm, text: &[u8]) {
    write_cstr_both(r, sm, BUF_ADDR, text);
    w32_both(r, sm, THIS_ADDR + 0, text.len() as u32);
    w32_both(r, sm, THIS_ADDR + 4, BUF_ADDR);
    w32_both(r, sm, THIS_ADDR + 8, BUF_ADDR);
    for i in 0..0x80u32 {
        w8_both(r, sm, THIS_ADDR + 0x0c + i, 0xaa);
    }
}

fn assert_reader_eq(r: &mut Runner, sm: &Sm, label: &str) {
    for off in [0u32, 4, 8] {
        assert_eq!(
            sm.r32(THIS_ADDR + off),
            r.mem.read_u32(THIS_ADDR + off),
            "{label}: header +{off:#x}"
        );
    }
    let mut r_tok = [0u8; 0x80];
    r.mem.read(THIS_ADDR + 0x0c, &mut r_tok).unwrap();
    for i in 0..0x80usize {
        assert_eq!(
            sm.r8(THIS_ADDR + 0x0c + i as u32),
            r_tok[i],
            "{label}: tok[{i}]"
        );
    }
}

#[test]
fn ini_reader_open_and_close_match() {
    let r_log = Rc::new(RefCell::new(CallLog::default()));
    let Some(mut r) = setup_ini_runner(&r_log) else { return };
    let mut sm = Sm::default();
    sync_rodata(&mut r, &mut sm);

    let cases: &[(u32, u32, u32, &[u8])] = &[
        (0, 0x0000_0000, BUF_ADDR, b""),
        (12, 0x0000_0004, BUF_ADDR, b"[SEC]\nK=123\n"),
        (12, 0x4000_0007, BUF_ADDR, b"[SEC]\nK=123\n"),
        (12, 0x8000_0005, BUF_ADDR, b"[SEC]\nK=123\n"),
        (12, 0xc000_0009, BUF_ADDR, b"[SEC]\nK=123\n"),
    ];

    for (idx, &(sz, flags, ptr, payload)) in cases.iter().enumerate() {
        write_cstr_both(&mut r, &mut sm, NAME_ADDR, b"AUDIO.INF");
        write_bytes_both(&mut r, &mut sm, BUF_ADDR, &[0x55; 0x20]);
        for off in [0u32, 4, 8] {
            w32_both(&mut r, &mut sm, THIS_ADDR + off, 0x1111_1111);
        }

        let init_log = CallLog {
            events: Vec::new(),
            next_file_size: sz,
            next_alloc_ptr: ptr,
            file_payload: payload.to_vec(),
        };
        *r_log.borrow_mut() = init_log.clone();
        let p_log = Rc::new(RefCell::new(init_log));
        let mut env = MockEnv(p_log.clone());

        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.cpu.set_gpr(5, NAME_ADDR as u64);
        r.cpu.set_gpr(6, flags as i32 as i64 as u64);
        r.call(0x0022_1668).unwrap();
        let want_ret = r.cpu.gpr(2) as u32;
        let got_ret = ini_reader_open(&mut sm, &mut env, THIS_ADDR, NAME_ADDR, flags);

        assert_eq!(got_ret, want_ret, "open case {idx} ret");
        assert_eq!(p_log.borrow().events, r_log.borrow().events, "open case {idx} calls");
        for off in [0u32, 4, 8] {
            assert_eq!(sm.r32(THIS_ADDR + off), r.mem.read_u32(THIS_ADDR + off), "open case {idx} +{off}");
        }
        let mut r_buf = [0u8; 0x20];
        r.mem.read(BUF_ADDR, &mut r_buf).unwrap();
        for i in 0..0x20usize {
            assert_eq!(sm.r8(BUF_ADDR + i as u32), r_buf[i], "open case {idx} buf[{i}]");
        }

        // Now test IniReader_Close with delete_flags = 0, 1, 2, 3
        for del in 0..4u32 {
            r_log.borrow_mut().events.clear();
            p_log.borrow_mut().events.clear();
            r.cpu.set_gpr(4, THIS_ADDR as u64);
            r.cpu.set_gpr(5, del as u64);
            r.call(0x0022_1788).unwrap();
            ini_reader_close(&mut sm, &mut env, THIS_ADDR, del);
            assert_eq!(p_log.borrow().events, r_log.borrow().events, "close case {idx} del={del}");
        }
    }
}

#[test]
fn ini_reader_low_level_scanners_match() {
    let r_log = Rc::new(RefCell::new(CallLog::default()));
    let Some(mut r) = setup_ini_runner(&r_log) else { return };
    let mut sm = Sm::default();
    sync_rodata(&mut r, &mut sm);

    let samples: &[&[u8]] = &[
        b"",
        b"   \t\r\n  # comment line\r\n; semi comment\n[Sec1]\n  key = \"val\"",
        b"# eof comment without newline",
        b"; semi\nnext",
        b"abc\r\ndef",
        b"abc\ndef",
        b"no_newline_at_all",
        b"   [Bracket]",
        b"   plain_token  rest",
        b"  \"quoted text\"  tail",
        b"  \"\"  empty",
    ];

    for (si, &text) in samples.iter().enumerate() {
        // GetChar
        if !text.is_empty() {
            init_reader_buf(&mut r, &mut sm, text);
            r.cpu.set_gpr(4, THIS_ADDR as u64);
            r.call(0x0022_17d8).unwrap();
            let want = r.cpu.gpr(2) as i8;
            let got = ini_reader_get_char(&mut sm, THIS_ADDR);
            assert_eq!(got, want, "GetChar s={si}");
            assert_reader_eq(&mut r, &sm, &format!("GetChar s={si}"));
        }

        // SkipLine
        init_reader_buf(&mut r, &mut sm, text);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1988).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_skip_line(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "SkipLine s={si}");
        assert_reader_eq(&mut r, &sm, &format!("SkipLine s={si}"));

        // SkipComment
        init_reader_buf(&mut r, &mut sm, text);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_18c0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_skip_comment(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "SkipComment s={si}");
        assert_reader_eq(&mut r, &sm, &format!("SkipComment s={si}"));

        // SkipSpace
        init_reader_buf(&mut r, &mut sm, text);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_17f0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_skip_space(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "SkipSpace s={si}");
        assert_reader_eq(&mut r, &sm, &format!("SkipSpace s={si}"));

        // ReadToken
        init_reader_buf(&mut r, &mut sm, text);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1c90).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = ini_reader_read_token(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "ReadToken s={si}");
        assert_reader_eq(&mut r, &sm, &format!("ReadToken s={si}"));
    }

    // ReadQuoted on valid quoted inputs
    for (qi, &text) in [b"  \"hello world\" rest".as_slice(), b"\t\"\"x", b"# c\n\"abc123\""].iter().enumerate() {
        init_reader_buf(&mut r, &mut sm, text);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1be8).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = ini_reader_read_quoted(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "ReadQuoted q={qi}");
        assert_reader_eq(&mut r, &sm, &format!("ReadQuoted q={qi}"));
    }

    // Expect: match, mismatch, empty pat, empty input, exact EOF match, short EOF
    let expect_cases: &[(&[u8], &[u8])] = &[
        (b"  = 123", b"="),
        (b"  != 123", b"="),
        (b"  hello world", b"hello"),
        (b"  hello", b"hello"),
        (b"  hel", b"hello"),
        (b"", b"abc"),
        (b"  abc", b""),
        (b"", b""),
    ];
    for (ei, &(text, pat)) in expect_cases.iter().enumerate() {
        init_reader_buf(&mut r, &mut sm, text);
        write_cstr_both(&mut r, &mut sm, ARG_ADDR, pat);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.cpu.set_gpr(5, ARG_ADDR as u64);
        r.call(0x0022_1de8).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_expect(&mut sm, THIS_ADDR, ARG_ADDR);
        assert_eq!(got, want, "Expect e={ei}");
        assert_reader_eq(&mut r, &sm, &format!("Expect e={ei}"));
    }
}

#[test]
fn ini_reader_sections_and_kv_readers_match() {
    let r_log = Rc::new(RefCell::new(CallLog::default()));
    let Some(mut r) = setup_ini_runner(&r_log) else { return };
    let mut sm = Sm::default();
    sync_rodata(&mut r, &mut sm);
    let p_log = Rc::new(RefCell::new(CallLog::default()));
    let mut env = MockEnv(p_log);

    let doc: &[u8] = b"\
# header comment\r\n\
; another comment\n\
[EmptySec]\n\
[Audio_Main]\r\n\
  Title = \"SSX Tricky\"\n\
  Volume = 85\n\
  Pitch = -1.25\n\
  BadKey : 99\n\
[GARIBALDI_RACE]\n\
  Track = \"Garibaldi\"\n\
  LapCount = -42\n\
  Gain = 0.5\n\
";

    // NextSection loop
    init_reader_buf(&mut r, &mut sm, doc);
    for step in 0..5 {
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1a00).unwrap();
        let want = r.cpu.gpr(2) as u32;
        let got = ini_reader_next_section(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "NextSection step {step}");
        assert_reader_eq(&mut r, &sm, &format!("NextSection step {step}"));
    }

    // SkipToNextSection & AtSectionEnd across multiple starting offsets
    for &start_off in &[0u32, 35, 45, 55, 110, doc.len() as u32, doc.len() as u32 + 4] {
        init_reader_buf(&mut r, &mut sm, doc);
        w32_both(&mut r, &mut sm, THIS_ADDR + 8, BUF_ADDR + start_off);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1e90).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_at_section_end(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "AtSectionEnd off={start_off}");
        assert_reader_eq(&mut r, &sm, &format!("AtSectionEnd off={start_off}"));
    }

    for &start_off in &[0u32, 35, 55] {
        init_reader_buf(&mut r, &mut sm, doc);
        w32_both(&mut r, &mut sm, THIS_ADDR + 8, BUF_ADDR + start_off);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1918).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_skip_to_next_section(&mut sm, THIS_ADDR);
        assert_eq!(got, want, "SkipToNextSection off={start_off}");
        assert_reader_eq(&mut r, &sm, &format!("SkipToNextSection off={start_off}"));
    }

    // FindSection (case-insensitive + miss)
    for target in [b"audio_main".as_slice(), b"GARIBALDI_RACE", b"NoSuchSection"] {
        init_reader_buf(&mut r, &mut sm, doc);
        write_cstr_both(&mut r, &mut sm, ARG_ADDR, target);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.cpu.set_gpr(5, ARG_ADDR as u64);
        r.call(0x0022_1af0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_find_section(&mut sm, &mut env, THIS_ADDR, ARG_ADDR);
        assert_eq!(got, want, "FindSection {:?}", String::from_utf8_lossy(target));
        assert_reader_eq(&mut r, &sm, "FindSection");
    }

    // FindSectionMatching (pattern prefix of section, section prefix of pattern, miss)
    for pat in [b"Audio".as_slice(), b"GARIBALDI_RACE_EXTRA", b"ZZZZ"] {
        init_reader_buf(&mut r, &mut sm, doc);
        write_cstr_both(&mut r, &mut sm, ARG_ADDR, pat);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.cpu.set_gpr(5, ARG_ADDR as u64);
        r.call(0x0022_1b60).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_find_section_matching(&mut sm, &mut env, THIS_ADDR, ARG_ADDR);
        assert_eq!(got, want, "FindSectionMatching {:?}", String::from_utf8_lossy(pat));
        assert_reader_eq(&mut r, &sm, "FindSectionMatching");
    }

    // ParseInt directly
    for s in [b"  42 rest".as_slice(), b" -999\n", b" +17\t", b" 0"] {
        init_reader_buf(&mut r, &mut sm, s);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.call(0x0022_1da0).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = ini_reader_parse_int(&mut sm, &mut env, THIS_ADDR, SCRATCH_ADDR);
        assert_eq!(got, want, "ParseInt {:?}", String::from_utf8_lossy(s));
        assert_reader_eq(&mut r, &sm, "ParseInt");
    }

    // Full ReadString / ReadInt / ReadFloat walkthrough inside [Audio_Main]
    init_reader_buf(&mut r, &mut sm, doc);
    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"AUDIO_MAIN");
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.cpu.set_gpr(5, ARG_ADDR as u64);
    r.call(0x0022_1af0).unwrap();
    assert_eq!(ini_reader_find_section(&mut sm, &mut env, THIS_ADDR, ARG_ADDR), 1);

    // 1) ReadToken -> "Title", test mismatch ReadInt then matching ReadString
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.call(0x0022_1c90).unwrap();
    ini_reader_read_token(&mut sm, THIS_ADDR);

    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"WrongKey");
    w32_both(&mut r, &mut sm, OUT_ADDR, 0xdead_beef);
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.cpu.set_gpr(5, ARG_ADDR as u64);
    r.cpu.set_gpr(6, OUT_ADDR as u64);
    r.call(0x0022_1ef8).unwrap();
    let want = r.cpu.gpr(2) as u32 as i32;
    let got = ini_reader_read_string(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR);
    assert_eq!(got, want);
    assert_eq!(got, 0);

    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"title");
    write_bytes_both(&mut r, &mut sm, OUT_ADDR, &[0xcc; 32]);
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.cpu.set_gpr(5, ARG_ADDR as u64);
    r.cpu.set_gpr(6, OUT_ADDR as u64);
    r.call(0x0022_1ef8).unwrap();
    let want = r.cpu.gpr(2) as u32 as i32;
    let got = ini_reader_read_string(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR);
    assert_eq!(got, want);
    assert_eq!(got, 1);
    assert_eq!(read_cstr_sm(&sm, OUT_ADDR), read_cstr_runner(&mut r.mem, OUT_ADDR));
    assert_eq!(read_cstr_sm(&sm, OUT_ADDR), b"SSX Tricky");

    // 2) ReadToken -> "Volume", ReadInt
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.call(0x0022_1c90).unwrap();
    ini_reader_read_token(&mut sm, THIS_ADDR);
    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"volume");
    w32_both(&mut r, &mut sm, OUT_ADDR, 0xdead_beef);
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.cpu.set_gpr(5, ARG_ADDR as u64);
    r.cpu.set_gpr(6, OUT_ADDR as u64);
    r.call(0x0022_1fd8).unwrap();
    let want = r.cpu.gpr(2) as u32 as i32;
    let got = ini_reader_read_int(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR, SCRATCH_ADDR);
    assert_eq!(got, want);
    assert_eq!(got, 1);
    assert_eq!(sm.r32(OUT_ADDR), r.mem.read_u32(OUT_ADDR));
    assert_eq!(sm.r32(OUT_ADDR), 85);

    // 3) ReadToken -> "Pitch", ReadFloat
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.call(0x0022_1c90).unwrap();
    ini_reader_read_token(&mut sm, THIS_ADDR);
    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"PITCH");
    w32_both(&mut r, &mut sm, OUT_ADDR, 0xdead_beef);
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.cpu.set_gpr(5, ARG_ADDR as u64);
    r.cpu.set_gpr(6, OUT_ADDR as u64);
    r.call(0x0022_1f70).unwrap();
    let want = r.cpu.gpr(2) as u32 as i32;
    let got = ini_reader_read_float(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR, SCRATCH_ADDR);
    assert_eq!(got, want);
    assert_eq!(got, 1);
    assert_eq!(sm.r32(OUT_ADDR), r.mem.read_u32(OUT_ADDR));
    assert_eq!(sm.r32(OUT_ADDR), (-1.25f32).to_bits());

    // 4) ReadToken -> "BadKey" followed by ':' instead of '=' -> all three fail returning 0
    r.cpu.set_gpr(4, THIS_ADDR as u64);
    r.call(0x0022_1c90).unwrap();
    ini_reader_read_token(&mut sm, THIS_ADDR);
    let saved_cur = sm.r32(THIS_ADDR + 8);
    write_cstr_both(&mut r, &mut sm, ARG_ADDR, b"BadKey");
    for &(addr, kind) in &[(0x0022_1ef8u32, 0u8), (0x0022_1f70, 1), (0x0022_1fd8, 2)] {
        w32_both(&mut r, &mut sm, THIS_ADDR + 8, saved_cur);
        r.cpu.set_gpr(4, THIS_ADDR as u64);
        r.cpu.set_gpr(5, ARG_ADDR as u64);
        r.cpu.set_gpr(6, OUT_ADDR as u64);
        r.call(addr).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        let got = match kind {
            0 => ini_reader_read_string(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR),
            1 => ini_reader_read_float(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR, SCRATCH_ADDR),
            _ => ini_reader_read_int(&mut sm, &mut env, THIS_ADDR, ARG_ADDR, OUT_ADDR, SCRATCH_ADDR),
        };
        assert_eq!(got, want, "BadKey missing '=' kind={kind}");
        assert_eq!(got, 0);
        assert_reader_eq(&mut r, &sm, &format!("BadKey kind={kind}"));
    }
}

#[test]
fn speechlib_clears_and_shape_palette_format_match() {
    let Some(mut r) = Runner::from_env() else { return };
    let mut sm = Sm::default();

    // SpeechLib_ClearIdCounts 0x2badc0 (0x3494b0..0x3494f0)
    for off in 0..0x48u32 {
        w8_both(&mut r, &mut sm, 0x0034_94ac + off, (off as u8).wrapping_mul(37).wrapping_add(11));
    }
    r.call(0x002b_adc0).unwrap();
    speechlib_clear_id_counts(&mut sm);
    let mut buf = [0u8; 0x48];
    r.mem.read(0x0034_94ac, &mut buf).unwrap();
    for i in 0..0x48usize {
        assert_eq!(sm.r8(0x0034_94ac + i as u32), buf[i], "ClearIdCounts byte {i}");
    }

    // SpeechLib_ClearSpareHooks 0x2baeb8 (0x348df8..0x348e04)
    for off in 0..0x18u32 {
        w8_both(&mut r, &mut sm, 0x0034_8df4 + off, 0xa5 ^ (off as u8));
    }
    r.call(0x002b_aeb8).unwrap();
    speechlib_clear_spare_hooks(&mut sm);
    let mut buf2 = [0u8; 0x18];
    r.mem.read(0x0034_8df4, &mut buf2).unwrap();
    for i in 0..0x18usize {
        assert_eq!(sm.r8(0x0034_8df4 + i as u32), buf2[i], "ClearSpareHooks byte {i}");
    }

    // SpeechLib_ClearCallbacks 0x2baed0 (0x348de0..0x348dec)
    for off in 0..0x18u32 {
        w8_both(&mut r, &mut sm, 0x0034_8ddc + off, 0x5a ^ (off as u8));
    }
    r.call(0x002b_aed0).unwrap();
    speechlib_clear_callbacks(&mut sm);
    let mut buf3 = [0u8; 0x18];
    r.mem.read(0x0034_8ddc, &mut buf3).unwrap();
    for i in 0..0x18usize {
        assert_eq!(sm.r8(0x0034_8ddc + i as u32), buf3[i], "ClearCallbacks byte {i}");
    }

    // Shape_PaletteFormatIndex 0x2c2040
    for fmt in (-8..=64).chain([i32::MIN, -1, 0x100, i32::MAX]) {
        r.cpu.set_gpr(4, fmt as i64 as u64);
        r.call(0x002c_2040).unwrap();
        let want = r.cpu.gpr(2) as u32 as i32;
        assert_eq!(shape_palette_format_index(fmt), want, "Shape_PaletteFormatIndex fmt={fmt:#x}");
    }
}
