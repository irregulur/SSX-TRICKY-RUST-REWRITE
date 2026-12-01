//! Bit-for-bit R5900 runner tests for row `G10z9` (`libsnd_dts_dsp.rs`, final 20 functions in `SLUS_203.26`!).
//!
//! Covers all 20 VU0-macro DSP kernels individually AND full end-to-end `Dts_EncodeFrame`
//! with ZERO stubs across Quad & 5.1 and all 3 window lengths!
//!
//! Run with:
//! `TRICKY_ELF=... cargo test --manifest-path tricky-rs/game/Cargo.toml --release --test libsnd_dts_dsp_tail`

use std::collections::BTreeMap;

use r5900::Runner;
use tricky_game::libsnd_dsp::SndMem;
use tricky_game::libsnd_dts::*;
use tricky_game::libsnd_dts_dsp::*;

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
        if addr == 0x1000_d001 || addr == 0x1000_d401 {
            self.bytes.insert(addr, v & !1);
        }
    }
}

fn call_orig(r: &mut Runner, addr: u32, args: &[u32]) -> u32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a as i32 as i64 as u64);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as u32
}

fn call_orig_f12(r: &mut Runner, addr: u32, a0: u32, a1: u32, f12: f32) {
    r.cpu.set_gpr(4, a0 as i32 as i64 as u64);
    r.cpu.set_gpr(5, a1 as i32 as i64 as u64);
    r.cpu.set_f(12, f12);
    r.call(addr).unwrap();
}

#[test]
fn dts_dsp_all_20_kernels_match_orig_bit_for_bit() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };

    let src_buf = r.mem.alloc(0x1400);
    let dst_buf = r.mem.alloc(0x1400);
    let aux_buf = r.mem.alloc(0x1400);
    let state_buf = r.mem.alloc(0x100);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (TBL_DTS_SCALE_BASE, 0x1700),
            (src_buf, 0x1400),
            (dst_buf, 0x1400),
            (aux_buf, 0x1400),
            (state_buf, 0x100),
        ],
    );

    // 1. Dts_CopyBlocks (count = 0xe0 = 224 floats -> 7 blocks of 0x80 bytes)
    let pattern: Vec<u8> = (0..0x400u32).map(|i| ((i * 73 + 19) & 0xff) as u8).collect();
    TestMem::write_both(&mut m, &mut r, src_buf, &pattern);
    dts_copy_blocks(&mut m, src_buf, dst_buf, 0xe0);
    call_orig(&mut r, FN_DTS_COPY_BLOCKS, &[src_buf, dst_buf, 0xe0]);
    m.assert_eq_range(&mut r, dst_buf, 0x380, "Dts_CopyBlocks");

    // 2. Dts_Pcm16ToFloat (count = 0x80 = 128 i16 samples including min/max/zero/negative)
    let mut pcm_bytes = Vec::with_capacity(0x100);
    for i in 0..128i32 {
        let s: i16 = match i {
            0 => i16::MIN,
            1 => i16::MAX,
            2 => 0,
            3 => -1,
            _ => (((i * 2513 - 16000) % 32767) as i16),
        };
        pcm_bytes.extend_from_slice(&s.to_le_bytes());
    }
    TestMem::write_both(&mut m, &mut r, src_buf, &pcm_bytes);
    dts_pcm16_to_float(&mut m, src_buf, dst_buf, 0x80);
    call_orig(&mut r, FN_DTS_PCM16_TO_FLOAT, &[src_buf, dst_buf, 0x80]);
    m.assert_eq_range(&mut r, dst_buf, 0x200, "Dts_Pcm16ToFloat");

    // Seed 0x980 bytes of varied floats in src_buf for Window224/352/480
    let mut fbytes = Vec::with_capacity(0xa00);
    for i in 0..(0xa00 / 4) {
        let v = (((i as i32 * 37) % 1000) as f32 - 500.0) * 17.25;
        fbytes.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    TestMem::write_both(&mut m, &mut r, src_buf, &fbytes);

    // 3-5. Dts_Window224, Dts_Window352, Dts_Window480 (using real SLUS_203.26 window tables!)
    dts_window224(&mut m, src_buf, TBL_DTS_WIN224, dst_buf);
    call_orig(&mut r, FN_DTS_WINDOW224, &[src_buf, TBL_DTS_WIN224, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x400, "Dts_Window224");

    dts_window352(&mut m, src_buf, TBL_DTS_WIN352, dst_buf);
    call_orig(&mut r, FN_DTS_WINDOW352, &[src_buf, TBL_DTS_WIN352, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x400, "Dts_Window352");

    dts_window480(&mut m, src_buf, TBL_DTS_WIN480, dst_buf);
    call_orig(&mut r, FN_DTS_WINDOW480, &[src_buf, TBL_DTS_WIN480, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x400, "Dts_Window480");

    // 6-15. Full 10-stage filterbank chain: FbPass1..5 -> FbTwiddle1..4 -> FbOutput!
    dts_fb_pass1(&mut m, dst_buf);
    call_orig(&mut r, FN_DTS_FB_PASS1, &[dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x400, "Dts_FbPass1");

    dts_fb_pass2(&mut m, dst_buf, aux_buf);
    call_orig(&mut r, FN_DTS_FB_PASS2, &[dst_buf, aux_buf]);
    m.assert_eq_range(&mut r, aux_buf, 0x200, "Dts_FbPass2");

    dts_fb_pass3(&mut m, aux_buf, dst_buf);
    call_orig(&mut r, FN_DTS_FB_PASS3, &[aux_buf, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x200, "Dts_FbPass3");

    dts_fb_pass4(&mut m, dst_buf, aux_buf);
    call_orig(&mut r, FN_DTS_FB_PASS4, &[dst_buf, aux_buf]);
    m.assert_eq_range(&mut r, aux_buf, 0x200, "Dts_FbPass4");

    dts_fb_pass5(&mut m, aux_buf, dst_buf);
    call_orig(&mut r, FN_DTS_FB_PASS5, &[aux_buf, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x200, "Dts_FbPass5");

    dts_fb_twiddle1(&mut m, dst_buf, TBL_DTS_TWIDDLE_1);
    call_orig(&mut r, FN_DTS_FB_TWIDDLE1, &[dst_buf, TBL_DTS_TWIDDLE_1]);
    m.assert_eq_range(&mut r, dst_buf, 0x200, "Dts_FbTwiddle1");

    dts_fb_twiddle2(&mut m, dst_buf, TBL_DTS_TWIDDLE_2, aux_buf);
    call_orig(&mut r, FN_DTS_FB_TWIDDLE2, &[dst_buf, TBL_DTS_TWIDDLE_2, aux_buf]);
    m.assert_eq_range(&mut r, aux_buf, 0x200, "Dts_FbTwiddle2");

    dts_fb_twiddle3(&mut m, aux_buf, TBL_DTS_TWIDDLE_3, dst_buf);
    call_orig(&mut r, FN_DTS_FB_TWIDDLE3, &[aux_buf, TBL_DTS_TWIDDLE_3, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 0x200, "Dts_FbTwiddle3");

    dts_fb_twiddle4(&mut m, dst_buf, TBL_DTS_TWIDDLE_4, aux_buf);
    call_orig(&mut r, FN_DTS_FB_TWIDDLE4, &[dst_buf, TBL_DTS_TWIDDLE_4, aux_buf]);
    m.assert_eq_range(&mut r, aux_buf, 0x200, "Dts_FbTwiddle4");

    // Populate TBL_DTS_OUTPUT_SCALE with non-zero scales (from TBL_DTS_SCALE_BASE)
    for band in 0..24u32 {
        let v = m.r32(TBL_DTS_SCALE_BASE + band * 4);
        TestMem::w32_both(&mut m, &mut r, TBL_DTS_OUTPUT_SCALE + band * 4, v);
    }
    dts_fb_output(&mut m, aux_buf, TBL_DTS_OUTPUT_SCALE, src_buf, 0x40);
    call_orig(&mut r, FN_DTS_FB_OUTPUT, &[aux_buf, TBL_DTS_OUTPUT_SCALE, src_buf, 0x40]);
    m.assert_eq_range(&mut r, src_buf, 24 * 0x40, "Dts_FbOutput");

    // 16. Dts_FindPeaks (24 bands × 16 floats -> 24 peaks)
    dts_find_peaks(&mut m, src_buf, dst_buf);
    call_orig(&mut r, FN_DTS_FIND_PEAKS, &[src_buf, dst_buf]);
    m.assert_eq_range(&mut r, dst_buf, 24 * 4, "Dts_FindPeaks");

    // 17-19. Dts_Quantize10Bit, Dts_Quantize8Bit, Dts_Quantize5Bit
    let q_in: [f32; 16] = [
        -511.9, -127.5, -15.4, -0.9, -0.0, 0.0, 0.4, 1.5,
        15.9, 127.2, 511.4, -300.0, 250.7, -8.3, 42.1, -1.0,
    ];
    for (i, v) in q_in.iter().enumerate() {
        TestMem::w32_both(&mut m, &mut r, src_buf + (i as u32) * 4, v.to_bits());
    }
    dts_quantize10_bit(&mut m, src_buf, dst_buf, 0.75);
    call_orig_f12(&mut r, FN_DTS_QUANTIZE10, src_buf, dst_buf, 0.75);
    m.assert_eq_range(&mut r, dst_buf, 32, "Dts_Quantize10Bit");

    dts_quantize8_bit(&mut m, src_buf, dst_buf, 0.5);
    call_orig_f12(&mut r, FN_DTS_QUANTIZE8, src_buf, dst_buf, 0.5);
    m.assert_eq_range(&mut r, dst_buf, 16, "Dts_Quantize8Bit");

    dts_quantize5_bit(&mut m, src_buf, dst_buf, 0.25);
    call_orig_f12(&mut r, FN_DTS_QUANTIZE5, src_buf, dst_buf, 0.25);
    m.assert_eq_range(&mut r, dst_buf, 16, "Dts_Quantize5Bit");

    // 20. Dts_DecimateLfe (512 i16 samples -> 8 decimated f32s + 6 updated biquad states)
    let mut lfe_pcm = Vec::with_capacity(512 * 2);
    for i in 0..512i32 {
        let s = (((i as f64) * 0.05).sin() * 20000.0) as i16;
        lfe_pcm.extend_from_slice(&s.to_le_bytes());
    }
    TestMem::write_both(&mut m, &mut r, src_buf, &lfe_pcm);
    for i in 0..6u32 {
        TestMem::w32_both(&mut m, &mut r, state_buf + i * 4, ((i as f32) * 3.5 - 5.0).to_bits());
    }
    dts_decimate_lfe(&mut m, src_buf, dst_buf, state_buf, TBL_DTS_LFE_COEFFS);
    call_orig(&mut r, FN_DTS_DECIMATE_LFE, &[src_buf, dst_buf, state_buf, TBL_DTS_LFE_COEFFS]);
    m.assert_eq_range(&mut r, dst_buf, 32, "Dts_DecimateLfe out");
    m.assert_eq_range(&mut r, state_buf, 24, "Dts_DecimateLfe state");
}

#[test]
fn dts_full_end_to_end_encode_frame_zero_stubs_matches_orig() {
    let Some(mut r) = Runner::from_env() else {
        return;
    };

    // Allow ALL 34 functions of the complete DTS encoder pipeline (ZERO stubs!)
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
        FN_DTS_COPY_BLOCKS,
        FN_DTS_PCM16_TO_FLOAT,
        FN_DTS_WINDOW224,
        FN_DTS_WINDOW352,
        FN_DTS_WINDOW480,
        FN_DTS_FB_PASS1,
        FN_DTS_FB_PASS2,
        FN_DTS_FB_PASS3,
        FN_DTS_FB_PASS4,
        FN_DTS_FB_PASS5,
        FN_DTS_FB_TWIDDLE1,
        FN_DTS_FB_TWIDDLE2,
        FN_DTS_FB_TWIDDLE3,
        FN_DTS_FB_TWIDDLE4,
        FN_DTS_FB_OUTPUT,
        FN_DTS_FIND_PEAKS,
        FN_DTS_QUANTIZE10,
        FN_DTS_QUANTIZE8,
        FN_DTS_QUANTIZE5,
        FN_DTS_DECIMATE_LFE,
    ] {
        r.allow(f);
    }

    let ctx_buf = r.mem.alloc(0x2800);
    let work_ram = r.mem.alloc(0x2800);
    let out_buf = r.mem.alloc(0x1000);
    let ch_ptrs = r.mem.alloc(0x40);
    let pcm_buf = r.mem.alloc(6 * 0x400);
    let scratch_area = r.mem.alloc(0x400);

    let mut m = TestMem::from_runner(
        &mut r,
        &[
            (G_DTS_CTX, 16),
            (TBL_DTS_SCALE_BASE, 0x1700),
            (ctx_buf, 0x2800),
            (work_ram, 0x2800),
            (out_buf, 0x1000),
            (ch_ptrs, 0x40),
            (pcm_buf, 6 * 0x400),
            (scratch_area, 0x400),
        ],
    );

    // Synthesize 6 realistic 512-sample PCM16 channels (different frequencies + LFE low-freq)
    for ch in 0..6u32 {
        let p = pcm_buf + ch * 0x400;
        TestMem::w32_both(&mut m, &mut r, ch_ptrs + ch * 4, p);
        let mut bytes = Vec::with_capacity(0x400);
        let freq = if ch == 5 { 0.03 } else { 0.07 * (ch + 1) as f64 };
        for i in 0..512usize {
            let s = (((i as f64) * freq).sin() * 14000.0 + ((i as f64) * freq * 2.3).cos() * 6000.0) as i16;
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        TestMem::write_both(&mut m, &mut r, p, &bytes);
    }

    // Test Quad (mode=1) and 5.1 (mode=2) across all 3 window sizes (opt=10, 50, 90), 2 consecutive frames each!
    for &(mode, opt) in &[(1, 10), (1, 50), (1, 90), (2, 10), (2, 50), (2, 90)] {
        TestMem::write_both(&mut m, &mut r, out_buf, &vec![0u8; 0x800]);
        dts_init(&mut m, mode, opt, ctx_buf);
        call_orig(&mut r, FN_DTS_INIT, &[mode as u32, opt as u32, ctx_buf]);

        for frame in 0..2 {
            let label = format!("E2E DTS(mode={mode},opt={opt},frame={frame})");
            let mut dsp = RealDtsDsp::new(scratch_area);
            let r_rust = dts_encode_frame(&mut m, &mut dsp, ch_ptrs, out_buf, work_ram);
            let r_orig = call_orig(&mut r, FN_DTS_ENCODE_FRAME, &[ch_ptrs, out_buf, work_ram]) as i32;
            assert_eq!(r_rust, r_orig, "{label} ret");
            assert_eq!(r_rust, 0, "{label} ok");
            m.assert_eq_range(&mut r, out_buf, 0x800, &format!("{label} bitstream"));
        }
    }
}
