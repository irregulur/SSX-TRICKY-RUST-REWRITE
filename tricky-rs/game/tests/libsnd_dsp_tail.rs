//! Runner checks for row G10w: 21 `lib-snd` software DSP, FX, resampler, and math functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_dsp::{
    self, FxCall, SndMem, FN_LOWPASS_PROCESS, FN_RESAMPLE_INTERP, FN_SND_MEM_COPY,
};

struct FlatMem {
    base: u32,
    bytes: Vec<u8>,
}

impl FlatMem {
    fn new(base: u32, size: usize) -> Self {
        Self { base, bytes: vec![0; size] }
    }
    fn idx(&self, addr: u32) -> usize {
        addr.wrapping_sub(self.base) as usize
    }
}

impl SndMem for FlatMem {
    fn r8(&self, addr: u32) -> u8 {
        self.bytes[self.idx(addr)]
    }
    fn w8(&mut self, addr: u32, val: u8) {
        let i = self.idx(addr);
        self.bytes[i] = val;
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    fn i32(&mut self) -> i32 {
        self.next() as i32
    }
    fn i16(&mut self) -> i16 {
        self.next() as i16
    }
    fn f32_range(&mut self, lo: f32, hi: f32) -> f32 {
        let t = (self.next() as f32) / (u32::MAX as f32);
        lo + t * (hi - lo)
    }
}

const BASE: u32 = 0x0100_0000;
const SIZE: usize = 0x10000;

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2e3ce8, // SndFx_Fir_Process
        0x2e3e40, // SndMath_Sin
        0x2e3f10, // SndMath_Cos
        0x2e3fe0, // SndFx_Fir_Design
        0x2e45a0, // SndFx_Resample_Interp
        0x2f5f88, // __muldf3
        0x2f6758, // __truncdfsf2
        0x2f7aa8, // __extendsfdf2
    ] {
        r.allow(a);
    }
    Some(r)
}

fn call_r(r: &mut Runner, addr: u32, args: &[u64]) -> i32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as i32
}

fn setup(r: &mut Runner, fill: u8) -> FlatMem {
    let mut m = FlatMem::new(BASE, SIZE);
    m.bytes.fill(fill);
    r.mem.write(BASE, &m.bytes).unwrap();
    m
}

fn sync_both(r: &mut Runner, m: &mut FlatMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn assert_mem_eq(r: &mut Runner, m: &FlatMem, addr: u32, len: usize, label: &str) {
    let mut got = vec![0u8; len];
    r.mem.read(addr, &mut got).unwrap();
    let idx = m.idx(addr);
    assert_eq!(&got[..], &m.bytes[idx..idx + len], "memory mismatch: {label}");
}

#[test]
fn snd_math_and_init_helpers() {
    let Some(mut r) = make_runner() else { return };
    let mut rng = Rng(0x2e3a_4801);

    // SndMath_ISqrt 0x2e4bd8
    let isqrt_cases: Vec<i32> = (-20..=200)
        .chain([255, 256, 257, 1023, 1024, 1025, 65535, 65536, 1_000_000, 12_345_678])
        .collect();
    for n in isqrt_cases {
        let orig = call_r(&mut r, 0x2e4bd8, &[n as i64 as u64]);
        let port = libsnd_dsp::snd_isqrt(n);
        assert_eq!(port, orig, "SndMath_ISqrt({n})");
    }

    // SndMath_Sin 0x2e3e40 & SndMath_Cos 0x2e3f10
    for i in 0..2000 {
        let x = match i {
            0 => 0.0,
            1 => -0.0,
            2 => f32::from_bits(0x4049_0fdb),
            3 => f32::from_bits(0x40c9_0fdb),
            4 => 10.5,
            5 => 25.132742,
            6 => -3.1415927,
            _ => rng.f32_range(-8.0, 40.0),
        };
        r.cpu.fpr[12] = x.to_bits();
        call_r(&mut r, 0x2e3e40, &[]);
        let orig_sin = r.cpu.fpr[0];
        let port_sin = libsnd_dsp::snd_sin(x).to_bits();
        assert_eq!(port_sin, orig_sin, "SndMath_Sin({x:?})");

        r.cpu.fpr[12] = x.to_bits();
        call_r(&mut r, 0x2e3f10, &[]);
        let orig_cos = r.cpu.fpr[0];
        let port_cos = libsnd_dsp::snd_cos(x).to_bits();
        assert_eq!(port_cos, orig_cos, "SndMath_Cos({x:?})");
    }

    // Init & parameter helpers
    let node = BASE + 0x100;
    let mut m = setup(&mut r, 0xaa);
    call_r(&mut r, 0x2e3a48, &[node as u64]);
    libsnd_dsp::pcm_out_init(&mut m, node);
    assert_mem_eq(&mut r, &m, node, 0x40, "SndFx_PcmOut_Init");

    let mut m = setup(&mut r, 0xbb);
    call_r(&mut r, 0x2e3cc0, &[node as u64]);
    libsnd_dsp::lowpass_init(&mut m, node);
    assert_mem_eq(&mut r, &m, node, 0x40, "SndFx_Lowpass_Init");

    for coef in [0.0f32, 0.001, 0.25, 0.5, 0.9999, 1.0, -0.5, 1.5, 100000.0, -100000.0] {
        r.cpu.fpr[12] = coef.to_bits();
        call_r(&mut r, 0x2e3c90, &[node as u64]);
        libsnd_dsp::lowpass_set_coef(&mut m, node, coef);
        assert_mem_eq(&mut r, &m, node, 0x40, &format!("SndFx_Lowpass_SetCoef({coef})"));
    }

    let mut m = setup(&mut r, 0xcc);
    call_r(&mut r, 0x2e3e08, &[node as u64]);
    libsnd_dsp::fir_init(&mut m, node);
    assert_mem_eq(&mut r, &m, node, 0x60, "SndFx_Fir_Init");

    let mut m = setup(&mut r, 0xdd);
    call_r(&mut r, 0x2e4500, &[node as u64]);
    libsnd_dsp::distort_init(&mut m, node);
    assert_mem_eq(&mut r, &m, node, 0x40, "SndFx_Distort_Init");

    for level in [0, 1, 100, 4096, 16384, 30000, 32767, -100] {
        call_r(&mut r, 0x2e4480, &[node as u64, level as i64 as u64]);
        libsnd_dsp::distort_set_level(&mut m, node, level);
        assert_mem_eq(&mut r, &m, node, 0x50, &format!("SndFx_Distort_SetLevel({level})"));
    }

    let mut m = setup(&mut r, 0xee);
    for step in [0u32, 1, 0x8000, 0x1_0000, 0x1_8000, 0x3_ffff, 0x4000_1234] {
        call_r(&mut r, 0x2e46c8, &[node as u64, step as u64]);
        libsnd_dsp::resample_set_step(&mut m, node, step);
        assert_mem_eq(&mut r, &m, node, 0x40, &format!("SndFx_Resample_SetStep({step:#x})"));
    }

    for q in [-1, 0, 1, 2, 5] {
        let mut m = setup(&mut r, 0x77);
        call_r(&mut r, 0x2e4a78, &[node as u64, 99, q as i64 as u64]);
        libsnd_dsp::resample_init(&mut m, node, 99, q);
        assert_mem_eq(&mut r, &m, node, 0x40, &format!("SndFx_Resample_Init(q={q})"));
    }
}

#[test]
fn snd_mix_clamp_to_pcm16() {
    let Some(mut r) = make_runner() else { return };
    let mut rng = Rng(0x2e3b_2c02);
    let src = BASE + 0x1000;
    let dst = BASE + 0x3000;

    for case in 0..100 {
        let mut m = setup(&mut r, 0x55);
        let count = match case {
            0 => 0,
            1 => 1,
            2 => 16,
            3 => 17,
            4 => 32,
            5 => 64,
            6 => -5,
            _ => (rng.next() % 129) as i32,
        };
        let n_words = ((count.max(1) + 15) / 16 * 16) as usize;
        let mut buf = Vec::with_capacity(n_words * 4);
        for i in 0..n_words {
            let v: i32 = match i % 7 {
                0 => i32::MAX,
                1 => i32::MIN,
                2 => 0x7fff << 7,
                3 => (-0x8000) << 7,
                4 => (0x7fff << 7) + 127,
                5 => ((-0x8000) << 7) - 1,
                _ => rng.i32() >> (rng.next() % 18),
            };
            buf.extend_from_slice(&v.to_le_bytes());
        }
        sync_both(&mut r, &mut m, src, &buf);
        call_r(&mut r, 0x2e3b2c, &[count as i64 as u64, src as u64, dst as u64]);
        libsnd_dsp::clamp_to_pcm16(&mut m, count, src, dst);
        assert_mem_eq(&mut r, &m, dst, n_words * 2 + 32, &format!("SndMix_ClampToPcm16 case {case} count={count}"));
    }
}

#[test]
fn snd_fx_fir_suite() {
    let Some(mut r) = make_runner() else { return };
    let mut rng = Rng(0x2e3f_e003);
    let node = BASE + 0x100;
    let src = BASE + 0x1000;
    let dst = BASE + 0x2000;

    for &(cut, sr) in &[
        (500, 44100),
        (2000, 44100),
        (8000, 48000),
        (18000, 44100),
        (22050, 44100),
        (40000, 44100),
        (100, 22050),
        (5000, 32000),
    ] {
        let mut m = setup(&mut r, 0x33);
        call_r(&mut r, 0x2e3fe0, &[node as u64, cut as i64 as u64, sr as i64 as u64]);
        libsnd_dsp::fir_design(&mut m, node, cut, sr);
        assert_mem_eq(&mut r, &m, node, 0x60, &format!("SndFx_Fir_Design({cut}, {sr})"));

        let mut m = setup(&mut r, 0x33);
        call_r(&mut r, 0x2e4238, &[node as u64, cut as i64 as u64, sr as i64 as u64]);
        libsnd_dsp::fir_design_unity(&mut m, node, cut, sr);
        assert_mem_eq(&mut r, &m, node, 0x60, &format!("SndFx_Fir_DesignUnity({cut}, {sr})"));

        let gain = rng.f32_range(0.1, 3.0);
        let mut m = setup(&mut r, 0x33);
        r.cpu.fpr[12] = gain.to_bits();
        call_r(&mut r, 0x2e4260, &[node as u64, cut as i64 as u64, sr as i64 as u64]);
        libsnd_dsp::fir_design_gain(&mut m, node, cut, sr, gain);
        assert_mem_eq(&mut r, &m, node, 0x60, &format!("SndFx_Fir_DesignGain({cut}, {sr}, {gain})"));
    }

    for case in 0..60 {
        let mut m = setup(&mut r, 0x00);
        libsnd_dsp::fir_init(&mut m, node);
        call_r(&mut r, 0x2e3e08, &[node as u64]);
        let cut = 500 + (rng.next() % 18000) as i32;
        let sr = 44100;
        let gain = if case % 5 == 0 { 8.0 } else { rng.f32_range(0.2, 2.5) };
        r.cpu.fpr[12] = gain.to_bits();
        call_r(&mut r, 0x2e4260, &[node as u64, cut as i64 as u64, sr as i64 as u64]);
        libsnd_dsp::fir_design_gain(&mut m, node, cut, sr, gain);

        let count = match case {
            0 => 0,
            1 => -3,
            2 => 1,
            _ => (rng.next() % 64) as i32 + 1,
        };
        let mut samples = Vec::new();
        for _ in 0..count.max(0) as usize {
            samples.extend_from_slice(&rng.i16().to_le_bytes());
        }
        sync_both(&mut r, &mut m, src, &samples);
        let out_ptr = if case % 4 == 0 { src } else { dst };
        call_r(&mut r, 0x2e3ce8, &[(node + 0x10) as u64, count as i64 as u64, src as u64, out_ptr as u64]);
        libsnd_dsp::fir_process(&mut m, node + 0x10, count, src, out_ptr);
        assert_mem_eq(&mut r, &m, node, 0x60, &format!("SndFx_Fir_Process state case {case}"));
        assert_mem_eq(&mut r, &m, out_ptr, (count.max(0) as usize) * 2 + 16, &format!("SndFx_Fir_Process out case {case}"));
    }
}

#[derive(Default)]
struct LogCb {
    log: Vec<(u32, u32, i32, u32, u32)>,
    prev_ret: i32,
    fill_seed: u16,
}

impl FxCall<FlatMem> for LogCb {
    fn call(&mut self, mem: &mut FlatMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        self.log.push((target, a0, a1, a2, a3));
        if target == FN_SND_MEM_COPY {
            let dst = a0;
            let src = a1 as u32;
            let n = a2;
            for i in 0..n {
                let b = mem.r8(src.wrapping_add(i));
                mem.w8(dst.wrapping_add(i), b);
            }
            return 0;
        }
        if target == FN_RESAMPLE_INTERP {
            libsnd_dsp::resample_interp(mem, a0, a1, a2, a3);
            return 0;
        }
        if target == FN_LOWPASS_PROCESS {
            for i in 0..a1.max(0) as u32 {
                let v = mem.r16(a2 + i * 2).wrapping_add(0x0101);
                mem.w16(a2 + i * 2, v);
            }
            return 0;
        }
        if self.prev_ret > 0 {
            for i in 0..a1.max(0) as u32 {
                let s = self.fill_seed.wrapping_add((i as u16).wrapping_mul(173));
                mem.w16(a3 + i * 2, s);
            }
        }
        self.prev_ret
    }
}

#[test]
fn snd_fx_pull_chains_lowpass_fir_distort_resample() {
    let Some(mut r) = make_runner() else { return };

    const STUB_PREV: u32 = 0x002f_fa10;

    let r_log: Rc<RefCell<Vec<(u32, u32, i32, u32, u32)>>> = Rc::new(RefCell::new(Vec::new()));
    let r_prev_ret: Rc<RefCell<i32>> = Rc::new(RefCell::new(0));
    let r_fill_seed: Rc<RefCell<u16>> = Rc::new(RefCell::new(0x1234));

    {
        let log = r_log.clone();
        r.stub(FN_SND_MEM_COPY, move |cpu, mem| {
            let dst = cpu.gpr(4) as u32;
            let src = cpu.gpr(5) as u32;
            let n = cpu.gpr(6) as u32;
            log.borrow_mut().push((FN_SND_MEM_COPY, dst, src as i32, n, 0));
            let mut tmp = vec![0u8; n as usize];
            mem.read(src, &mut tmp).unwrap();
            mem.write(dst, &tmp).unwrap();
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_LOWPASS_PROCESS, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            log.borrow_mut().push((FN_LOWPASS_PROCESS, a0, a1, a2, 0));
            for i in 0..a1.max(0) as u32 {
                let mut b = [0u8; 2];
                mem.read(a2 + i * 2, &mut b).unwrap();
                let v = u16::from_le_bytes(b).wrapping_add(0x0101);
                mem.write(a2 + i * 2, &v.to_le_bytes()).unwrap();
            }
        });
    }
    {
        let log = r_log.clone();
        let ret = r_prev_ret.clone();
        let seed = r_fill_seed.clone();
        r.stub(STUB_PREV, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            log.borrow_mut().push((STUB_PREV, a0, a1, a2, a3));
            let rv = *ret.borrow();
            if rv > 0 {
                let s0 = *seed.borrow();
                for i in 0..a1.max(0) as u32 {
                    let s = s0.wrapping_add((i as u16).wrapping_mul(173));
                    mem.write(a3 + i * 2, &s.to_le_bytes()).unwrap();
                }
            }
            cpu.set_gpr(2, rv as i64 as u64);
        });
    }

    let node = BASE + 0x100;
    let prev = BASE + 0x200;
    let buf_a = BASE + 0x1000;
    let buf_b = BASE + 0x2000;

    // 1. SndFx_Lowpass_Pull 0x2e3c00
    for &(has_prev, prev_ret, count) in &[
        (false, 0, 16),
        (true, 0, 16),
        (true, -1, 16),
        (true, 16, 16),
        (true, 1, 32),
    ] {
        let mut m = setup(&mut r, 0x11);
        call_r(&mut r, 0x2e3cc0, &[node as u64]);
        libsnd_dsp::lowpass_init(&mut m, node);
        sync_both(&mut r, &mut m, node, &(if has_prev { prev } else { 0 }).to_le_bytes());
        sync_both(&mut r, &mut m, prev + 4, &STUB_PREV.to_le_bytes());

        *r_prev_ret.borrow_mut() = prev_ret;
        *r_fill_seed.borrow_mut() = 0x2345;
        r_log.borrow_mut().clear();
        let orig = call_r(&mut r, 0x2e3c00, &[node as u64, count as i64 as u64, buf_a as u64, buf_b as u64]);

        let mut cb = LogCb { log: Vec::new(), prev_ret, fill_seed: 0x2345 };
        let port = libsnd_dsp::lowpass_pull(&mut m, &mut cb, node, count, buf_a, buf_b);
        assert_eq!(port, orig, "SndFx_Lowpass_Pull ret");
        assert_eq!(cb.log, *r_log.borrow(), "SndFx_Lowpass_Pull calls");
        assert_mem_eq(&mut r, &m, buf_a, 0x100, "SndFx_Lowpass_Pull buf_a");
        assert_mem_eq(&mut r, &m, buf_b, 0x100, "SndFx_Lowpass_Pull buf_b");
    }

    // 2. SndFx_Fir_Pull 0x2e4280
    for &(has_prev, prev_ret, count) in &[(false, 0, 12), (true, 0, 12), (true, 12, 24)] {
        let mut m = setup(&mut r, 0x00);
        call_r(&mut r, 0x2e3e08, &[node as u64]);
        libsnd_dsp::fir_init(&mut m, node);
        call_r(&mut r, 0x2e4238, &[node as u64, 4000, 44100]);
        libsnd_dsp::fir_design_unity(&mut m, node, 4000, 44100);
        sync_both(&mut r, &mut m, node, &(if has_prev { prev } else { 0 }).to_le_bytes());
        sync_both(&mut r, &mut m, prev + 4, &STUB_PREV.to_le_bytes());

        *r_prev_ret.borrow_mut() = prev_ret;
        *r_fill_seed.borrow_mut() = 0x4321;
        r_log.borrow_mut().clear();
        let orig = call_r(&mut r, 0x2e4280, &[node as u64, count as i64 as u64, buf_a as u64, buf_b as u64]);

        let mut cb = LogCb { log: Vec::new(), prev_ret, fill_seed: 0x4321 };
        let port = libsnd_dsp::fir_pull(&mut m, &mut cb, node, count, buf_a, buf_b);
        assert_eq!(port, orig, "SndFx_Fir_Pull ret");
        assert_eq!(cb.log, *r_log.borrow(), "SndFx_Fir_Pull calls");
        assert_mem_eq(&mut r, &m, node, 0x60, "SndFx_Fir_Pull node");
        assert_mem_eq(&mut r, &m, buf_b, 0x80, "SndFx_Fir_Pull dst");
    }

    // 3. SndFx_Distort_Pull 0x2e4300
    for &(has_prev, prev_ret, count, level) in &[
        (false, 0, 0, 8000),
        (false, 0, 16, 16000),
        (true, -1, 16, 20000),
        (true, 20, 20, 28000),
        (true, 12, 12, 0),
    ] {
        let mut m = setup(&mut r, 0x22);
        call_r(&mut r, 0x2e4500, &[node as u64]);
        libsnd_dsp::distort_init(&mut m, node);
        call_r(&mut r, 0x2e4480, &[node as u64, level as i64 as u64]);
        libsnd_dsp::distort_set_level(&mut m, node, level);
        sync_both(&mut r, &mut m, node, &(if has_prev { prev } else { 0 }).to_le_bytes());
        sync_both(&mut r, &mut m, prev + 4, &STUB_PREV.to_le_bytes());

        let mut samples = Vec::new();
        for i in 0..32i16 {
            let s = i.wrapping_mul(2500);
            samples.extend_from_slice(&s.to_le_bytes());
        }
        sync_both(&mut r, &mut m, buf_a, &samples);

        *r_prev_ret.borrow_mut() = prev_ret;
        *r_fill_seed.borrow_mut() = 0x7000;
        r_log.borrow_mut().clear();
        let orig = call_r(&mut r, 0x2e4300, &[node as u64, count as i64 as u64, buf_a as u64, buf_b as u64]);

        let mut cb = LogCb { log: Vec::new(), prev_ret, fill_seed: 0x7000 };
        let port = libsnd_dsp::distort_pull(&mut m, &mut cb, node, count, buf_a, buf_b);
        assert_eq!(port, orig, "SndFx_Distort_Pull ret");
        assert_eq!(cb.log, *r_log.borrow(), "SndFx_Distort_Pull calls");
        assert_mem_eq(&mut r, &m, buf_b, 0x80, "SndFx_Distort_Pull dst");
    }

    // 4. SndFx_Resample_Interp 0x2e45a0 directly
    let mut rng = Rng(0x2e45_a004);
    for case in 0..40 {
        let mut m = setup(&mut r, 0x00);
        let step = 0x4000 + (rng.next() % 0x3_0000);
        call_r(&mut r, 0x2e46c8, &[node as u64, step as u64]);
        libsnd_dsp::resample_set_step(&mut m, node, step);
        let phase = rng.next() & 0x3_ffff;
        sync_both(&mut r, &mut m, node + 0x24, &phase.to_le_bytes());

        let mut src_bytes = Vec::new();
        for _ in 0..512 {
            src_bytes.extend_from_slice(&rng.i16().to_le_bytes());
        }
        sync_both(&mut r, &mut m, buf_a, &src_bytes);
        let count = match case {
            0 => 0,
            1 => -4,
            _ => ((rng.next() % 16) as i32 + 1) * 4,
        };
        call_r(&mut r, 0x2e45a0, &[node as u64, count as i64 as u64, buf_a as u64, buf_b as u64]);
        libsnd_dsp::resample_interp(&mut m, node, count, buf_a, buf_b);
        assert_mem_eq(&mut r, &m, node, 0x40, &format!("SndFx_Resample_Interp state {case}"));
        assert_mem_eq(&mut r, &m, buf_b, (count.max(0) as usize) * 2 + 16, &format!("SndFx_Resample_Interp out {case}"));
    }

    // 5. SndFx_Resample_Pull 0x2e46e8
    for &(step, quality, blocks) in &[
        (0x1_0000u32, 1i32, 3),
        (0x1_0000u32, 0i32, 3),
        (0x0_8000u32, 1i32, 4),
        (0x1_4000u32, 1i32, 4),
        (0x2_3333u32, 1i32, 4),
        (0x0_3000u32, 1i32, 5),
    ] {
        let mut m = setup(&mut r, 0x00);
        call_r(&mut r, 0x2e4a78, &[node as u64, 0, quality as i64 as u64]);
        libsnd_dsp::resample_init(&mut m, node, 0, quality);
        call_r(&mut r, 0x2e46c8, &[node as u64, step as u64]);
        libsnd_dsp::resample_set_step(&mut m, node, step);
        sync_both(&mut r, &mut m, node, &prev.to_le_bytes());
        sync_both(&mut r, &mut m, prev + 4, &STUB_PREV.to_le_bytes());

        for blk in 0..blocks {
            let prev_ret = if blk == blocks - 1 { 0 } else { 16 };
            let seed = 0x1000u16.wrapping_add((blk as u16) * 0x1111);
            *r_prev_ret.borrow_mut() = prev_ret;
            *r_fill_seed.borrow_mut() = seed;
            r_log.borrow_mut().clear();

            let orig = call_r(&mut r, 0x2e46e8, &[node as u64, 16, buf_a as u64, buf_b as u64]);
            let mut cb = LogCb { log: Vec::new(), prev_ret, fill_seed: seed };
            let port = libsnd_dsp::resample_pull(&mut m, &mut cb, node, 16, buf_a, buf_b);

            assert_eq!(port, orig, "SndFx_Resample_Pull ret step={step:#x} q={quality} blk={blk}");
            let port_prev_calls: Vec<_> = cb.log.into_iter().filter(|c| c.0 == STUB_PREV).collect();
            assert_eq!(port_prev_calls, *r_log.borrow(), "SndFx_Resample_Pull prev calls step={step:#x} blk={blk}");
            assert_mem_eq(&mut r, &m, node, 0x40, &format!("SndFx_Resample_Pull node step={step:#x} q={quality} blk={blk}"));
            assert_mem_eq(&mut r, &m, buf_b, 0x80, &format!("SndFx_Resample_Pull dst step={step:#x} q={quality} blk={blk}"));
        }
    }
}
