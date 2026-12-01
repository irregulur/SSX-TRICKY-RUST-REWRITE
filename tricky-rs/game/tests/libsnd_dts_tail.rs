//! Bit-for-bit R5900 runner tests for row `G10z8` (`libsnd_dts.rs`, 19 functions).
//!
//! Run with:
//! `TRICKY_ELF=... cargo test --manifest-path tricky-rs/game/Cargo.toml --release --test libsnd_dts_tail`

use std::collections::BTreeMap;

use r5900::{Mem, Runner};
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::libsnd_dts::*;

const FN_DTS_INSTALL_ENCODER: u32 = 0x002d_6ad0;
const FN_DMA_TO_SCRATCHPAD: u32 = 0x002d_6b08;
const FN_DMA_FROM_SCRATCHPAD: u32 = 0x002d_6b88;
const FN_SND_BITS_WRITE: u32 = 0x002d_6c08;
const FN_DTS_WRITE_FRAME_HEADER: u32 = 0x002d_6cc0;
const FN_DTS_ENCODE_LFE: u32 = 0x002d_7198;
const FN_DTS_ANALYZE_CHANNEL: u32 = 0x002d_7350;
const FN_DTS_QUANTIZE_QUAD: u32 = 0x002d_76d0;
const FN_DTS_PACK_SCALES_QUAD: u32 = 0x002d_7af0;
const FN_DTS_QUANTIZE_51: u32 = 0x002d_7f38;
const FN_DTS_PACK_SCALES_51: u32 = 0x002d_8828;
const FN_VU0_RESTORE_FLAGS: u32 = 0x002d_a8d8;
const FN_VU0_SAVE_REGS: u32 = 0x002d_a980;
const FN_VU0_RESTORE_REGS: u32 = 0x002d_aa20;
const FN_SND_SAVE_SCRATCHPAD: u32 = 0x002d_aae0;
const FN_SND_RESTORE_SCRATCHPAD: u32 = 0x002d_ab88;
const FN_SND_DMA_TO_SPR: u32 = 0x002d_e4c8;
const FN_SND_DMA_FROM_SPR: u32 = 0x002d_e548;

fn load_runner() -> Option<Runner> {
    Runner::from_env()
}

fn call_orig(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as u32
}

struct TestMem {
    bytes: BTreeMap<u32, u8>,
}

impl TestMem {
    fn from_runner(r: &mut Runner, ranges: &[(u32, usize)]) -> Self {
        let mut bytes = BTreeMap::new();
        for &(base, len) in ranges {
            let mut buf = vec![0u8; len];
            r.mem.read(base, &mut buf).unwrap();
            for (i, b) in buf.into_iter().enumerate() {
                bytes.insert(base + i as u32, b);
            }
        }
        Self { bytes }
    }

    fn write_both(m: &mut Self, r: &mut Runner, addr: u32, data: &[u8]) {
        r.mem.write(addr, data).unwrap();
        for (i, &b) in data.iter().enumerate() {
            m.bytes.insert(addr + i as u32, b);
        }
    }

    fn w32_both(m: &mut Self, r: &mut Runner, addr: u32, v: u32) {
        Self::write_both(m, r, addr, &v.to_le_bytes());
    }

    fn assert_eq_range(&self, r: &mut Runner, base: u32, len: usize, label: &str) {
        let mut orig = vec![0u8; len];
        r.mem.read(base, &mut orig).unwrap();
        let ours: Vec<u8> = (0..len).map(|i| self.r8(base + i as u32)).collect();
        if ours != orig {
            for i in 0..len {
                if ours[i] != orig[i] {
                    panic!(
                        "{label}: mismatch at {:#x} (+{:#x}): rust={:#04x} orig={:#04x}",
                        base + i as u32,
                        i,
                        ours[i],
                        orig[i]
                    );
                }
            }
        }
    }
}

impl SndMem for TestMem {
    fn r8(&self, addr: u32) -> u8 {
        self.bytes.get(&addr).copied().unwrap_or(0)
    }
    fn w8(&mut self, addr: u32, v: u8) {
        self.bytes.insert(addr, v);
        // Mirror r5900::Mem DMA CHCR STR auto-clear for ch8/ch9.
        if addr == 0x1000_d001 || addr == 0x1000_d401 {
            self.bytes.insert(addr, v & !1);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CallEntry {
    Int(u32, u32, u32, u32, u32),
    Float(u32, u32, u32, u32),
}

struct StubState {
    log: Vec<CallEntry>,
    scratch_cursor: u32,
}

impl StubState {
    fn new(scratch_base: u32) -> Self {
        Self { log: Vec::new(), scratch_cursor: scratch_base }
    }
}

fn stub_dsp_behavior_mem<M: SndMem>(mem: &mut M, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
    match addr {
        FN_DTS_DECIMATE_LFE => {
            // Deterministic mix of positive and negative LFE floats (exercises sign-extension bug in PackScales51!).
            let seed = mem.r16(a0) as i16 as f32;
            let vals: [f32; 8] = [
                -180.5 + seed * 0.25,
                95.25,
                -3.5,
                2.0,
                420.0,
                -310.75,
                0.5,
                -1.25,
            ];
            for (i, v) in vals.iter().enumerate() {
                mem.w32(a1 + (i as u32) * 4, v.to_bits());
            }
            let prev = mem.r32(a2);
            mem.w32(a2, prev.wrapping_add(a3 & 0xff));
        }
        FN_DTS_FIND_PEAKS => {
            // Populate 24 varied peaks spanning <4.0 and >=4.0 scale-table lookups.
            for band in 0..24u32 {
                let p: f32 = match band % 6 {
                    0 => 0.0,
                    1 => 15.5,
                    2 => 250.0,
                    3 => 4096.25,
                    4 => 35000.5,
                    _ => 180000.0,
                };
                mem.w32(a1 + band * 4, p.to_bits());
            }
        }
        FN_DTS_QUANTIZE10 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 37 + i * 53 + (fb & 0xff)) & 0x3ff) as u16;
                mem.w16(a1 + i * 2, v);
            }
        }
        FN_DTS_QUANTIZE8 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 29 + i * 19 + ((fb >> 8) & 0xff)) & 0xff) as u8;
                mem.w8(a1 + i, v);
            }
        }
        FN_DTS_QUANTIZE5 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 13 + i * 7 + ((fb >> 16) & 0x1f)) & 0x1f) as u8;
                mem.w8(a1 + i, v);
            }
        }
        _ => {}
    }
}

fn stub_dsp_behavior_r5900(mem: &mut Mem, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
    match addr {
        FN_DTS_DECIMATE_LFE => {
            let mut b = [0u8; 2];
            mem.read(a0, &mut b).unwrap();
            let seed = i16::from_le_bytes(b) as f32;
            let vals: [f32; 8] = [
                -180.5 + seed * 0.25,
                95.25,
                -3.5,
                2.0,
                420.0,
                -310.75,
                0.5,
                -1.25,
            ];
            for (i, v) in vals.iter().enumerate() {
                mem.write_u32(a1 + (i as u32) * 4, v.to_bits());
            }
            let prev = mem.read_u32(a2);
            mem.write_u32(a2, prev.wrapping_add(a3 & 0xff));
        }
        FN_DTS_FIND_PEAKS => {
            for band in 0..24u32 {
                let p: f32 = match band % 6 {
                    0 => 0.0,
                    1 => 15.5,
                    2 => 250.0,
                    3 => 4096.25,
                    4 => 35000.5,
                    _ => 180000.0,
                };
                mem.write_u32(a1 + band * 4, p.to_bits());
            }
        }
        FN_DTS_QUANTIZE10 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 37 + i * 53 + (fb & 0xff)) & 0x3ff) as u16;
                mem.write_u16(a1 + i * 2, v);
            }
        }
        FN_DTS_QUANTIZE8 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 29 + i * 19 + ((fb >> 8) & 0xff)) & 0xff) as u8;
                mem.write_u8(a1 + i, v);
            }
        }
        FN_DTS_QUANTIZE5 => {
            let tag = (a0 >> 6) & 0x1f;
            let fb = f12.to_bits();
            for i in 0..16u32 {
                let v = ((tag * 13 + i * 7 + ((fb >> 16) & 0x1f)) & 0x1f) as u8;
                mem.write_u8(a1 + i, v);
            }
        }
        _ => {}
    }
}

impl DtsCallbacks<TestMem> for StubState {
    fn call(&mut self, mem: &mut TestMem, addr: u32, a0: u32, a1: u32, a2: u32, a3: u32) {
        let rec_a1 = if addr == FN_DTS_DECIMATE_LFE { 0 } else { a1 };
        self.log.push(CallEntry::Int(addr, a0, rec_a1, a2, a3));
        stub_dsp_behavior_mem(mem, addr, a0, a1, a2, a3, 0.0);
    }
    fn call_f12(&mut self, mem: &mut TestMem, addr: u32, a0: u32, a1: u32, f12: f32) {
        self.log.push(CallEntry::Float(addr, a0, a1, f12.to_bits()));
        stub_dsp_behavior_mem(mem, addr, a0, a1, 0, 0, f12);
    }
    fn scratch(&mut self, bytes: u32) -> u32 {
        let p = self.scratch_cursor;
        self.scratch_cursor = (self.scratch_cursor + bytes + 15) & !15;
        p
    }
}

fn install_dsp_stubs(r: &mut Runner, log: std::rc::Rc<std::cell::RefCell<Vec<CallEntry>>>) {
    let int_fns: &[(u32, usize)] = &[
        (FN_DTS_COPY_BLOCKS, 3),
        (FN_DTS_PCM16_TO_FLOAT, 3),
        (FN_DTS_WINDOW224, 3),
        (FN_DTS_WINDOW352, 3),
        (FN_DTS_WINDOW480, 3),
        (FN_DTS_FB_PASS1, 1),
        (FN_DTS_FB_PASS2, 2),
        (FN_DTS_FB_PASS3, 2),
        (FN_DTS_FB_PASS4, 2),
        (FN_DTS_FB_PASS5, 2),
        (FN_DTS_FB_TWIDDLE1, 2),
        (FN_DTS_FB_TWIDDLE2, 3),
        (FN_DTS_FB_TWIDDLE3, 3),
        (FN_DTS_FB_TWIDDLE4, 3),
        (FN_DTS_FB_OUTPUT, 4),
        (FN_DTS_FIND_PEAKS, 2),
        (FN_DTS_DECIMATE_LFE, 4),
    ];
    for &(addr, nargs) in int_fns {
        let log = log.clone();
        r.stub(addr, move |cpu, mem| {
            let a0 = if nargs >= 1 { cpu.gpr(4) as u32 } else { 0 };
            let a1 = if nargs >= 2 { cpu.gpr(5) as u32 } else { 0 };
            let a2 = if nargs >= 3 { cpu.gpr(6) as u32 } else { 0 };
            let a3 = if nargs >= 4 { cpu.gpr(7) as u32 } else { 0 };
            let rec_a1 = if addr == FN_DTS_DECIMATE_LFE { 0 } else { a1 };
            log.borrow_mut().push(CallEntry::Int(addr, a0, rec_a1, a2, a3));
            stub_dsp_behavior_r5900(mem, addr, a0, a1, a2, a3, 0.0);
        });
    }
    for &addr in &[FN_DTS_QUANTIZE10, FN_DTS_QUANTIZE8, FN_DTS_QUANTIZE5] {
        let log = log.clone();
        r.stub(addr, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as u32;
            let f12 = cpu.f(12);
            log.borrow_mut().push(CallEntry::Float(addr, a0, a1, f12.to_bits()));
            stub_dsp_behavior_r5900(mem, addr, a0, a1, 0, 0, f12);
        });
    }
}

#[test]
fn dts_install_dma_and_scratchpad_match_orig() {
    let Some(mut r) = load_runner() else {
        return;
    };
    r.allow(FN_SND_DMA_TO_SPR);
    r.allow(FN_SND_DMA_FROM_SPR);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_DTS_ENCODER_VTABLE, 16),
            (G_SND_SPR_ADDR, 8),
            (G_SND_IOP, 0xc00),
            (0x1000_d000, 0x90),
            (0x1000_d400, 0x90),
        ],
    );

    // 1. Dts_InstallEncoder
    dts_install_encoder(&mut m);
    call_orig(&mut r, FN_DTS_INSTALL_ENCODER, &[]);
    m.assert_eq_range(&mut r, G_DTS_ENCODER_VTABLE, 12, "Dts_InstallEncoder");

    // 2. Dma_ToScratchpad & Dma_FromScratchpad (sync and async)
    for &flags in &[0u32, 0x1_0000] {
        dma_to_scratchpad(&mut m, 0x0050_1000, 0x0000_0200, 0x40, flags);
        call_orig(&mut r, FN_DMA_TO_SCRATCHPAD, &[0x0050_1000, 0x0000_0200, 0x40, flags]);
        m.assert_eq_range(&mut r, 0x1000_d400, 0x90, "Dma_ToScratchpad");

        dma_from_scratchpad(&mut m, 0x0000_0300, 0x0050_2000, 0x20, flags);
        call_orig(&mut r, FN_DMA_FROM_SCRATCHPAD, &[0x0000_0300, 0x0050_2000, 0x20, flags]);
        m.assert_eq_range(&mut r, 0x1000_d000, 0x90, "Dma_FromScratchpad");
    }

    // 3. SND_SaveScratchpad & SND_RestoreScratchpad
    TestMem::w32_both(&mut m, &mut r, G_SND_SPR_ADDR, 0x0000_0100);
    TestMem::w32_both(&mut m, &mut r, G_SND_IOP + 0xb58, 0x0060_0000);
    TestMem::write_both(&mut m, &mut r, G_SND_IOP + 0xace, &0x0240u16.to_le_bytes());
    TestMem::w32_both(&mut m, &mut r, 0x1000_d010, 0x1111_0010);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d080, 0x2222_0080);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d020, 0x0000_0033);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d410, 0x4444_0410);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d430, 0x5555_0430);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d480, 0x6666_0480);
    TestMem::w32_both(&mut m, &mut r, 0x1000_d420, 0x0000_0077);

    snd_save_scratchpad(&mut m);
    call_orig(&mut r, FN_SND_SAVE_SCRATCHPAD, &[]);
    m.assert_eq_range(&mut r, G_SND_IOP + 0xb38, 0x28, "SND_SaveScratchpad iop");
    m.assert_eq_range(&mut r, 0x1000_d000, 0x90, "SND_SaveScratchpad d0");

    // Corrupt DMAC regs and restore
    for &(reg, v) in &[
        (0x1000_d010, 0xaaaa_0001u32),
        (0x1000_d080, 0xaaaa_0002),
        (0x1000_d020, 0xaaaa_0003),
        (0x1000_d410, 0xaaaa_0004),
        (0x1000_d430, 0xaaaa_0005),
        (0x1000_d480, 0xaaaa_0006),
        (0x1000_d420, 0xaaaa_0007),
    ] {
        TestMem::w32_both(&mut m, &mut r, reg, v);
    }
    snd_restore_scratchpad(&mut m);
    call_orig(&mut r, FN_SND_RESTORE_SCRATCHPAD, &[]);
    m.assert_eq_range(&mut r, 0x1000_d000, 0x90, "SND_RestoreScratchpad d0");
    m.assert_eq_range(&mut r, 0x1000_d400, 0x90, "SND_RestoreScratchpad d4");
}

#[test]
fn dts_get_work_size_init_bits_and_header_match_orig() {
    let Some(mut r) = load_runner() else {
        return;
    };
    r.allow(FN_SND_BITS_WRITE);

    let ctx_buf = r.mem.alloc(0x2000);
    let out_buf = r.mem.alloc(0x1000);
    let sz_buf = r.mem.alloc(16);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_DTS_CTX, 16),
            (TBL_DTS_SCALE_BASE, 0x1700),
            (ctx_buf, 0x2000),
            (out_buf, 0x1000),
            (sz_buf, 16),
        ],
    );

    // Dts_GetWorkSize across all mode & opt branches
    for &mode in &[0, 1, 2, 3] {
        for &opt in &[-1, 0, 33, 34, 66, 67, 100, 101] {
            let r_rust = dts_get_work_size(&mut m, mode, opt, sz_buf, sz_buf + 4);
            let r_orig =
                call_orig(&mut r, FN_DTS_GET_WORK_SIZE, &[mode as u32, opt as u32, sz_buf, sz_buf + 4]) as i32;
            assert_eq!(r_rust, r_orig, "Dts_GetWorkSize({mode}, {opt})");
            m.assert_eq_range(&mut r, sz_buf, 8, &format!("Dts_GetWorkSize({mode},{opt})"));
        }
    }

    // Dts_Init across invalid & valid inputs (including unaligned ctx_mem!)
    for &(mode, opt, off) in &[
        (1, -1, 0u32),
        (1, 101, 0),
        (3, 50, 0),
        (1, 10, 3),
        (1, 50, 0),
        (2, 90, 5),
    ] {
        // Fill ctx_buf with non-zero pattern to verify zeroing!
        let fill = vec![0xa5u8; 0x1800];
        TestMem::write_both(&mut m, &mut r, ctx_buf, &fill);
        let r_rust = dts_init(&mut m, mode, opt, ctx_buf + off);
        let r_orig = call_orig(&mut r, FN_DTS_INIT, &[mode as u32, opt as u32, ctx_buf + off]) as i32;
        assert_eq!(r_rust, r_orig, "Dts_Init({mode},{opt},{off})");
        m.assert_eq_range(&mut r, G_DTS_CTX, 8, "Dts_Init G_DTS_CTX");
        m.assert_eq_range(&mut r, ctx_buf, 0x1800, &format!("Dts_Init ctx ({mode},{opt})"));
        m.assert_eq_range(&mut r, TBL_DTS_OUTPUT_SCALE, 24 * 4, &format!("Dts_Init tbl ({mode},{opt})"));
    }

    // SndBits_Write + Dts_WriteFrameHeader for both Quad (mode=1) and 5.1 (mode=2)
    for &mode in &[1i32, 2i32] {
        dts_init(&mut m, mode, 50, ctx_buf);
        call_orig(&mut r, FN_DTS_INIT, &[mode as u32, 50, ctx_buf]);
        let ctx = m.r32(G_DTS_CTX);
        TestMem::w32_both(&mut m, &mut r, ctx + 8, out_buf);
        TestMem::write_both(&mut m, &mut r, out_buf, &vec![0x5au8; 0x800]);

        // Direct SndBits_Write sequence (0-bit no-op, 3-bit, 13-bit, 32-bit, 5-bit)
        for &(val, nbits) in &[
            (0xdead_beefu32, 0i32),
            (0x5, 3),
            (0x1abc, 13),
            (0x89ab_cdef, 32),
            (0x17, 5),
        ] {
            snd_bits_write(&mut m, val, nbits);
            call_orig(&mut r, FN_SND_BITS_WRITE, &[val, nbits as u32]);
        }
        m.assert_eq_range(&mut r, ctx, 12, "SndBits_Write ctx");
        m.assert_eq_range(&mut r, out_buf, 32, "SndBits_Write out");

        // Full Dts_WriteFrameHeader
        TestMem::write_both(&mut m, &mut r, out_buf, &vec![0x33u8; 0x800]);
        dts_write_frame_header(&mut m);
        call_orig(&mut r, FN_DTS_WRITE_FRAME_HEADER, &[]);
        m.assert_eq_range(&mut r, ctx, 12, &format!("Dts_WriteFrameHeader({mode}) ctx"));
        m.assert_eq_range(&mut r, out_buf, 0x800, &format!("Dts_WriteFrameHeader({mode}) out"));
    }
}

#[test]
fn dts_encode_frame_pipeline_matches_orig() {
    let Some(mut r) = load_runner() else {
        return;
    };
    for &f in &[
        FN_DMA_TO_SCRATCHPAD,
        FN_DMA_FROM_SCRATCHPAD,
        FN_SND_BITS_WRITE,
        FN_DTS_WRITE_FRAME_HEADER,
        FN_DTS_ENCODE_LFE,
        FN_DTS_ANALYZE_CHANNEL,
        FN_DTS_QUANTIZE_QUAD,
        FN_DTS_PACK_SCALES_QUAD,
        FN_DTS_QUANTIZE_51,
        FN_DTS_PACK_SCALES_51,
        FN_DTS_INIT,
    ] {
        r.allow(f);
    }

    let orig_log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    install_dsp_stubs(&mut r, orig_log.clone());

    let ctx_buf = r.mem.alloc(0x2000);
    let out_buf = r.mem.alloc(0x1000);
    let work_ram = r.mem.alloc(0x2000);
    let ch_ptrs = r.mem.alloc(0x40);
    let pcm_buf = r.mem.alloc(0x1000);
    let lfe_out = r.mem.alloc(0x40);
    let scratch_area = r.mem.alloc(0x400);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_DTS_CTX, 16),
            (TBL_DTS_SCALE_BASE, 0x1700),
            (ctx_buf, 0x2000),
            (out_buf, 0x1000),
            (work_ram, 0x2000),
            (ch_ptrs, 0x40),
            (pcm_buf, 0x1000),
            (lfe_out, 0x40),
            (scratch_area, 0x400),
            (0x1000_d000, 0x90),
            (0x1000_d400, 0x90),
            (0x7000_0000, 0x2000),
        ],
    );

    // Fill 6 channel pointers (16-byte aligned) and seed PCM
    for ch in 0..6u32 {
        let p = pcm_buf + ch * 0x200;
        TestMem::w32_both(&mut m, &mut r, ch_ptrs + ch * 4, p);
        let sample = ((ch as i16) * 123 - 200).to_le_bytes();
        TestMem::write_both(&mut m, &mut r, p, &sample);
    }

    // 1. Direct Dts_EncodeLfe check
    dts_init(&mut m, 2, 50, ctx_buf);
    call_orig(&mut r, FN_DTS_INIT, &[2, 50, ctx_buf]);
    let mut cb = StubState::new(scratch_area);
    orig_log.borrow_mut().clear();
    dts_encode_lfe(&mut m, &mut cb, pcm_buf, lfe_out, lfe_out + 8);
    call_orig(&mut r, FN_DTS_ENCODE_LFE, &[pcm_buf, lfe_out, lfe_out + 8]);
    assert_eq!(cb.log, *orig_log.borrow(), "Dts_EncodeLfe calls");
    m.assert_eq_range(&mut r, lfe_out, 16, "Dts_EncodeLfe out");

    // 2. Full Dts_EncodeFrame across Quad & 5.1, RAM & Scratchpad work, all 3 window opts, plus cached header & errors!
    let cases: &[(i32, i32, u32)] = &[
        (1, 10, work_ram),        // Quad, win=0xe0, RAM
        (1, 50, 0x7000_0003),     // Quad, win=0x160, Scratchpad (unaligned)
        (2, 90, work_ram + 7),    // 5.1, win=0x1e0, RAM (unaligned)
        (2, 10, 0x7000_0000),     // 5.1, win=0xe0, Scratchpad
        (2, 50, 0x7000_0000),     // 5.1, win=0x160, Scratchpad
        (2, 90, 0x7000_0000),     // 5.1, win=0x1e0, Scratchpad
    ];

    for &(mode, opt, work_addr) in cases {
        let label = format!("Dts_EncodeFrame(mode={mode},opt={opt},work={work_addr:#x})");
        TestMem::write_both(&mut m, &mut r, out_buf, &vec![0x77u8; 0x800]);
        dts_init(&mut m, mode, opt, ctx_buf);
        call_orig(&mut r, FN_DTS_INIT, &[mode as u32, opt as u32, ctx_buf]);

        // First frame (writes header + analyzes + quantizes + packs scales/LFE)
        cb = StubState::new(scratch_area);
        orig_log.borrow_mut().clear();
        let ret_rust = dts_encode_frame(&mut m, &mut cb, ch_ptrs, out_buf, work_addr);
        let ret_orig = call_orig(&mut r, FN_DTS_ENCODE_FRAME, &[ch_ptrs, out_buf, work_addr]) as i32;
        assert_eq!(ret_rust, ret_orig, "{label} ret");
        assert_eq!(cb.log, *orig_log.borrow(), "{label} calls");
        m.assert_eq_range(&mut r, G_DTS_CTX, 8, &format!("{label} globals"));
        m.assert_eq_range(&mut r, out_buf, 0x800, &format!("{label} out_buf"));
        m.assert_eq_range(&mut r, 0x1000_d000, 0x90, &format!("{label} d0"));
        m.assert_eq_range(&mut r, 0x1000_d400, 0x90, &format!("{label} d4"));

        // Second frame with same out_buf (skips header rewrite!)
        cb = StubState::new(scratch_area);
        orig_log.borrow_mut().clear();
        let ret_rust2 = dts_encode_frame(&mut m, &mut cb, ch_ptrs, out_buf, work_addr);
        let ret_orig2 = call_orig(&mut r, FN_DTS_ENCODE_FRAME, &[ch_ptrs, out_buf, work_addr]) as i32;
        assert_eq!(ret_rust2, ret_orig2, "{label} frame2 ret");
        assert_eq!(cb.log, *orig_log.borrow(), "{label} frame2 calls");
        m.assert_eq_range(&mut r, out_buf, 0x800, &format!("{label} frame2 out_buf"));
    }

    // Error paths: odd out_buf -> -3, unaligned channel pcm_ptr -> -3
    assert_eq!(
        dts_encode_frame(&mut m, &mut cb, ch_ptrs, out_buf + 1, work_ram),
        call_orig(&mut r, FN_DTS_ENCODE_FRAME, &[ch_ptrs, out_buf + 1, work_ram]) as i32
    );
    TestMem::w32_both(&mut m, &mut r, ch_ptrs + 4, pcm_buf + 0x204);
    assert_eq!(
        dts_encode_frame(&mut m, &mut cb, ch_ptrs, out_buf, work_ram),
        call_orig(&mut r, FN_DTS_ENCODE_FRAME, &[ch_ptrs, out_buf, work_ram]) as i32
    );
}

#[test]
fn vu0_save_restore_regs_and_flags_match_orig() {
    let Some(mut r) = load_runner() else {
        return;
    };
    r.allow(FN_VU0_RESTORE_FLAGS);

    let save_buf = r.mem.alloc(0x240);
    let mut m = TestMem::from_runner(&mut r, &[(save_buf, 0x240)]);

    // 1. Vu0_RestoreFlags across every lane flag combination (O, U|Z, Z, S, normal)
    for &flags in &[
        0x0000u32,
        0x8000, // O_x
        0x0404, // U_y | Z_y
        0x0022, // S_z | Z_z
        0x0010, // S_w
        0x8421, // mixed across all 4 lanes
        0x8c9f, // O/U/S/Z stress
        0x0888, // U_x | S_x | Z_x
    ] {
        let mut vu = Vu0State::default();
        r.cpu.mac = 0;
        r.cpu.status = 0;
        vu0_restore_flags(&mut vu, flags);
        call_orig(&mut r, FN_VU0_RESTORE_FLAGS, &[flags]);
        assert_eq!(
            vu.vf[1].map(f32::to_bits),
            r.cpu.vf[1].map(f32::to_bits),
            "Vu0_RestoreFlags({flags:#06x}) vf1"
        );
        assert_eq!(
            vu.vf[2].map(f32::to_bits),
            r.cpu.vf[2].map(f32::to_bits),
            "Vu0_RestoreFlags({flags:#06x}) vf2"
        );
        assert_eq!(vu.mac, r.cpu.mac, "Vu0_RestoreFlags({flags:#06x}) mac");
        assert_eq!(vu.status, r.cpu.status, "Vu0_RestoreFlags({flags:#06x}) status");
    }

    // 2. Vu0_SaveRegs -> corrupt -> Vu0_RestoreRegs
    let mut vu = Vu0State::default();
    for reg in 1..32usize {
        for lane in 0..4usize {
            let v = ((reg as f32) * 1.25 - 10.0) * if (reg + lane) % 2 == 0 { 1.0 } else { -1.0 };
            vu.vf[reg][lane] = v;
            r.cpu.vf[reg][lane] = v;
        }
    }
    let acc = [1.5f32, -2.25, 0.0, 42.0];
    vu.acc = acc;
    r.cpu.acc = acc;
    vu.mac = 0x8421;
    r.cpu.mac = 0x8421;
    vu.status = 0x0555;
    r.cpu.status = 0x0555;

    vu0_save_regs(&mut m, &mut vu, save_buf);
    call_orig(&mut r, FN_VU0_SAVE_REGS, &[save_buf]);
    m.assert_eq_range(&mut r, save_buf, 0x208, "Vu0_SaveRegs buf");
    assert_eq!(vu.vf[1].map(f32::to_bits), r.cpu.vf[1].map(f32::to_bits), "Vu0_SaveRegs vf1");
    assert_eq!(vu.mac, r.cpu.mac, "Vu0_SaveRegs mac");
    assert_eq!(vu.status, r.cpu.status, "Vu0_SaveRegs status");

    // Scramble all VU0 registers before restoring
    for reg in 1..32usize {
        vu.vf[reg] = [99.0, -88.0, 77.0, -66.0];
        r.cpu.vf[reg] = [99.0, -88.0, 77.0, -66.0];
    }
    vu.acc = [-1.0; 4];
    r.cpu.acc = [-1.0; 4];
    vu.mac = 0;
    r.cpu.mac = 0;
    vu.status = 0xfff;
    r.cpu.status = 0xfff;

    vu0_restore_regs(&m, &mut vu, save_buf);
    call_orig(&mut r, FN_VU0_RESTORE_REGS, &[save_buf]);
    for reg in 0..32usize {
        assert_eq!(
            vu.vf[reg].map(f32::to_bits),
            r.cpu.vf[reg].map(f32::to_bits),
            "Vu0_RestoreRegs vf{reg}"
        );
    }
    assert_eq!(vu.acc.map(f32::to_bits), r.cpu.acc.map(f32::to_bits), "Vu0_RestoreRegs acc");
    assert_eq!(vu.mac, r.cpu.mac, "Vu0_RestoreRegs mac");
    assert_eq!(vu.status, r.cpu.status, "Vu0_RestoreRegs status");
}
