//! 1:1 port of the 18 `audio` `IniReader_*` functions (`0x221668..0x221fd8`),
//! the 3 `SpeechLib_Clear*` functions (`0x2badc0`, `0x2baeb8`, `0x2baed0`), and
//! `Shape_PaletteFormatIndex` (`0x2c2040`) from `SLUS_203.26` (row X3d).

use crate::libsnd_dsp::SndMem;

pub const RO_RBRACKET: u32 = 0x0039_fd38; // "]"
pub const RO_QUOTE: u32 = 0x0039_fd40; // "\""
pub const RO_FMT_FLOAT: u32 = 0x0039_fd48; // "%f"
pub const RO_FMT_INT: u32 = 0x0039_fd50; // "%d"
pub const RO_EQUALS: u32 = 0x0039_fd58; // "="

/// External host calls made by `IniReader_*`.
pub trait IniEnv {
    /// `0x2c7ec8`: file size by name.
    fn file_size(&mut self, mem: &mut dyn SndMem, name: u32) -> u32;
    /// `0x23d3b0`: flagged allocator `(pool, size, flags, name, 0, 0)`.
    fn alloc_flagged(
        &mut self,
        mem: &mut dyn SndMem,
        pool: u32,
        size: u32,
        flags: u32,
        name: u32,
    ) -> u32;
    /// `0x2ccf70`: standard allocator `(name, size, flags)`.
    fn alloc_std(&mut self, mem: &mut dyn SndMem, name: u32, size: u32, flags: u32) -> u32;
    /// `0x2cc808`: `memset_word(ptr, val, size)`.
    fn memset(&mut self, mem: &mut dyn SndMem, ptr: u32, val: u32, size: u32);
    /// `0x2c82f0`: read file `(name, dst, size)`.
    fn read_file(&mut self, mem: &mut dyn SndMem, name: u32, dst: u32, size: u32);
    /// `0x114f80`: `free(ptr)`.
    fn free(&mut self, mem: &mut dyn SndMem, ptr: u32);
    /// `0x2fcc98`: `stricmp(a, b) -> i32`.
    fn stricmp(&mut self, mem: &mut dyn SndMem, a: u32, b: u32) -> i32;
    /// `0x2fd7f0`: `strstr(haystack, needle) -> u32`.
    fn strstr(&mut self, mem: &mut dyn SndMem, haystack: u32, needle: u32) -> u32;
    /// `0x2fd14c`: `strcpy(dst, src) -> u32`.
    fn strcpy(&mut self, mem: &mut dyn SndMem, dst: u32, src: u32) -> u32;
    /// `0x2fcaa0`: `sscanf(buf, fmt, out_ptr) -> i32`.
    fn sscanf(&mut self, mem: &mut dyn SndMem, buf: u32, fmt: u32, out_ptr: u32) -> i32;
}

/// `IniReader_Open` 0x221668
pub fn ini_reader_open(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    name: u32,
    flags: u32,
) -> u32 {
    mem.w32(this.wrapping_add(4), 0);
    mem.w32(this.wrapping_add(8), 0);
    let size = env.file_size(mem, name);
    mem.w32(this, size);
    if size == 0 {
        return this;
    }
    let alloc_sz = size.wrapping_add(1);
    let buf = if (flags & 0x4000_0000) != 0 {
        env.alloc_flagged(mem, 0x0034_5e48, alloc_sz, flags, name)
    } else {
        env.alloc_std(mem, name, alloc_sz, flags & 0x03ff_ffff)
    };
    if buf != 0 {
        if (flags as i32) < 0 {
            env.memset(mem, buf, 0, alloc_sz);
        } else {
            env.memset(mem, buf, 0xdead_c0ed, alloc_sz);
        }
    }
    let cur_size = mem.r32(this);
    mem.w32(this.wrapping_add(4), buf);
    env.read_file(mem, name, buf, cur_size.wrapping_add(1));
    let buf2 = mem.r32(this.wrapping_add(4));
    let size2 = mem.r32(this);
    mem.w32(this.wrapping_add(8), buf2);
    mem.w8(buf2.wrapping_add(size2), 0);
    this
}

/// `IniReader_Close` 0x221788
pub fn ini_reader_close(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    delete_flags: u32,
) {
    let buf = mem.r32(this.wrapping_add(4));
    env.free(mem, buf);
    if (delete_flags & 1) != 0 {
        env.free(mem, this);
    }
}

/// `IniReader_GetChar` 0x2217d8
pub fn ini_reader_get_char(mem: &mut dyn SndMem, this: u32) -> i8 {
    let p = mem.r32(this.wrapping_add(8));
    let c = mem.r8(p) as i8;
    mem.w32(this.wrapping_add(8), p.wrapping_add(1));
    c
}

/// `IniReader_SkipLine` 0x221988
pub fn ini_reader_skip_line(mem: &mut dyn SndMem, this: u32) -> i32 {
    loop {
        let p = mem.r32(this.wrapping_add(8));
        let c = mem.r8(p) as i8;
        if c == 0 {
            return 1;
        }
        if c == 0x0d || c == 0x0a {
            return 0;
        }
        ini_reader_get_char(mem, this);
    }
}

/// `IniReader_SkipComment` 0x2218c0
pub fn ini_reader_skip_comment(mem: &mut dyn SndMem, this: u32) -> i32 {
    let p = mem.r32(this.wrapping_add(8));
    let c = mem.r8(p) as i8;
    if c == 0 {
        return 1;
    }
    if c == b'#' as i8 || c == b';' as i8 {
        if ini_reader_skip_line(mem, this) != 0 {
            1
        } else {
            0
        }
    } else {
        0
    }
}

/// `IniReader_SkipSpace` 0x2217f0
pub fn ini_reader_skip_space(mem: &mut dyn SndMem, this: u32) -> i32 {
    loop {
        let p = mem.r32(this.wrapping_add(8));
        if mem.r8(p) == 0 {
            return 1;
        }
        if ini_reader_skip_comment(mem, this) == 1 {
            return 1;
        }
        let p2 = mem.r32(this.wrapping_add(8));
        let c = mem.r8(p2) as i8;
        if c == 0x20 || c == 0x09 || c == 0x0a || c == 0x0d {
            ini_reader_get_char(mem, this);
        } else {
            return if c == b'[' as i8 { 1 } else { 0 };
        }
    }
}

/// `IniReader_Expect` 0x221de8
pub fn ini_reader_expect(mem: &mut dyn SndMem, this: u32, pat: u32) -> i32 {
    ini_reader_skip_space(mem, this);
    let p = mem.r32(this.wrapping_add(8));
    if mem.r8(p) == 0 {
        return mem.r8(pat) as i8 as i32;
    }
    if mem.r8(pat) == 0 {
        return 0;
    }
    let mut idx = 0u32;
    loop {
        let c = ini_reader_get_char(mem, this);
        let want = mem.r8(pat.wrapping_add(idx)) as i8;
        if c != want {
            return 1;
        }
        let next_p = mem.r32(this.wrapping_add(8));
        let next_in = mem.r8(next_p);
        idx = idx.wrapping_add(1);
        if next_in == 0 {
            return mem.r8(pat.wrapping_add(idx)) as i8 as i32;
        }
        if mem.r8(pat.wrapping_add(idx)) == 0 {
            return 0;
        }
    }
}

/// `IniReader_NextSection` 0x221a00
pub fn ini_reader_next_section(mem: &mut dyn SndMem, this: u32) -> u32 {
    let tok = this.wrapping_add(0x0c);
    loop {
        let p = mem.r32(this.wrapping_add(8));
        if mem.r8(p) == 0 {
            return 0;
        }
        ini_reader_skip_comment(mem, this);
        let c = ini_reader_get_char(mem, this);
        if c == b'[' as i8 {
            let mut idx = 0u32;
            while mem.r8(mem.r32(this.wrapping_add(8))) != b']' {
                let ch = ini_reader_get_char(mem, this);
                mem.w8(tok.wrapping_add(idx), ch as u8);
                idx = idx.wrapping_add(1);
            }
            if ini_reader_expect(mem, this, RO_RBRACKET) != 0 {
                return 0;
            }
            mem.w8(tok.wrapping_add(idx), 0);
            return tok;
        }
    }
}

/// `IniReader_AtSectionEnd` 0x221e90
pub fn ini_reader_at_section_end(mem: &mut dyn SndMem, this: u32) -> i32 {
    let cur = mem.r32(this.wrapping_add(8));
    let buf = mem.r32(this.wrapping_add(4));
    let size = mem.r32(this) as i32;
    if (cur.wrapping_sub(buf) as i32) >= size {
        return 1;
    }
    ini_reader_skip_space(mem, this);
    let c = mem.r8(mem.r32(this.wrapping_add(8))) as i8;
    if c == 0 || c == b'[' as i8 {
        1
    } else {
        0
    }
}

/// `IniReader_SkipToNextSection` 0x221918
pub fn ini_reader_skip_to_next_section(mem: &mut dyn SndMem, this: u32) -> i32 {
    ini_reader_skip_space(mem, this);
    while mem.r8(mem.r32(this.wrapping_add(8))) == b'[' {
        ini_reader_next_section(mem, this);
        ini_reader_skip_space(mem, this);
    }
    ini_reader_at_section_end(mem, this)
}

/// `IniReader_FindSection` 0x221af0
pub fn ini_reader_find_section(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    target: u32,
) -> i32 {
    loop {
        if mem.r8(mem.r32(this.wrapping_add(8))) == 0 {
            return 0;
        }
        let sec = ini_reader_next_section(mem, this);
        if sec == 0 {
            return 0;
        }
        if env.stricmp(mem, sec, target) == 0 {
            return 1;
        }
    }
}

/// `IniReader_FindSectionMatching` 0x221b60
pub fn ini_reader_find_section_matching(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    pattern: u32,
) -> i32 {
    loop {
        if mem.r8(mem.r32(this.wrapping_add(8))) == 0 {
            return 0;
        }
        let sec = ini_reader_next_section(mem, this);
        if sec == 0 {
            return 0;
        }
        if env.strstr(mem, pattern, sec) == pattern || env.strstr(mem, sec, pattern) == sec {
            return 1;
        }
    }
}

/// `IniReader_ReadQuoted` 0x221be8
pub fn ini_reader_read_quoted(mem: &mut dyn SndMem, this: u32) -> u32 {
    let tok = this.wrapping_add(0x0c);
    ini_reader_skip_space(mem, this);
    let _ = ini_reader_expect(mem, this, RO_QUOTE);
    let mut idx = 0u32;
    while mem.r8(mem.r32(this.wrapping_add(8))) != b'"' {
        let ch = ini_reader_get_char(mem, this);
        mem.w8(tok.wrapping_add(idx), ch as u8);
        idx = idx.wrapping_add(1);
    }
    let _ = ini_reader_expect(mem, this, RO_QUOTE);
    mem.w8(tok.wrapping_add(idx), 0);
    tok
}

/// `IniReader_ReadToken` 0x221c90
pub fn ini_reader_read_token(mem: &mut dyn SndMem, this: u32) -> u32 {
    let tok = this.wrapping_add(0x0c);
    ini_reader_skip_space(mem, this);
    let mut idx = 0u32;
    loop {
        let c = mem.r8(mem.r32(this.wrapping_add(8))) as i8;
        if c == 0 || c == 0x20 || c == 0x09 || c == 0x0a || c == 0x0d {
            break;
        }
        let ch = ini_reader_get_char(mem, this);
        mem.w8(tok.wrapping_add(idx), ch as u8);
        idx = idx.wrapping_add(1);
    }
    mem.w8(tok.wrapping_add(idx), 0);
    tok
}

/// `IniReader_ParseFloat` 0x221d58
pub fn ini_reader_parse_float(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    scratch: u32,
) -> f32 {
    ini_reader_skip_space(mem, this);
    ini_reader_read_token(mem, this);
    env.sscanf(mem, this.wrapping_add(0x0c), RO_FMT_FLOAT, scratch);
    f32::from_bits(mem.r32(scratch))
}

/// `IniReader_ParseInt` 0x221da0
pub fn ini_reader_parse_int(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    scratch: u32,
) -> i32 {
    ini_reader_skip_space(mem, this);
    ini_reader_read_token(mem, this);
    env.sscanf(mem, this.wrapping_add(0x0c), RO_FMT_INT, scratch);
    mem.r32(scratch) as i32
}

/// `IniReader_ReadString` 0x221ef8
pub fn ini_reader_read_string(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    key: u32,
    out_buf: u32,
) -> i32 {
    if env.stricmp(mem, this.wrapping_add(0x0c), key) != 0 {
        return 0;
    }
    if ini_reader_expect(mem, this, RO_EQUALS) != 0 {
        return 0;
    }
    let s = ini_reader_read_quoted(mem, this);
    if s == 0 {
        return 0;
    }
    env.strcpy(mem, out_buf, s);
    1
}

/// `IniReader_ReadFloat` 0x221f70
pub fn ini_reader_read_float(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    key: u32,
    out_ptr: u32,
    scratch: u32,
) -> i32 {
    if env.stricmp(mem, this.wrapping_add(0x0c), key) != 0 {
        return 0;
    }
    if ini_reader_expect(mem, this, RO_EQUALS) != 0 {
        return 0;
    }
    let v = ini_reader_parse_float(mem, env, this, scratch);
    mem.w32(out_ptr, v.to_bits());
    1
}

/// `IniReader_ReadInt` 0x221fd8
pub fn ini_reader_read_int(
    mem: &mut dyn SndMem,
    env: &mut dyn IniEnv,
    this: u32,
    key: u32,
    out_ptr: u32,
    scratch: u32,
) -> i32 {
    if env.stricmp(mem, this.wrapping_add(0x0c), key) != 0 {
        return 0;
    }
    if ini_reader_expect(mem, this, RO_EQUALS) != 0 {
        return 0;
    }
    let v = ini_reader_parse_int(mem, env, this, scratch);
    mem.w32(out_ptr, v as u32);
    1
}

/// `SpeechLib_ClearIdCounts` 0x2badc0
pub fn speechlib_clear_id_counts(mem: &mut dyn SndMem) {
    let base = 0x0034_94b0u32;
    for i in 0..8u32 {
        let entry = base.wrapping_add(i * 8);
        mem.w32(entry.wrapping_add(4), 0);
        mem.w16(entry, 0xffff);
    }
}

/// `SpeechLib_ClearSpareHooks` 0x2baeb8
pub fn speechlib_clear_spare_hooks(mem: &mut dyn SndMem) {
    mem.w32(0x0034_8df8, 0);
    mem.w32(0x0034_8e00, 0);
    mem.w32(0x0034_8dfc, 0);
}

/// `SpeechLib_ClearCallbacks` 0x2baed0
pub fn speechlib_clear_callbacks(mem: &mut dyn SndMem) {
    mem.w32(0x0034_8de0, 0);
    mem.w32(0x0034_8de8, 0);
    mem.w32(0x0034_8de4, 0);
}

/// `Shape_PaletteFormatIndex` 0x2c2040
pub fn shape_palette_format_index(fmt: i32) -> i32 {
    match fmt {
        0x0f | 0x10 => 0x20,
        0x20 => 0x21,
        _ => 0,
    }
}
