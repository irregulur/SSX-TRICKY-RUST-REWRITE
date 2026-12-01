//! Runner checks for row G10x: 23 `lib-snd` software codec functions (`SndMt_*`, `SndPcm_*`, `SndXa_*`; `SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use tricky_game::libsnd_codecs::{
    self, FN_MEMSET, FN_MT_DECODE_FRAME, FN_MT_PARSE_HEADER, FN_STREAM_VOICE_CONSUME,
    FN_STREAM_VOICE_GET_BUFFER, FN_VOICE_FIND_STREAM_SLOT, FN_VOICE_GET_CHANNEL_INDEX,
    FN_VOICE_GET_HEAD, FN_XA_DECODE_FRAMES,
};
use tricky_game::libsnd_dsp::{FxCall, SndMem, FN_PCM_OUT_PULL, FN_SND_MEM_COPY};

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
    fn u8(&mut self) -> u8 {
        self.next() as u8
    }
    fn i16(&mut self) -> i16 {
        self.next() as i16
    }
}

const BASE: u32 = 0x0100_0000;
const SIZE: usize = 0x20000;
const TEMP_FRAME: u32 = BASE + 0x1e000;
const OUT_SCRATCH: u32 = BASE + 0x1e100;

fn make_runner() -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2e1ff0, // SndXa_DecodeToLoopEnd
        0x2e2848, // SndXa_TakeBuffered
        0x2e28c8, // SndXa_DecodeFrames
        0x2e3a48, // SndFx_PcmOut_Init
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

#[derive(Default)]
struct EnvCb {
    log: Vec<(u32, u32, i32, u32)>,
    stream_blocks: VecDeque<(u32, u32)>, // (ptr, len_samples)
    decode_seq: u32,
}

impl FxCall<FlatMem> for EnvCb {
    fn call(&mut self, mem: &mut FlatMem, target: u32, a0: u32, a1: i32, a2: u32, a3: u32) -> i32 {
        match target {
            FN_XA_DECODE_FRAMES => libsnd_codecs::xa_decode_frames(mem, a0),
            FN_SND_MEM_COPY => {
                let dst = a0;
                let src = a1 as u32;
                for i in 0..a2 {
                    let b = mem.r8(src.wrapping_add(i));
                    mem.w8(dst.wrapping_add(i), b);
                }
                0
            }
            FN_MEMSET => {
                for i in 0..a2 {
                    mem.w8(a0.wrapping_add(i), a1 as u8);
                }
                a0 as i32
            }
            FN_MT_PARSE_HEADER => {
                self.log.push((target, a0, a1, 0));
                mem.w32(a1 as u32, 0x1234_5678);
                0
            }
            FN_MT_DECODE_FRAME => {
                self.log.push((target, a0, 0, 0));
                let seq = self.decode_seq;
                self.decode_seq += 1;
                // Fill the 0x1b0 float samples at node+0x690 (state is node+0x10 -> +0x680)
                for i in 0..0x1b0u32 {
                    let v = ((seq * 500 + i) & 0x7fff) as i32;
                    mem.w32(a0 + 0x680 + i * 4, v as u32);
                }
                0
            }
            FN_PCM_OUT_PULL => {
                // Convert `a1` u32 entries at `a2` to i16 at `a3`
                self.log.push((target, a0, a1, a2));
                for i in 0..a1.max(0) as u32 {
                    let v = mem.r32(a2 + i * 4) as u16;
                    mem.w16(a3 + i * 2, v);
                }
                a1
            }
            FN_VOICE_GET_HEAD => {
                self.log.push((target, a0, 0, 0));
                a0.wrapping_add(0x10) as i32
            }
            FN_VOICE_FIND_STREAM_SLOT => {
                self.log.push((target, a0, 0, 0));
                a0.wrapping_add(0x200) as i32
            }
            FN_VOICE_GET_CHANNEL_INDEX => {
                self.log.push((target, a0, 0, 0));
                3
            }
            FN_STREAM_VOICE_CONSUME => {
                self.log.push((target, a0, a1, a2));
                0
            }
            FN_STREAM_VOICE_GET_BUFFER => {
                self.log.push((target, a0, a1, 0));
                if let Some((ptr, len)) = self.stream_blocks.pop_front() {
                    mem.w32(a2, len);
                    mem.w32(a3, 0);
                    ptr as i32
                } else {
                    0
                }
            }
            _ => panic!("unexpected target {target:#x}"),
        }
    }
}

fn install_stubs(
    r: &mut Runner,
    r_log: Rc<RefCell<Vec<(u32, u32, i32, u32)>>>,
    r_blocks: Rc<RefCell<VecDeque<(u32, u32)>>>,
    r_seq: Rc<RefCell<u32>>,
) {
    r.stub(FN_SND_MEM_COPY, |cpu, mem| {
        let dst = cpu.gpr(4) as u32;
        let src = cpu.gpr(5) as u32;
        let n = cpu.gpr(6) as u32;
        let mut tmp = vec![0u8; n as usize];
        mem.read(src, &mut tmp).unwrap();
        mem.write(dst, &tmp).unwrap();
    });
    r.stub(FN_MEMSET, |cpu, mem| {
        let dst = cpu.gpr(4) as u32;
        let val = cpu.gpr(5) as u8;
        let n = cpu.gpr(6) as u32;
        let buf = vec![val; n as usize];
        mem.write(dst, &buf).unwrap();
        cpu.set_gpr(2, dst as u64);
    });
    {
        let log = r_log.clone();
        r.stub(FN_MT_PARSE_HEADER, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            log.borrow_mut().push((FN_MT_PARSE_HEADER, a0, a1, 0));
            mem.write(a1 as u32, &0x1234_5678u32.to_le_bytes()).unwrap();
        });
    }
    {
        let log = r_log.clone();
        let seq = r_seq.clone();
        r.stub(FN_MT_DECODE_FRAME, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            log.borrow_mut().push((FN_MT_DECODE_FRAME, a0, 0, 0));
            let s = *seq.borrow();
            *seq.borrow_mut() = s + 1;
            for i in 0..0x1b0u32 {
                let v = ((s * 500 + i) & 0x7fff) as u32;
                mem.write(a0 + 0x680 + i * 4, &v.to_le_bytes()).unwrap();
            }
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_PCM_OUT_PULL, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            log.borrow_mut().push((FN_PCM_OUT_PULL, a0, a1, a2));
            for i in 0..a1.max(0) as u32 {
                let mut b = [0u8; 4];
                mem.read(a2 + i * 4, &mut b).unwrap();
                let v = u32::from_le_bytes(b) as u16;
                mem.write(a3 + i * 2, &v.to_le_bytes()).unwrap();
            }
            cpu.set_gpr(2, a1 as i64 as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_VOICE_GET_HEAD, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            log.borrow_mut().push((FN_VOICE_GET_HEAD, a0, 0, 0));
            cpu.set_gpr(2, a0.wrapping_add(0x10) as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_VOICE_FIND_STREAM_SLOT, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            log.borrow_mut().push((FN_VOICE_FIND_STREAM_SLOT, a0, 0, 0));
            cpu.set_gpr(2, a0.wrapping_add(0x200) as u64);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_VOICE_GET_CHANNEL_INDEX, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            log.borrow_mut().push((FN_VOICE_GET_CHANNEL_INDEX, a0, 0, 0));
            cpu.set_gpr(2, 3);
        });
    }
    {
        let log = r_log.clone();
        r.stub(FN_STREAM_VOICE_CONSUME, move |cpu, _| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            log.borrow_mut().push((FN_STREAM_VOICE_CONSUME, a0, a1, a2));
        });
    }
    {
        let log = r_log.clone();
        let blocks = r_blocks.clone();
        r.stub(FN_STREAM_VOICE_GET_BUFFER, move |cpu, mem| {
            let a0 = cpu.gpr(4) as u32;
            let a1 = cpu.gpr(5) as i32;
            let a2 = cpu.gpr(6) as u32;
            let a3 = cpu.gpr(7) as u32;
            log.borrow_mut().push((FN_STREAM_VOICE_GET_BUFFER, a0, a1, 0));
            if let Some((ptr, len)) = blocks.borrow_mut().pop_front() {
                mem.write(a2, &len.to_le_bytes()).unwrap();
                mem.write(a3, &0u32.to_le_bytes()).unwrap();
                cpu.set_gpr(2, ptr as u64);
            } else {
                cpu.set_gpr(2, 0);
            }
        });
    }
}

fn make_xa_frames(rng: &mut Rng, n_frames: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n_frames * 15);
    for _ in 0..n_frames {
        let filt = rng.u8() & 0x3;
        let shift = rng.u8() & 0xf;
        out.push((filt << 4) | shift);
        for _ in 0..14 {
            out.push(rng.u8());
        }
    }
    out
}

#[test]
fn snd_xa_decode_and_take_buffered() {
    let Some(mut r) = make_runner() else { return };
    let mut rng = Rng(0x2e28_c801);
    let state = BASE + 0x100;
    let src = BASE + 0x1000;
    let dst = BASE + 0x4000;

    // SndXa_TakeBuffered 0x2e2848
    let ptr_slot = BASE + 0x200;
    for &(avail, req) in &[(0, 10), (10, 0), (10, 4), (10, 10), (10, 25), (28, 13), (5, -2)] {
        let mut m = setup(&mut r, 0xaa);
        let mut buf = Vec::new();
        for i in 0..32u16 {
            buf.extend_from_slice(&(0x2000 + i * 7).to_le_bytes());
        }
        sync_both(&mut r, &mut m, src, &buf);
        sync_both(&mut r, &mut m, ptr_slot, &dst.to_le_bytes());
        let orig = call_r(&mut r, 0x2e2848, &[avail as i64 as u64, src as u64, req as i64 as u64, ptr_slot as u64]);
        let port = libsnd_codecs::xa_take_buffered(&mut m, avail, src, req, ptr_slot);
        assert_eq!(port, orig, "SndXa_TakeBuffered({avail}, {req})");
        assert_mem_eq(&mut r, &m, ptr_slot, 4, "TakeBuffered out_ptr");
        assert_mem_eq(&mut r, &m, src, 64, "TakeBuffered buf");
        assert_mem_eq(&mut r, &m, dst, 64, "TakeBuffered dst");
    }

    // SndXa_DecodeFrames 0x2e28c8
    for case in 0..100 {
        let mut m = setup(&mut r, 0x33);
        let count = match case {
            0 => 0,
            1 => -5,
            2 => 1,
            3 => 28,
            4 => 29,
            5 => 140,
            _ => (rng.next() % 200) as i32,
        };
        let n_frames = ((count.max(1) + 27) / 28) as usize + 1;
        let frames = make_xa_frames(&mut rng, n_frames);
        sync_both(&mut r, &mut m, src, &frames);
        let h0 = rng.i16();
        let h1 = rng.i16();
        let hist = (h0 as u16 as u32) | ((h1 as u16 as u32) << 16);
        let mut st = Vec::new();
        st.extend_from_slice(&(count as u32).to_le_bytes());
        st.extend_from_slice(&hist.to_le_bytes());
        st.extend_from_slice(&src.to_le_bytes());
        st.extend_from_slice(&dst.to_le_bytes());
        sync_both(&mut r, &mut m, state, &st);

        let orig = call_r(&mut r, 0x2e28c8, &[state as u64]);
        let port = libsnd_codecs::xa_decode_frames(&mut m, state);
        assert_eq!(port, orig, "SndXa_DecodeFrames ret case {case}");
        assert_mem_eq(&mut r, &m, state, 16, &format!("SndXa_DecodeFrames state case {case}"));
        assert_mem_eq(&mut r, &m, dst, n_frames * 56 + 16, &format!("SndXa_DecodeFrames dst case {case}"));
    }
}

#[test]
fn snd_mt_and_pcm_codecs() {
    let Some(mut r) = make_runner() else { return };
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_blocks = Rc::new(RefCell::new(VecDeque::new()));
    let r_seq = Rc::new(RefCell::new(0u32));
    install_stubs(&mut r, r_log.clone(), r_blocks.clone(), r_seq.clone());

    let node = BASE + 0x100;
    let info = BASE + 0x2000;
    let data_buf = BASE + 0x4000;
    let dst = BASE + 0x8000;

    // 1. SndMt_InitOneShot, SndMt_GetPosOneShot, SndMt_PullOneShot
    {
        let mut m = setup(&mut r, 0x00);
        sync_both(&mut r, &mut m, info, &data_buf.to_le_bytes());
        sync_both(&mut r, &mut m, info + 8, &700u32.to_le_bytes());
        let mut cb = EnvCb::default();
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e1760, &[node as u64, info as u64]);
        libsnd_codecs::mt_init_oneshot(&mut m, &mut cb, node, info);
        assert_eq!(cb.log, *r_log.borrow(), "SndMt_InitOneShot calls");
        assert_mem_eq(&mut r, &m, node, 0xd70, "SndMt_InitOneShot node");
        assert_mem_eq(&mut r, &m, info, 0x28, "SndMt_InitOneShot info");

        for &cnt in &[100i32, 350, 200, 100, 50] {
            let orig_pos = call_r(&mut r, 0x2e15f8, &[node as u64]) as u32;
            let port_pos = libsnd_codecs::mt_get_pos_oneshot(&m, node);
            assert_eq!(port_pos, orig_pos, "SndMt_GetPosOneShot");

            r_log.borrow_mut().clear();
            cb.log.clear();
            let orig = call_r(&mut r, 0x2e1600, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::mt_pull_oneshot(&mut m, &mut cb, node, cnt, 0, dst);
            assert_eq!(port, orig, "SndMt_PullOneShot({cnt})");
            assert_eq!(cb.log, *r_log.borrow(), "SndMt_PullOneShot calls({cnt})");
            assert_mem_eq(&mut r, &m, node, 0xd70, "SndMt_PullOneShot node");
            assert_mem_eq(&mut r, &m, dst, (cnt as usize) * 2 + 16, "SndMt_PullOneShot dst");
        }
    }

    // 2. SndMt_InitStream 0x2e1968
    {
        let mut m = setup(&mut r, 0x77);
        sync_both(&mut r, &mut m, info + 0x18, &0x0100_9000u32.to_le_bytes());
        let mut cb = EnvCb::default();
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e1968, &[node as u64, info as u64]);
        libsnd_codecs::mt_init_stream(&mut m, &mut cb, node, info);
        assert_eq!(cb.log, *r_log.borrow(), "SndMt_InitStream calls");
        assert_mem_eq(&mut r, &m, node, 0xd80, "SndMt_InitStream node");
    }

    // 3. SndPcm_InitOneShot, GetPosOneShot, PullOneShot (active & muted)
    for &active in &[1u32, 0] {
        let mut m = setup(&mut r, 0x55);
        let mut pcm = Vec::new();
        for i in 0..200u16 {
            pcm.extend_from_slice(&(i.wrapping_mul(317)).to_le_bytes());
        }
        sync_both(&mut r, &mut m, data_buf, &pcm);
        sync_both(&mut r, &mut m, info, &data_buf.to_le_bytes());
        sync_both(&mut r, &mut m, info + 8, &90u32.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x14, &active.to_le_bytes());

        call_r(&mut r, 0x2e1ab0, &[node as u64, info as u64]);
        libsnd_codecs::pcm_init_oneshot(&mut m, node, info);
        assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_InitOneShot node");
        assert_mem_eq(&mut r, &m, info, 0x28, "SndPcm_InitOneShot info");

        let mut cb = EnvCb::default();
        for &cnt in &[40i32, 60, 20] {
            let op = call_r(&mut r, 0x2e19e0, &[node as u64]) as u32;
            assert_eq!(libsnd_codecs::pcm_get_pos_oneshot(&m, node), op);
            let orig = call_r(&mut r, 0x2e19e8, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::pcm_pull_oneshot(&mut m, &mut cb, node, cnt, 0, dst);
            assert_eq!(port, orig, "SndPcm_PullOneShot(active={active}, cnt={cnt})");
            assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_PullOneShot node");
            assert_mem_eq(&mut r, &m, dst, 200, "SndPcm_PullOneShot dst");
        }
    }

    // 4. SndPcm_InitLoop, GetPosLoop, PullLoop
    for &active in &[1u32, 0] {
        let mut m = setup(&mut r, 0x44);
        let mut pcm = Vec::new();
        for i in 0..100u16 {
            pcm.extend_from_slice(&(0x1000u16.wrapping_add(i * 19)).to_le_bytes());
        }
        sync_both(&mut r, &mut m, data_buf, &pcm);
        sync_both(&mut r, &mut m, info, &data_buf.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x0c, &10u32.to_le_bytes()); // loop_start
        sync_both(&mut r, &mut m, info + 0x10, &29u32.to_le_bytes()); // loop_end (inclusive)
        sync_both(&mut r, &mut m, info + 0x14, &active.to_le_bytes());

        call_r(&mut r, 0x2e1ba8, &[node as u64, info as u64]);
        libsnd_codecs::pcm_init_loop(&mut m, node, info);
        assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_InitLoop node");
        assert_mem_eq(&mut r, &m, info, 0x28, "SndPcm_InitLoop info");

        let mut cb = EnvCb::default();
        for &cnt in &[0i32, 15, 50, 25] {
            let op = call_r(&mut r, 0x2e1ae8, &[node as u64]) as u32;
            assert_eq!(libsnd_codecs::pcm_get_pos_loop(&m, node), op);
            let orig = call_r(&mut r, 0x2e1af0, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::pcm_pull_loop(&mut m, &mut cb, node, cnt, 0, dst);
            assert_eq!(port, orig);
            assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_PullLoop node");
            assert_mem_eq(&mut r, &m, dst, 160, "SndPcm_PullLoop dst");
        }
    }

    // 5. SndPcm_InitStream, SndPcm_PullStream
    {
        let mut m = setup(&mut r, 0x66);
        let blk1 = BASE + 0x5000;
        let blk2 = BASE + 0x6000;
        let b1: Vec<u8> = (0..64u16).flat_map(|i| (0x3000 + i).to_le_bytes()).collect();
        let b2: Vec<u8> = (0..40u16).flat_map(|i| (0x4000 + i).to_le_bytes()).collect();
        sync_both(&mut r, &mut m, blk1, &b1);
        sync_both(&mut r, &mut m, blk2, &b2);
        sync_both(&mut r, &mut m, info + 0x14, &1u32.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x18, &0x0100_a000u32.to_le_bytes());

        let mut cb = EnvCb::default();
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e1d08, &[node as u64, info as u64]);
        libsnd_codecs::pcm_init_stream(&mut m, &mut cb, node, info);
        assert_eq!(cb.log, *r_log.borrow(), "SndPcm_InitStream calls");
        assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_InitStream node");

        let queue = vec![(blk1, 32), (blk2, 20)];
        *r_blocks.borrow_mut() = queue.clone().into();
        cb.stream_blocks = queue.into();

        for &cnt in &[20i32, 25, 20, 16] {
            r_log.borrow_mut().clear();
            cb.log.clear();
            let orig = call_r(&mut r, 0x2e1be8, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::pcm_pull_stream(&mut m, &mut cb, node, cnt, 0, dst, OUT_SCRATCH);
            assert_eq!(port, orig, "SndPcm_PullStream({cnt})");
            assert_eq!(cb.log, *r_log.borrow(), "SndPcm_PullStream calls({cnt})");
            assert_mem_eq(&mut r, &m, node, 0x30, "SndPcm_PullStream node");
            assert_mem_eq(&mut r, &m, dst, 100, "SndPcm_PullStream dst");
        }
    }
}

#[test]
fn snd_xa_oneshot_loop_and_stream() {
    let Some(mut r) = make_runner() else { return };
    let r_log = Rc::new(RefCell::new(Vec::new()));
    let r_blocks = Rc::new(RefCell::new(VecDeque::new()));
    let r_seq = Rc::new(RefCell::new(0u32));
    install_stubs(&mut r, r_log.clone(), r_blocks.clone(), r_seq.clone());

    let mut rng = Rng(0x2e1d_8002);
    let node = BASE + 0x100;
    let info = BASE + 0x1000;
    let xa_data = BASE + 0x2000;
    let dst = BASE + 0x8000;

    // 1. SndXa_InitOneShot, GetPosOneShot, PullOneShot
    {
        let mut m = setup(&mut r, 0x11);
        let frames = make_xa_frames(&mut rng, 10);
        sync_both(&mut r, &mut m, xa_data, &frames);
        sync_both(&mut r, &mut m, info, &xa_data.to_le_bytes());
        sync_both(&mut r, &mut m, info + 8, &100u32.to_le_bytes());

        call_r(&mut r, 0x2e1fa8, &[node as u64, info as u64]);
        libsnd_codecs::xa_init_oneshot(&mut m, node, info);
        assert_mem_eq(&mut r, &m, node, 0x70, "SndXa_InitOneShot node");
        assert_mem_eq(&mut r, &m, info, 0x28, "SndXa_InitOneShot info");

        let mut cb = EnvCb::default();
        for &cnt in &[10i32, 12, 35, 60, 16] {
            let op = call_r(&mut r, 0x2e1fa0, &[node as u64]) as u32;
            assert_eq!(libsnd_codecs::xa_get_pos_oneshot(&m, node), op);
            let orig = call_r(&mut r, 0x2e1d80, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::xa_pull_oneshot(&mut m, &mut cb, node, cnt, 0, dst);
            assert_eq!(port, orig, "SndXa_PullOneShot({cnt})");
            assert_mem_eq(&mut r, &m, node, 0x70, &format!("SndXa_PullOneShot node({cnt})"));
            assert_mem_eq(&mut r, &m, dst, (cnt as usize) * 2 + 64, &format!("SndXa_PullOneShot dst({cnt})"));
        }
    }

    // 2. SndXa_InitLoop, GetPosLoop, PullLoop, DecodeToLoopEnd (both aligned and unaligned loop_start!)
    for &(loop_start, loop_end) in &[(28u32, 95u32), (37u32, 100u32), (0u32, 55u32), (15u32, 60u32)] {
        let mut m = setup(&mut r, 0x22);
        let frames = make_xa_frames(&mut rng, 12);
        sync_both(&mut r, &mut m, xa_data, &frames);
        sync_both(&mut r, &mut m, info, &xa_data.to_le_bytes());
        sync_both(&mut r, &mut m, info + 8, &200u32.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x0c, &loop_start.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x10, &loop_end.to_le_bytes());

        call_r(&mut r, 0x2e24b8, &[node as u64, info as u64]);
        libsnd_codecs::xa_init_loop(&mut m, node, info);
        assert_mem_eq(&mut r, &m, node, 0xc0, "SndXa_InitLoop node");
        assert_mem_eq(&mut r, &m, info, 0x28, "SndXa_InitLoop info");

        let mut cb = EnvCb::default();
        for &cnt in &[16i32, 24, 32, 48, 40, 20, 64] {
            let op = call_r(&mut r, 0x2e24b0, &[node as u64]) as u32;
            assert_eq!(libsnd_codecs::xa_get_pos_loop(&m, node), op);

            let cur_fn = m.r32(node + 4);
            let orig = call_r(&mut r, cur_fn, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = if cur_fn == 0x2e2280 {
                libsnd_codecs::xa_pull_loop(&mut m, &mut cb, node, cnt, 0, dst, TEMP_FRAME)
            } else {
                libsnd_codecs::xa_decode_to_loop_end(&mut m, &mut cb, node, cnt, 0, dst, TEMP_FRAME)
            };
            assert_eq!(port, orig, "SndXa loop({loop_start}..{loop_end}, cnt={cnt})");
            assert_mem_eq(&mut r, &m, node, 0xc0, &format!("SndXa loop node({loop_start}..{loop_end}, cnt={cnt})"));
            assert_mem_eq(&mut r, &m, dst, (cnt as usize) * 2 + 64, &format!("SndXa loop dst({loop_start}..{loop_end}, cnt={cnt})"));
        }
    }

    // 3. SndXa_InitStream, SndXa_PullStream
    {
        let mut m = setup(&mut r, 0x33);
        let blk1 = BASE + 0x3000;
        let blk2 = BASE + 0x4000;
        // Each XA stream block starts with 4-byte [h0: i16, h1: i16] followed by XA frames
        let mut b1 = vec![0x10, 0x01, 0xf0, 0xfe];
        b1.extend_from_slice(&make_xa_frames(&mut rng, 4));
        let mut b2 = vec![0x20, 0x02, 0xe0, 0xfd];
        b2.extend_from_slice(&make_xa_frames(&mut rng, 3));
        sync_both(&mut r, &mut m, blk1, &b1);
        sync_both(&mut r, &mut m, blk2, &b2);
        sync_both(&mut r, &mut m, info + 8, &0u32.to_le_bytes());
        sync_both(&mut r, &mut m, info + 0x18, &0x0100_b000u32.to_le_bytes());

        let mut cb = EnvCb::default();
        r_log.borrow_mut().clear();
        call_r(&mut r, 0x2e27c0, &[node as u64, info as u64]);
        libsnd_codecs::xa_init_stream(&mut m, &mut cb, node, info);
        assert_eq!(cb.log, *r_log.borrow(), "SndXa_InitStream calls");
        assert_mem_eq(&mut r, &m, node, 0x80, "SndXa_InitStream node");

        // Block 1 has 65 samples (2 full frames + 9-sample partial tail!), Block 2 has 40 samples
        let queue = vec![(blk1, 65), (blk2, 40)];
        *r_blocks.borrow_mut() = queue.clone().into();
        cb.stream_blocks = queue.into();

        for &cnt in &[20i32, 30, 35, 30, 16] {
            r_log.borrow_mut().clear();
            cb.log.clear();
            let orig = call_r(&mut r, 0x2e2510, &[node as u64, cnt as u64, 0, dst as u64]);
            let port = libsnd_codecs::xa_pull_stream(&mut m, &mut cb, node, cnt, 0, dst, OUT_SCRATCH);
            assert_eq!(port, orig, "SndXa_PullStream({cnt})");
            assert_eq!(cb.log, *r_log.borrow(), "SndXa_PullStream calls({cnt})");
            assert_mem_eq(&mut r, &m, node, 0x80, &format!("SndXa_PullStream node({cnt})"));
            assert_mem_eq(&mut r, &m, dst, (cnt as usize) * 2 + 64, &format!("SndXa_PullStream dst({cnt})"));
        }
    }
}
