//! Runner checks for row G10z2: 18 `lib-snd` `SndXfer`, `SpuMem`, DMA & voice-FX functions (`SLUS_203.26`).

use r5900::ps2float::Rules;
use r5900::Runner;
use std::cell::RefCell;
use std::rc::Rc;
use tricky_game::libsnd_dsp::{FxCall, SndMem};
use tricky_game::libsnd_streamvoice::G_SND;
use tricky_game::libsnd_xfer::{
    self, FN_FLUSH_CACHE, FN_IFLUSH_CACHE, FN_ISIF_DMA_STAT, FN_ISIF_SEND_CMD, FN_ISIF_SET_DMA,
    FN_SIF_ALLOC_IOP_HEAP, FN_SIF_DMA_STAT, FN_SIF_FREE_IOP_HEAP, FN_SIF_SEND_CMD, FN_SIF_SET_DMA,
    FN_SOFTVOICE_ADD_FX, FN_SOFTVOICE_REMOVE_FX, G_SIF_DMA_ID, G_SND_IOP, G_SND_MAX_SPU_BLOCKS,
};

const GLOB_BASE: u32 = 0x0035_0000;
const GLOB_SIZE: usize = 0x1_0000;
const HEAP_BASE: u32 = 0x0100_0000;
const HEAP_SIZE: usize = 0x2_0000;
const IO_BASE: u32 = 0x1000_0000;
const IO_SIZE: usize = 0x1_0000;
const SCRATCH: u32 = HEAP_BASE + 0x1e000;

struct TriMem {
    glob: Vec<u8>,
    heap: Vec<u8>,
    io: Vec<u8>,
}

impl TriMem {
    fn new(r: &mut Runner) -> Self {
        let mut glob = vec![0u8; GLOB_SIZE];
        r.mem.read(GLOB_BASE, &mut glob).unwrap();
        let heap = vec![0u8; HEAP_SIZE];
        r.mem.write(HEAP_BASE, &heap).unwrap();
        let io = vec![0u8; IO_SIZE];
        r.mem.write(IO_BASE + 0xd000, &vec![0u8; 0x500]).unwrap();
        Self { glob, heap, io }
    }
}

impl SndMem for TriMem {
    fn r8(&self, addr: u32) -> u8 {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize]
        } else if addr >= IO_BASE && addr < IO_BASE + IO_SIZE as u32 {
            self.io[(addr - IO_BASE) as usize]
        } else {
            self.heap[(addr - HEAP_BASE) as usize]
        }
    }
    fn w8(&mut self, addr: u32, val: u8) {
        if addr >= GLOB_BASE && addr < GLOB_BASE + GLOB_SIZE as u32 {
            self.glob[(addr - GLOB_BASE) as usize] = val;
        } else if addr >= IO_BASE && addr < IO_BASE + IO_SIZE as u32 {
            self.io[(addr - IO_BASE) as usize] = val;
        } else {
            self.heap[(addr - HEAP_BASE) as usize] = val;
        }
    }
    fn w32(&mut self, addr: u32, val: u32) {
        let v = if addr == 0x1000_d000 || addr == 0x1000_d400 {
            val & !0x100 // matches r5900::Mem DMAC STR auto-clear
        } else {
            val
        };
        let b = v.to_le_bytes();
        for i in 0..4u32 {
            self.w8(addr + i, b[i as usize]);
        }
    }
}

fn sync_both(r: &mut Runner, m: &mut TriMem, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        m.w8(addr + i as u32, b);
    }
    r.mem.write(addr, data).unwrap();
}

fn assert_eq_range(r: &mut Runner, m: &TriMem, addr: u32, len: usize, label: &str) {
    let mut got = vec![0u8; len];
    r.mem.read(addr, &mut got).unwrap();
    let mut exp = vec![0u8; len];
    for (i, slot) in exp.iter_mut().enumerate() {
        *slot = m.r8(addr + i as u32);
    }
    assert_eq!(got, exp, "memory mismatch: {label}");
}

fn call_r(r: &mut Runner, addr: u32, args: &[u64]) -> i32 {
    for (i, &a) in args.iter().enumerate() {
        r.cpu.set_gpr(4 + i, a);
    }
    r.call(addr).unwrap();
    r.cpu.gpr(2) as i32
}

#[derive(Default)]
struct EnvCb {
    log: Vec<(u32, u32, u32, u32, u32)>,
    next_dma_id: u32,
}

impl FxCall<TriMem> for EnvCb {
    fn call(&mut self, mem: &mut TriMem, target: u32, a0: u32, a1: i32, a2: u32, _a3: u32) -> i32 {
        match target {
            FN_FLUSH_CACHE | FN_IFLUSH_CACHE => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            FN_SIF_DMA_STAT | FN_ISIF_DMA_STAT => {
                self.log.push((target, a0, 0, 0, 0));
                -1
            }
            FN_SIF_SET_DMA | FN_ISIF_SET_DMA => {
                let src = mem.r32(a0);
                let dst = mem.r32(a0 + 4);
                let sz = mem.r32(a0 + 8);
                let attr = mem.r32(a0 + 12);
                self.log.push((target, src, dst, sz, attr));
                self.next_dma_id += 1;
                self.next_dma_id as i32
            }
            FN_SIF_SEND_CMD | FN_ISIF_SEND_CMD => {
                let pkt = a1 as u32;
                let w10 = mem.r32(pkt + 0x10);
                let w14 = mem.r32(pkt + 0x14);
                let w18 = mem.r32(pkt + 0x18);
                let w1c = mem.r32(pkt + 0x1c);
                let h20 = mem.r16(pkt + 0x20) as u32;
                self.log.push((target, w10, w14, w18 ^ w1c, h20 | ((a2 & 0xff) << 16)));
                0
            }
            FN_SIF_ALLOC_IOP_HEAP => {
                self.log.push((target, a0, 0, 0, 0));
                0x0012_3400
            }
            FN_SIF_FREE_IOP_HEAP => {
                self.log.push((target, a0, 0, 0, 0));
                0
            }
            FN_SOFTVOICE_ADD_FX => {
                self.log.push((target, a0, a1 as u32, a2, 0));
                0
            }
            FN_SOFTVOICE_REMOVE_FX => {
                self.log.push((target, a0, a1 as u32, 0, 0));
                0
            }
            _ => panic!("unexpected target {target:#x}"),
        }
    }
}

#[derive(Default)]
struct RState {
    log: Vec<(u32, u32, u32, u32, u32)>,
    next_dma_id: u32,
}

fn make_runner(st: Rc<RefCell<RState>>) -> Option<Runner> {
    let mut r = Runner::from_env()?;
    r.float_rules = Rules::parse("add=n,mul=n,div=n,cvt=n").unwrap();
    for a in [
        0x2ddeb8, // SndXfer_StartNext
        0x2de088, // SndXfer_Kick
        0x2de108, // SndXfer_Queue
        0x2de258, // SndXfer_Upload
        0x2de368, // SndXfer_IsDone
        0x2de5c8, // SpuMem_ClampRange
    ] {
        r.allow(a);
    }

    for &f in &[FN_FLUSH_CACHE, FN_IFLUSH_CACHE] {
        let s = st.clone();
        r.stub(f, move |cpu, _| {
            s.borrow_mut().log.push((f, cpu.gpr(4) as u32, 0, 0, 0));
        });
    }
    for &f in &[FN_SIF_DMA_STAT, FN_ISIF_DMA_STAT] {
        let s = st.clone();
        r.stub(f, move |cpu, _| {
            s.borrow_mut().log.push((f, cpu.gpr(4) as u32, 0, 0, 0));
            cpu.set_gpr(2, (-1i64) as u64);
        });
    }
    for &f in &[FN_SIF_SET_DMA, FN_ISIF_SET_DMA] {
        let s = st.clone();
        r.stub(f, move |cpu, mem| {
            let desc = cpu.gpr(4) as u32;
            let rd = |mem: &mut r5900::Mem, off: u32| -> u32 {
                let mut b = [0u8; 4];
                mem.read(desc + off, &mut b).unwrap();
                u32::from_le_bytes(b)
            };
            let src = rd(mem, 0);
            let dst = rd(mem, 4);
            let sz = rd(mem, 8);
            let attr = rd(mem, 12);
            let mut b = s.borrow_mut();
            b.log.push((f, src, dst, sz, attr));
            b.next_dma_id += 1;
            cpu.set_gpr(2, b.next_dma_id as u64);
        });
    }
    for &f in &[FN_SIF_SEND_CMD, FN_ISIF_SEND_CMD] {
        let s = st.clone();
        r.stub(f, move |cpu, mem| {
            let pkt = cpu.gpr(5) as u32;
            let a2 = cpu.gpr(6) as u32;
            let rd = |mem: &mut r5900::Mem, off: u32| -> u32 {
                let mut b = [0u8; 4];
                mem.read(pkt + off, &mut b).unwrap();
                u32::from_le_bytes(b)
            };
            let mut b2 = [0u8; 2];
            mem.read(pkt + 0x20, &mut b2).unwrap();
            let h20 = u16::from_le_bytes(b2) as u32;
            s.borrow_mut().log.push((f, rd(mem, 0x10), rd(mem, 0x14), rd(mem, 0x18) ^ rd(mem, 0x1c), h20 | ((a2 & 0xff) << 16)));
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_ALLOC_IOP_HEAP, move |cpu, _| {
            s.borrow_mut().log.push((FN_SIF_ALLOC_IOP_HEAP, cpu.gpr(4) as u32, 0, 0, 0));
            cpu.set_gpr(2, 0x0012_3400);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SIF_FREE_IOP_HEAP, move |cpu, _| {
            s.borrow_mut().log.push((FN_SIF_FREE_IOP_HEAP, cpu.gpr(4) as u32, 0, 0, 0));
            cpu.set_gpr(2, 0);
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_ADD_FX, move |cpu, _| {
            s.borrow_mut().log.push((FN_SOFTVOICE_ADD_FX, cpu.gpr(4) as u32, cpu.gpr(5) as u32, cpu.gpr(6) as u32, 0));
        });
    }
    {
        let s = st.clone();
        r.stub(FN_SOFTVOICE_REMOVE_FX, move |cpu, _| {
            s.borrow_mut().log.push((FN_SOFTVOICE_REMOVE_FX, cpu.gpr(4) as u32, cpu.gpr(5) as u32, 0, 0));
        });
    }
    Some(r)
}

#[test]
fn snd_xfer_and_dma_suite() {
    let st = Rc::new(RefCell::new(RState::default()));
    let Some(mut r) = make_runner(st.clone()) else { return };
    let mut m = TriMem::new(&mut r);
    let mut cb = EnvCb::default();

    // Clear Xfer state and set iop_staging_buf
    sync_both(&mut r, &mut m, G_SND_IOP + 0x160, &vec![0u8; 0x1d0]);
    sync_both(&mut r, &mut m, G_SND_IOP + 0x32c, &0x0018_0000u32.to_le_bytes());
    sync_both(&mut r, &mut m, G_SIF_DMA_ID, &0u32.to_le_bytes());

    // 1. Sif_SendDma (normal & interrupt)
    for &in_intr in &[0i32, 1] {
        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x2de418, &[0x0100_1000, 0x0015_0000, 0x400, in_intr as u64]);
        libsnd_xfer::sif_send_dma(&mut m, &mut cb, 0x0100_1000, 0x0015_0000, 0x400, in_intr, SCRATCH);
        assert_eq!(cb.log, st.borrow().log, "Sif_SendDma(intr={in_intr})");
        assert_eq_range(&mut r, &m, G_SIF_DMA_ID, 4, "Sif_SendDma id");
    }

    // 2. SndDma_ToScratchpad & SndDma_FromScratchpad
    for &flags in &[0u32, 0x1_0000] {
        call_r(&mut r, 0x2de4c8, &[0x0100_2000, 0x100, 0x10, flags as u64]);
        libsnd_xfer::snd_dma_to_scratchpad(&mut m, 0x0100_2000, 0x100, 0x10, flags);
        assert_eq_range(&mut r, &m, 0x1000_d400, 0x90, "SndDma_ToScratchpad");

        call_r(&mut r, 0x2de548, &[0x200, 0x0100_3000, 0x20, flags as u64]);
        libsnd_xfer::snd_dma_from_scratchpad(&mut m, 0x200, 0x0100_3000, 0x20, flags);
        assert_eq_range(&mut r, &m, 0x1000_d000, 0x90, "SndDma_FromScratchpad");
    }

    // 3. SND_Upload (splits > 0x1000 into chunks, rounds up to 64B, kicks first) & SND_IsUploadDone & SndXfer_OnDone
    st.borrow_mut().log.clear();
    cb.log.clear();
    let orig_id = call_r(&mut r, 0x2dddc8, &[0, 0x0100_4000, 0x0002_0000, 0x2050]) as u32;
    let port_id = libsnd_xfer::snd_upload(&mut m, &mut cb, 0, 0x0100_4000, 0x0002_0000, 0x2050, SCRATCH);
    assert_eq!(port_id, orig_id, "SND_Upload id");
    assert_eq!(cb.log, st.borrow().log, "SND_Upload calls");
    assert_eq_range(&mut r, &m, G_SND_IOP + 0x160, 0x1d0, "SND_Upload xfer state");

    // Queue a higher-priority transfer (prio 20) while busy so OnDone picks it first!
    st.borrow_mut().log.clear();
    cb.log.clear();
    let hi_orig = call_r(&mut r, 0x2de108, &[0, 0x0100_8000, 0x0003_0000, 0x81, 20]) as u32;
    let hi_port = libsnd_xfer::xfer_queue(&mut m, &mut cb, 0, 0x0100_8000, 0x0003_0000, 0x81, 20, SCRATCH);
    assert_eq!(hi_port, hi_orig);
    assert_eq!(cb.log, st.borrow().log);

    // Direct IOP kind == 0x100 path in SndXfer_Queue
    st.borrow_mut().log.clear();
    cb.log.clear();
    let iop_orig = call_r(&mut r, 0x2de108, &[0x100, 0x0100_9000, 0x0014_0000, 0x70, 5]) as u32;
    let iop_port = libsnd_xfer::xfer_queue(&mut m, &mut cb, 0x100, 0x0100_9000, 0x0014_0000, 0x70, 5, SCRATCH);
    assert_eq!(iop_port, iop_orig);
    assert_eq!(cb.log, st.borrow().log);

    // Complete all queued items via SndXfer_OnDone and check SND_IsUploadDone at each step
    for done_id in [1u32, 4, 2, 3] {
        assert_eq!(
            libsnd_xfer::snd_is_upload_done(&m, done_id),
            call_r(&mut r, 0x2ddde8, &[done_id as u64])
        );
        st.borrow_mut().log.clear();
        cb.log.clear();
        call_r(&mut r, 0x2de3b8, &[done_id as u64]);
        libsnd_xfer::xfer_on_done(&mut m, &mut cb, done_id, SCRATCH);
        assert_eq!(cb.log, st.borrow().log, "SndXfer_OnDone({done_id}) calls");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0x160, 0x1d0, &format!("SndXfer_OnDone({done_id}) state"));
        assert_eq!(
            libsnd_xfer::snd_is_upload_done(&m, done_id),
            call_r(&mut r, 0x2ddde8, &[done_id as u64])
        );
    }
}

#[test]
fn spumem_and_voice_fx_suite() {
    let st = Rc::new(RefCell::new(RState::default()));
    let Some(mut r) = make_runner(st.clone()) else { return };
    let mut m = TriMem::new(&mut r);
    let mut cb = EnvCb::default();

    // Setup SPU allocator table
    let tbl = HEAP_BASE + 0x1000;
    sync_both(&mut r, &mut m, G_SND_MAX_SPU_BLOCKS, &8u16.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_IOP + 0xab8, &0u16.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_IOP + 0xabe, &0x7000u16.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND_IOP + 0xac0, &tbl.to_le_bytes());

    // SpuMem_SetRange (invalid low, invalid high, defaults -1/-1, custom range)
    for &(s_b, e_b) in &[
        (0x1000i32, 0x10_0000i32),
        (-1, 0x21_0000),
        (-1, -1),
        (0x6000, 0x10_0000),
    ] {
        let orig = call_r(&mut r, 0x2de920, &[s_b as i64 as u64, e_b as i64 as u64]);
        let port = libsnd_xfer::spumem_set_range(&mut m, s_b, e_b);
        assert_eq!(port, orig, "SpuMem_SetRange({s_b:#x},{e_b:#x})");
        assert_eq_range(&mut r, &m, G_SND_IOP + 0xab8, 12, "SpuMem_SetRange globals");
    }

    // SpuMem_GetLargestFree when empty
    let out_addr = HEAP_BASE + 0x200;
    let orig_lf = call_r(&mut r, 0x2de998, &[out_addr as u64]) as u32;
    let port_lf = libsnd_xfer::spumem_get_largest_free(&mut m, out_addr, SCRATCH);
    assert_eq!(port_lf, orig_lf);
    assert_eq_range(&mut r, &m, out_addr, 4, "GetLargestFree empty addr");

    // SpuMem_Alloc (IOP kind=0x100 + multiple SPU allocs, free middle, re-alloc into gap + fail too big)
    st.borrow_mut().log.clear();
    cb.log.clear();
    assert_eq!(
        libsnd_xfer::spumem_alloc(&mut m, &mut cb, 0x100, 0x200, SCRATCH),
        call_r(&mut r, 0x2de640, &[0x100, 0x200]) as u32
    );
    assert_eq!(
        libsnd_xfer::spumem_free(&mut m, &mut cb, 0x100, 0x0012_3400),
        call_r(&mut r, 0x2de848, &[0x100, 0x0012_3400])
    );
    assert_eq!(cb.log, st.borrow().log);

    let mut ptrs = Vec::new();
    for sz in [0x1000i32, 0x2000, 0x1500, 0x800] {
        let orig = call_r(&mut r, 0x2de640, &[0, sz as u64]) as u32;
        let port = libsnd_xfer::spumem_alloc(&mut m, &mut cb, 0, sz, SCRATCH);
        assert_eq!(port, orig, "SpuMem_Alloc({sz:#x})");
        ptrs.push(port);
        assert_eq_range(&mut r, &m, tbl, 32, "SpuMem_Alloc tbl");
    }
    // Free second block (creates a gap), check GetLargestFree, re-alloc into the gap, free missing (-8)
    assert_eq!(
        libsnd_xfer::spumem_free(&mut m, &mut cb, 0, ptrs[1]),
        call_r(&mut r, 0x2de848, &[0, ptrs[1] as u64])
    );
    assert_eq!(
        libsnd_xfer::spumem_free(&mut m, &mut cb, 0, 0x1234_5600),
        call_r(&mut r, 0x2de848, &[0, 0x1234_5600])
    );
    assert_eq!(
        libsnd_xfer::spumem_get_largest_free(&mut m, out_addr, SCRATCH),
        call_r(&mut r, 0x2de998, &[out_addr as u64]) as u32
    );
    assert_eq_range(&mut r, &m, out_addr, 4, "GetLargestFree with gap");

    let orig_gap = call_r(&mut r, 0x2de640, &[0, 0x1000]) as u32;
    let port_gap = libsnd_xfer::spumem_alloc(&mut m, &mut cb, 0, 0x1000, SCRATCH);
    assert_eq!(port_gap, orig_gap, "SpuMem_Alloc into gap");
    assert_eq_range(&mut r, &m, tbl, 32, "SpuMem_Alloc gap tbl");

    // SndVoice_AddFx 0x2deb38 & SndVoice_RemoveFx 0x2debf8 (non-soft voice vs soft voice with 2 channels)
    let voices = HEAP_BASE + 0x2000;
    sync_both(&mut r, &mut m, G_SND + 0x240, &voices.to_le_bytes());
    sync_both(&mut r, &mut m, G_SND + 0x2b, &[24, 24]); // hw voices = 48
    // Voice 0: non-soft (mask & 4 == 0)
    sync_both(&mut r, &mut m, voices + 0x24, &0x0008u16.to_le_bytes());
    // Voice 1: soft (mask & 4 != 0), 2 channels [48, 50] -> soft indices [0, 2]
    let v1 = voices + 0x88;
    sync_both(&mut r, &mut m, v1 + 4, &[48, 0, 50, 0]);
    sync_both(&mut r, &mut m, v1 + 0x23, &[2]);
    sync_both(&mut r, &mut m, v1 + 0x24, &0x0004u16.to_le_bytes());

    for v in [0i32, 1] {
        st.borrow_mut().log.clear();
        cb.log.clear();
        let oa = call_r(&mut r, 0x2deb38, &[v as u64, 0x0100_5000]);
        let pa = libsnd_xfer::snd_voice_add_fx(&mut m, &mut cb, v, 0x0100_5000);
        assert_eq!(pa, oa, "SndVoice_AddFx({v})");
        assert_eq!(cb.log, st.borrow().log);

        st.borrow_mut().log.clear();
        cb.log.clear();
        let or = call_r(&mut r, 0x2debf8, &[v as u64, 60]);
        let pr = libsnd_xfer::snd_voice_remove_fx(&mut m, &mut cb, v, 60);
        assert_eq!(pr, or, "SndVoice_RemoveFx({v})");
        assert_eq!(cb.log, st.borrow().log);
    }
}
