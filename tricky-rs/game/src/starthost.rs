//! The start screen hosted (board row E1k2b): `cStartScreenSingle` ([`crate::start_screen`], E1f) run on the
//! game's own bytes as `App_MainLoop` 0x17c6e8 runs the app's first module, over the virtual memory card
//! ([`crate::libmc`], E1k2a). Every function the screen calls is answered here by address with its port: the card
//! driver (`cPS2MemCard`, [`crate::memcard`]), the text box ([`crate::textbox`]), the font and the wide strings
//! ([`crate::fontdraw`], [`crate::font`], [`crate::wstr`]), the sprite sets ([`crate::spriteload`],
//! [`crate::hudsprites`]). What the screen draws is kept as a list ([`Draw`]) for the app to show; the renderer, the
//! pad and the files are the host's.
//!
//! The memory: one 32 MB block as the PS2's, the executable's segment at its address, the app's objects
//! (`gApp` 0x337c58: +0x24 the input, +0x50 the strings, +0x724 the renderer, +0x728 the sprite sets) in the arena
//! from 0x1000000, a heap after them and a stack at the top.

use std::collections::HashMap;

use crate::fe3dstate::{FeEnv, GAPP};
use crate::hudsprites::SpritesEnv;
use crate::libmc::VirtualCard;
use crate::libsnd_dsp::SndMem;
use crate::pf::Mem;
use crate::ps2f::F;
use crate::spriteload::SpriteEnv;
use crate::textbox::{TextBoxEnv, DRAWER};
use crate::{course_resolve as cr, fontdraw as fd, memcard as mc, start_screen as ss, textbox as tb};

/// The files the host reads (the disc's, by the game's path), and the archives the app's stage 1 mounts
pub type Files = Box<dyn HostFiles>;

/// The game's file system as the host has it: a file's bytes, whether a path opens, an archive mounted
/// (STANDIN: `tricky_data::big::Files`, the port of the game's file system, stands for its queue 0x2c7e38..0x2c9070)
pub trait HostFiles: Send + Sync {
    /// A file's bytes, unpacked (`File_LoadAndUnpack` 0x2c8938)
    fn load(&mut self, path: &str) -> Option<Vec<u8>>;
    /// `FileSys_Exists` 0x2c7e38: the path opens
    fn exists(&mut self, path: &str) -> bool {
        self.load(path).is_some()
    }
    /// `FileSys_MountBig` 0x2c8f50: the archive mounted (its directory read, first in the search order)
    fn mount(&mut self, path: &str) -> bool {
        self.exists(path)
    }
    /// `FileSys_UnmountBig` 0x2c8fc0: the archive taken out of the search order
    fn unmount(&mut self, _path: &str) -> bool {
        true
    }
}

impl<T: FnMut(&str) -> Option<Vec<u8>> + Send + Sync> HostFiles for T {
    fn load(&mut self, path: &str) -> Option<Vec<u8>> {
        self(path)
    }
}

impl HostFiles for tricky_data::big::Files {
    fn load(&mut self, path: &str) -> Option<Vec<u8>> {
        tricky_data::big::Files::load(self, path).ok().flatten()
    }
    fn exists(&mut self, path: &str) -> bool {
        self.open(path, true).is_some()
    }
    fn mount(&mut self, path: &str) -> bool {
        tricky_data::big::Files::mount(self, path).unwrap_or(false)
    }
    fn unmount(&mut self, path: &str) -> bool {
        tricky_data::big::Files::unmount(self, path)
    }
}

/// What the screen drew this frame, in the game's 640 × 480 screen. The colours are (r, g, b, a), 0..1.
#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    /// A quad: the texture's index in [`StartHost::textures`] (`u32::MAX` none), its corners as fractions of the
    /// texture (f16..f19 as the game passes them: v0, u0, u1, v1)
    Quad { sheet: u32, uv: [f32; 4], x: f32, y: f32, w: f32, h: f32, rgba: [f32; 4] },
    /// A string in the start screen's font (`data/fonts/menu.sfn` at 1.8 × 1.4), at its pen
    Text { text: String, x: f32, y: f32, scale: f32, rgba: [f32; 4] },
}

const RAM: u32 = 0x0200_0000;
const ARENA: u32 = 0x0100_0000;
/// `gApp`'s object (the word at 0x337c58 points here)
pub const APP: u32 = ARENA;
const INPUT: u32 = ARENA + 0x800;
const DEVICE: u32 = ARENA + 0x840;
const RENDERER: u32 = ARENA + 0x900;
/// The renderer's table (its +0x10): slot `off` calls `REND_BASE + off + 4` (no function of the game is up here)
const RVT: u32 = ARENA + 0xa00;
const REND_BASE: u32 = 0xf000_0000;
/// The sound object (`gAudio` 0x343050) and its table at +4: every slot `SOUND_FN`
const SOUND: u32 = ARENA + 0xe00;
const SOUND_VT: u32 = ARENA + 0xe40;
const SOUND_FN: u32 = 0xf100_0000;
const STRINGS: u32 = ARENA + 0xf00;
/// The execution manager `main` makes and its table: every slot `SOUND_FN` (nothing)
const EXEC: u32 = ARENA + 0x1700;
const EXEC_VT: u32 = ARENA + 0x1740;
const SETS: u32 = ARENA + 0x1000;
/// The game's heap (STANDIN: our place for it, below the stack; the game's starts past its own image)
const HEAP: u32 = ARENA + 0x10_0000;
const STACK_TOP: u32 = RAM - 0x1_0000;
const HEAP_END: u32 = STACK_TOP - 0x10_0000;
const NO_SHEET: u32 = u32::MAX;

/// Everything but the memory: the calls' answers
pub struct Env {
    card: VirtualCard,
    loc: Option<tricky_data::loc::LocFile>,
    files: Files,
    sp: u32,
    textures: Vec<String>,
    pending_name: Option<String>,
    draws: Vec<Draw>,
    sheet: u32,
    layer: u32,
    /// the async loads in flight (`AsyncFile_Load` 0x2c5e20): their files
    loads: HashMap<u32, Option<Vec<u8>>>,
    /// the loads' callbacks waiting for the next poll (`AsyncFile_SetCallback` 0x2c6070): the load, the function
    callbacks: Vec<(u32, u32)>,
    /// the files opened whole (`File_Open` 0x2c8018 for the animations' loader): their bytes, by our handle
    opened: HashMap<u32, Vec<u8>>,
    /// `Career_Start` 0x163358 was called (no career came from the card)
    career_started: bool,
    /// the archives mounted (`FileSys_MountBig` 0x2c8f50) and their paths by handle
    mounts: u32,
    mounted: HashMap<u32, String>,
    /// the functions called that the host does not answer (each once)
    pub unknown: Vec<u32>,
    /// for the tests against the game: the memory and the arguments at the first call of `trap`
    pub trap: u32,
    pub trapped: Option<(Mem, Vec<u32>)>,
    /// the kernel's semaphores made (`CreateSema` 0x3067e0): the last id handed out
    semas: u32,
    load_count: u32,
    /// the memory card manager run by [`crate::cardsave`] (`cMCOverlayManager`, its owner the front end's
    /// `cFEStateMCOverlay`), the buttons it is handed (its bits: 0x800 accept, 0x20 back, 0x20001 up, 0x40002 down)
    /// and its message for its state
    pub manager: u32,
    pub pad: u32,
    pub message: String,
    /// Snapshot of `cFEStateMCOverlay` vf54 0x2917b0 for the app's card save UI (row E1k2e)
    pub card_screen: crate::cardsave::CardScreen,
    /// the files the screen loaded (`File_LoadAlloc`), by the game's path: the sprite sets' textures are in them
    pub loaded: Vec<String>,
    /// the films the front end played (`cPS2VideoPlayer` vf1 0x2ba560), by the game's path, for the app to show
    pub films: Vec<String>,
}

/// The PS2's memory for a host: the executable `elf` (`SLUS_203.26`)'s segments at their addresses, `gApp`
/// (0x337c58) and its objects in the arena, `gAudio` (0x343050) answering nothing
pub fn boot(elf: &[u8]) -> Mem {
    let mut m = Mem { regions: vec![(0, vec![0; RAM as usize])] };
    // the ELF's segments at their addresses
    let r32 = |o: usize| elf.get(o..o + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
    let r16 = |o: usize| elf.get(o..o + 2).map_or(0, |b| u16::from_le_bytes(b.try_into().unwrap()) as u32);
    let (phoff, phn) = (r32(0x1c) as usize, r16(0x2c) as usize);
    for k in 0..phn {
        let p = phoff + 0x20 * k;
        if r32(p) != 1 {
            continue;
        }
        let (off, at, size) = (r32(p + 4) as usize, r32(p + 8), r32(p + 0x10) as usize);
        for (i, b) in elf.get(off..off + size).unwrap_or(&[]).iter().enumerate() {
            m.w8(at + i as u32, *b);
        }
    }
    m.w32(GAPP, APP);
    m.w32(APP + 0x24, INPUT);
    m.w32(INPUT + 0x14, 1);
    m.w32(APP + 0x50, STRINGS);
    m.w32(APP + 0x724, RENDERER);
    m.w32(APP + 0x728, SETS);
    m.w32(RENDERER + 0x10, RVT);
    for off in (0..0x400).step_by(8) {
        m.w32(RVT + off, 0);
        m.w32(RVT + off + 4, REND_BASE + off + 4);
    }
    m.w32(EXEC, EXEC_VT);
    for off in (0..0x40).step_by(8) {
        m.w32(EXEC_VT + off + 4, SOUND_FN);
    }
    m.w32(crate::game_main::SOUND, SOUND);
    m.w32(SOUND + 4, SOUND_VT);
    for off in (0..0x40).step_by(8) {
        m.w32(SOUND_VT + off + 4, SOUND_FN);
    }
    // the game's heap, as `Iop_RebootAndLoadModules` 0x182858 makes it: filled with 0xdeafc0de, then made the main
    // heap (`EAMem_InitMainHeap` 0x2cd798)
    let mut a = HEAP;
    while a < HEAP_END {
        m.w32(a, crate::boot::HEAP_FILL);
        a += 4;
    }
    crate::eamem::init_main_heap(&mut m, HEAP, HEAP_END - HEAP, 0);
    m
}

/// The start screen with its memory and its calls' answers
pub struct StartHost {
    pub m: Mem,
    pub env: Env,
    /// the screen (`StartScreenSingle_Create` 0x184318)
    pub screen: u32,
    done: bool,
    /// the front end the app's stage 1 made
    front_end: u32,
    /// the screen took the career from the card (its +0x3cb0, kept before it is destroyed)
    took_card: bool,
}

struct Snd<'a>(&'a mut Mem);
impl SndMem for Snd<'_> {
    fn r8(&self, a: u32) -> u8 {
        self.0.r8(a)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.0.w8(a, v)
    }
    fn pf(&mut self) -> Option<&mut Mem> {
        Some(self.0)
    }
}

fn rf(m: &Mem, a: u32) -> f32 {
    f32::from_bits(m.r32(a))
}

fn ascii(m: &Mem, mut a: u32) -> String {
    let mut s = String::new();
    while a != 0 && m.r8(a) != 0 {
        s.push(m.r8(a) as char);
        a += 1;
    }
    s
}

fn wide(m: &Mem, mut a: u32) -> String {
    let mut s = String::new();
    while a != 0 && m.r16(a) != 0 {
        s.push(char::from_u32(m.r16(a) as u32).unwrap_or('?'));
        a += 2;
    }
    s
}

fn put_ascii(m: &mut Mem, a: u32, s: &str) {
    for (k, b) in s.bytes().chain([0]).enumerate() {
        m.w8(a + k as u32, b);
    }
}

/// How many integer arguments a function the screen calls through [`FeEnv`] takes before its floats (f12..), for
/// the ones that take floats
fn int_args(f: u32) -> Option<usize> {
    Some(match f {
        0x1961f0 | 0x196070 | 0x1961e8 | 0x19b730 | 0x19bdf8 | 0x19b108 | 0x182040 => 1,
        0x19d0c0 | 0x19cf70 | 0x1fc178 | 0x14eed0 => 2,
        0x19dc78 | 0x19da30 => 3,
        _ => return None,
    })
}

/// What `Game_Main` 0x1820b0 does first: the C library's start-up (`__main` 0x2f44c0), the static constructors
fn run_main(m: &mut Mem, e: &mut Env) {
    crate::crt::main(m, e);
}

/// `App_Run` 0x17c570 up to its loop, as `main` hands it the app: `cApplication`'s constructor 0x17b748 (its two
/// fonts at +0x5c, +0x60), +4, +0xc and +0x20 cleared, the execution manager's +0x10, the app's start (vf1 0x17ba50:
/// the renderer, the fades at +0x72c, the lights' manager, the 200 sprite records at +0x728, the strings for region
/// 0, the career's and sound's starts, stage 0), the input (+0x24) and the first module (vf3 0x17bbd8 at stage 0:
/// the start screen, stage 1 next). STANDIN: the execution manager (`EXEC`, every slot nothing) for `main`'s, and the
/// input (`INPUT`, the host's pad at `DEVICE`) for `Input_Init` 0x17a420's
fn run_app(m: &mut Mem, e: &mut Env) -> u32 {
    use crate::app;
    app::app_ctor(m, e, APP, EXEC);
    for at in [4u32, 0xc, 0x20] {
        m.w32(APP + at, 0);
    }
    let ex = m.r32(APP + 0x28);
    e.vcall(m, ex, 0x10);
    app::app_start(m, e, APP);
    m.w32(APP + 0x24, INPUT);
    m.w32(INPUT + 0x14, 1);
    app::next_module(m, e, APP)
}

impl StartHost {
    /// The screen made on the executable `elf` (`SLUS_203.26`), the language's strings, the files and the card's
    /// folder; then entered and started as `App_MainLoop` does the first module (its +0x10, then +0x28)
    pub fn new(elf: &[u8], loc: Option<tricky_data::loc::LocFile>, files: Files, card: impl Into<std::path::PathBuf>) -> Self {
        let mut m = boot(elf);
        let mut env = Env::new(loc, files, card);
        run_main(&mut m, &mut env);
        let screen = run_app(&mut m, &mut env);
        env.vcall(&mut m, screen, 0x10);
        env.vcall(&mut m, screen, 0x28);
        StartHost { m, env, screen, done: false, front_end: 0, took_card: false }
    }

    /// What `App_MainLoop` 0x17c6e8 does once the start screen agrees to leave: the screen destroyed (its +8 with 3:
    /// `cStartScreen::~cStartScreen` 0x1859b8, its text box and font, then freed), `gApp` +0 cleared, and the next
    /// module taken from `cApplication` vf3 0x17bbd8 at stage 1: the archives opened (`App_OpenBigFiles` 0x17bdf8)
    /// and the front end made (`cFE3D::cFE3D` 0x263280 with 1); stage 3 next
    fn stage_one(&mut self) {
        let (m, e, s) = (&mut self.m, &mut self.env, self.screen);
        self.took_card = m.r32(s + 0x3cb0) != 0;
        let vt = m.r32(s);
        let me = s.wrapping_add(m.r16(vt + 8) as i16 as u32);
        let f = m.r32(vt + 0xc);
        e.game(m, f, &[me, 3], &[]);
        m.w32(APP, 0);
        self.front_end = crate::app::next_module(m, e, APP);
        m.w32(APP, self.front_end);
    }

    /// The front end the app's stage 1 made (`cFE3D`, 0x130 bytes), 0 before
    pub fn front_end(&self) -> u32 {
        self.front_end
    }

    /// The app's stage (`gApp` +0x73c): 1 while the start screen runs, 3 after stage 1
    pub fn stage(&self) -> u32 {
        self.m.r32(APP + 0x73c)
    }

    /// The career's first start (its +0x3260 1, from `cFE3D::cFE3D` 0x263280 with 1): the front end's start
    /// (`cFE3D` vf4 0x2637a0) plays the boot films
    pub fn first_start(&self) -> bool {
        self.m.r32(crate::game_main::CAREER + 0x3260) == 1
    }

    /// One frame of `App_MainLoop` with the pad's buttons (the game's bits) last frame and now: the module is
    /// asked to leave (+0x18: the next module, `cFirstLoad`, is always ready here); else its update (+0x30) and
    /// draw (+0x38). Whether the screen has left.
    pub fn frame(&mut self, prev: u32, now: u32) -> bool {
        if self.done {
            return true;
        }
        let (m, e, s) = (&mut self.m, &mut self.env, self.screen);
        m.w32(DEVICE + 0xc, prev);
        m.w32(DEVICE + 0x10, now);
        e.draws.clear();
        if e.vcall(m, s, 0x18) != 0 {
            self.done = true;
            self.stage_one();
            return true;
        }
        e.draws.clear();
        e.vcall(m, s, 0x30);
        e.vcall(m, s, 0x38);
        false
    }

    /// What the screen drew in its last frame
    pub fn draws(&self) -> &[Draw] {
        &self.env.draws
    }

    /// The textures the screen's sprites use, by their shape's name in their file (`data/textures/fe_1.ssh`)
    pub fn textures(&self) -> &[String] {
        &self.env.textures
    }

    /// The screen's state (+0x3cc4)
    pub fn state(&self) -> u32 {
        self.m.r32(self.screen + 0x3cc4)
    }

    /// The career's saved part (`Career` +8, 0x27d4 bytes) when the screen took it from the card (+0x3cb0), else
    /// `None` (then `Career_Start` 0x163358 started a new one)
    pub fn loaded_career(&self) -> Option<Vec<u8>> {
        let took = if self.done { self.took_card } else { self.m.r32(self.screen + 0x3cb0) != 0 };
        (took && !self.env.career_started)
            .then(|| (0..ss::BLOCK_SIZE).map(|k| self.m.r8(crate::game_main::CAREER + 8 + k)).collect())
    }
}

/// The thread the start host runs the game's calls on: the main one (the kernel's `GetThreadId` 0x3066d0)
const MAIN_THREAD: u32 = 1;

impl Env {
    /// The calls' answers with the language's strings, the files and the card's folder
    pub fn new(loc: Option<tricky_data::loc::LocFile>, files: Files, card: impl Into<std::path::PathBuf>) -> Self {
        Env {
            card: VirtualCard::new(card),
            loc,
            files,
            sp: STACK_TOP,
            textures: Vec::new(),
            pending_name: None,
            draws: Vec::new(),
            sheet: NO_SHEET,
            layer: 0,
            loads: HashMap::new(),
            callbacks: Vec::new(),
            opened: HashMap::new(),
            career_started: false,
            mounts: 0,
            mounted: HashMap::new(),
            unknown: Vec::new(),
            trap: 0,
            trapped: None,
            semas: 0,
            load_count: 0,
            loaded: Vec::new(),
            films: Vec::new(),
            manager: 0,
            pad: 0,
            message: String::new(),
            card_screen: crate::cardsave::CardScreen::default(),
        }
    }

    /// Look up a localized string by id from `AMERICAN.LOC` (empty if missing)
    pub(crate) fn loc_text(&self, id: u32) -> String {
        self.loc.as_ref().and_then(|l| l.get(id)).unwrap_or_default()
    }

    /// Read the memory card manager's message for its current state (`MemCardUI_SetMessage` 0x1d2fe8)
    pub(crate) fn read_manager_message(&mut self, m: &mut Mem, o: u32) -> String {
        let saved_sp = self.sp;
        let buf = self.stack(0x400);
        crate::eamem::set(m, buf, 0, 0x400);
        mc::memcard_ui_set_message(m, self, o, buf, 0x200);
        let s = wide(m, buf);
        self.sp = saved_sp;
        s
    }

    /// Virtual call on a memory card object (`card` whose vtable pointer is at `+0`, slot at `vt + off + 4`)
    pub(crate) fn card_vcall(&mut self, m: &mut Mem, card: u32, off: u32, args: &[u32]) -> u32 {
        if card == 0 {
            return 0;
        }
        let vt = m.r32(card);
        if vt == 0 {
            return 0;
        }
        let adj = m.r16(vt.wrapping_add(off)) as i16 as u32;
        let f = m.r32(vt.wrapping_add(off + 4));
        let mut a = Vec::with_capacity(args.len() + 1);
        a.push(card.wrapping_add(adj));
        a.extend_from_slice(args);
        self.game(m, f, &a, &[])
    }

    /// Call a card virtual that writes a wide string into a stack buffer at argument index `buf_arg`
    pub(crate) fn read_card_wide(&mut self, m: &mut Mem, card: u32, off: u32, args: &[u32], buf_arg: usize) -> String {
        let saved_sp = self.sp;
        let buf = self.stack(0x200);
        crate::eamem::set(m, buf, 0, 0x200);
        let mut a = args.to_vec();
        a[buf_arg] = buf;
        self.card_vcall(m, card, off, &a);
        let s = wide(m, buf);
        self.sp = saved_sp;
        s
    }

    /// A virtual call on `obj` (its table at +0)
    pub fn vcall(&mut self, m: &mut Mem, obj: u32, off: u32) -> u32 {
        let vt = m.r32(obj);
        let me = obj.wrapping_add(m.r16(vt + off) as i16 as u32);
        let f = m.r32(vt + off + 4);
        self.game(m, f, &[me], &[])
    }

    /// The loads' callbacks waiting (`AsyncFile_SetCallback` 0x2c6070), run in order with their load
    pub fn poll(&mut self, m: &mut Mem) {
        for (h, f) in std::mem::take(&mut self.callbacks) {
            self.game(m, f, &[h], &[]);
        }
    }

    /// A call the host does not answer, noted once
    fn note_unknown(&mut self, f: u32) {
        if !self.unknown.contains(&f) {
            eprintln!("start screen: {f:#x} not answered");
            self.unknown.push(f);
        }
    }

    /// `n` bytes of the stack (freed when the call that took them returns)
    pub fn stack(&mut self, n: u32) -> u32 {
        self.sp = (self.sp - n) & !0xf;
        self.sp
    }

    /// `EAMem_Alloc` 0x2ccf70(name, size, flags) on the game's heap; running out stops the host
    pub(crate) fn alloc_named(m: &mut Mem, name: u32, n: u32, flags: u32) -> u32 {
        crate::eamem::alloc(m, name, n, flags, &mut |_, _, size, _, _| panic!("start screen host: out of heap ({size:#x} bytes)"))
    }

    /// `n` bytes of the game's heap for the host's own use (files, strings, tables the hosted calls make)
    pub(crate) fn alloc(&mut self, m: &mut Mem, n: u32) -> u32 {
        Self::alloc_named(m, 0, n, 0)
    }

    /// A file put in the heap: its address (0 for none)
    fn file(&mut self, m: &mut Mem, bytes: Option<&[u8]>) -> u32 {
        let Some(b) = bytes else { return 0 };
        let p = self.alloc(m, b.len() as u32);
        for (k, v) in b.iter().enumerate() {
            m.w8(p + k as u32, *v);
        }
        p
    }

    fn colour(m: &Mem, c: u32) -> [f32; 4] {
        [rf(m, c + 4), rf(m, c + 8), rf(m, c + 0xc), rf(m, c)]
    }

    /// The renderer's function at slot `off + 4` (`a[0]` the renderer)
    fn renderer(&mut self, m: &Mem, slot: u32, a: &[u32]) -> u32 {
        if slot == 0x154 {
            self.pending_name = Some(ascii(m, a.get(2).copied().unwrap_or(0)));
        }
        let x = |k: usize| a.get(k).copied().unwrap_or(0);
        match slot {
            // the display's width and height
            0x5c => 640,
            0x64 => 480,
            // ready to draw, the frame drawn
            0x74 | 0x7c => 1,
            // a shape made a texture (the shape, its name): its index
            0x154 => {
                self.textures.push(self.pending_name.take().unwrap_or_default());
                (self.textures.len() - 1) as u32
            }
            0x1d4 => {
                self.layer = x(1);
                0
            }
            0x1dc => self.layer,
            0x1f4 => {
                self.sheet = x(1);
                0
            }
            _ => 0,
        }
    }

    /// `cPS2GraphicsMan` vf1 0x1dbad8(r), the start. STANDIN: only its texture manager (+0x47c: 0x80 bytes, filled
    /// with 0xdeadc0de, `TexMan_Init` 0x1c0cd8), which the effects loader and the sprites read; the rest of it is the
    /// GS's (its buffers, the VIF / VU / DMA resets, its thread and handlers, the display mode)
    fn renderer_start(&mut self, m: &mut Mem, r: u32) -> u32 {
        let tm = Self::alloc_named(m, crate::rendertail::STR_TEX_MAN, 0x80, 0);
        crate::eamem::set(m, tm, 0xdead_c0de, 0x80);
        m.w32(r + 0x47c, tm);
        crate::texman::init(m, self, tm);
        0
    }

    /// `Font_ParseSfn` 0x19c858(font, path, flag) (`hud_eamem_x3t_check::font_parse_sfn`): +0 the flag, the file
    /// loaded (`File_LoadAlloc`, flags 0x10 without the flag) and its glyphs parsed into a table of the heap, the
    /// scales 1
    fn font_parse_sfn(&mut self, m: &mut Mem, font: u32, path: u32, flag: u32) {
        m.w32(font, flag);
        let name = ascii(m, path);
        let sfn = self.files.load(&name).unwrap_or_default();
        let count = if sfn.len() > 0xc { u16::from_le_bytes([sfn[0xa], sfn[0xb]]) as u32 } else { 0 };
        let table = self.alloc(m, 12 * count.max(1));
        crate::font::parse_glyphs(m, font, &sfn, 0, 0, table);
        m.w32(font + 0x1c, 0x3f80_0000);
        m.w32(font + 0x18, 0x3f80_0000);
    }

    /// `sprintf` 0x2fca28 (newlib's) for the `%s` and `%d` the screen and the card use; the arguments from a2 on
    fn sprintf(m: &mut Mem, dst: u32, fmt: u32, args: &[u32]) -> u32 {
        let f = ascii(m, fmt);
        let (mut s, mut k, mut it) = (String::new(), 0, f.chars());
        while let Some(c) = it.next() {
            if c != '%' {
                s.push(c);
                continue;
            }
            let arg = args.get(k).copied().unwrap_or(0);
            // a `0` flag and a width (`"%04d"`, the save's number)
            let mut spec = String::new();
            let mut c = it.next();
            while let Some(d) = c.filter(|d| d.is_ascii_digit()) {
                spec.push(d);
                c = it.next();
            }
            let width: usize = spec.parse().unwrap_or(0);
            let pad = |v: String, zero: bool| if v.len() >= width { v } else if zero { "0".repeat(width - v.len()) + &v } else { " ".repeat(width - v.len()) + &v };
            match c {
                Some('s') => s += &pad(ascii(m, arg), false),
                Some('d') => s += &pad((arg as i32).to_string(), spec.starts_with('0')),
                Some('%') => {
                    s.push('%');
                    continue;
                }
                Some(c) => s.push(c),
                None => break,
            }
            k += 1;
        }
        put_ascii(m, dst, &s);
        s.len() as u32
    }

    /// The wide formatter (`WStr_VFormat` 0x2c48e8) over the arguments from a2, spilled to 8-byte slots as
    /// `WStr_Format` 0x17ce38 does
    fn wformat(&mut self, m: &mut Mem, dst: u32, fmt: u32, args: &[u32]) -> u32 {
        let slots = self.stack(0x40);
        for k in 0..6 {
            let v = args.get(k).copied().unwrap_or(0);
            m.w32(slots + 8 * k as u32, v);
            m.w32(slots + 8 * k as u32 + 4, if (v as i32) < 0 { u32::MAX } else { 0 });
        }
        crate::wstr::vformat(m, dst, fmt, slots)
    }

    /// The career's bytes (`gCareer` 0x32b390) through `f` with the sound object (`gAudio` 0x343050) as the
    /// profile's sound settings see it: its volumes and music effect asked first (the calls answer as the game's
    /// would, in the order `Profile_SyncAudioSettings` 0x161928 makes them), its speech level read (+0x383c), its
    /// sets made after in the order the port made them; none without a sound object
    fn with_career_audio(
        &mut self,
        m: &mut Mem,
        f: impl FnOnce(&mut crate::career::Career, Option<&mut dyn crate::career::AudioSettings>),
    ) {
        let mut c = crate::career::Career::read(m);
        let snd = m.r32(0x343050);
        if snd == 0 {
            f(&mut c, None);
            c.write(m);
            return;
        }
        let mut a = AudioCalls::default();
        for (ch, v) in a.vol.iter_mut().enumerate().take(3) {
            *v = f32::from_bits(self.game(m, 0x211f20, &[snd, ch as u32], &[]));
        }
        a.speech = f32::from_bits(m.r32(snd + 0x383c));
        for (ch, v) in a.vol.iter_mut().enumerate().skip(3) {
            *v = f32::from_bits(self.game(m, 0x211f20, &[snd, ch as u32], &[]));
        }
        a.mode = self.game(m, 0x21e688, &[snd], &[]);
        f(&mut c, Some(&mut a));
        c.write(m);
        for (func, args, fl) in a.sets {
            let args: Vec<u32> = args
                .iter()
                .map(|&w| if w == SND_SELF { snd } else { w })
                .collect();
            self.game(m, func, &args, &fl);
        }
    }

    /// Every function the screen and what it calls reach, by address
    pub(crate) fn game(&mut self, m: &mut Mem, f: u32, a: &[u32], fl: &[F]) -> u32 {
        if f == self.trap && self.trapped.is_none() {
            self.trapped = Some((m.clone(), a.to_vec()));
        }
        let saved = self.sp;
        let r = self.dispatch(m, f, a, fl);
        self.sp = saved;
        r
    }

    fn dispatch(&mut self, m: &mut Mem, f: u32, a: &[u32], fl: &[F]) -> u32 {
        let x = |k: usize| a.get(k).copied().unwrap_or(0);
        let g = |k: usize| fl.get(k).copied().unwrap_or(F(0.0));
        if f >= REND_BASE {
            return match f - REND_BASE {
                _ if f == SOUND_FN => 0,
                0x14 => self.renderer_start(m, x(0)),
                slot => self.renderer(m, slot, a),
            };
        }
        if let Some(r) = self.card.call(m, f, a) {
            return r;
        }
        if let Some(r) = cr::answer(m, self, f, a, g(0).0) {
            return r;
        }
        let floats: Vec<f32> = fl.iter().map(|v| v.0).collect();
        if let Some(r) = crate::trigscript::answer(m, self, f, a, &floats) {
            return r;
        }
        match f {
            // the start screen's own (`cStartScreenSingle`, its table 0x387950)
            0x182d08 => ss::enter(m, self, x(0)),
            0x182ed0 => {
                let buf = self.stack(0x10);
                return ss::leave(m, self, x(0), buf);
            }
            0x1843f8 => return ss::running(m, x(0)),
            0x1845a0 => {
                let buf = self.stack(0x10);
                ss::single_start(m, self, x(0), buf);
            }
            0x1845e0 => {
                let buf = self.stack(0x70);
                ss::single_frame(m, self, x(0), buf);
            }
            0x185410 => {
                let buf = self.stack(0x10);
                return ss::single_draw(m, self, x(0), buf);
            }
            0x185430 => {
                let buf = self.stack(0x600);
                ss::single_message(m, self, x(0), buf);
            }
            0x183538 => {
                let buf = self.stack(0x10);
                ss::draw_box(m, self, x(0), x(1), x(2), x(3), buf);
            }
            0x1843a0 | 0x184578 => {}
            0x184450 | 0x1859b8 => ss::screen_dtor(m, self, x(0), x(1)),
            0x14f390 => crate::render_x3_check::text_box_destruct(&mut Snd(m), self, x(0), x(1)),
            ss::INPUT_DEVICE => return DEVICE,
            // the app's stage 0 and 1 (`cApplication` vf3 0x17bbd8)
            crate::app::START_SCREEN => return ss::create(m, self),
            crate::app::OPEN_BIG_FILES => crate::game_helpers::open_big_files(m, self, x(0)),
            crate::app::FRONT_END_CTOR => return crate::fe_manager::fe_ctor(m, self, x(0), x(1)),
            crate::game_helpers::BIGS_INIT => crate::asyncbig::clear_table(m, self),
            crate::asyncbig::MEMSET => crate::eamem::set(m, x(0), x(1), x(2)),
            // a file's test (`FileSys_Exists` 0x2c7e38) and open (`FileSys_OpenSync` 0x2c9018): whether it opens
            crate::game_helpers::FILE_EXISTS | crate::asyncbig::FS_OPEN_SYNC => return self.files.exists(&ascii(m, x(0))) as u32,
            // the archive's handle: its number in the mount order, from 1 (STANDIN: the host's, see `HostFiles`)
            crate::game_helpers::BIG_OPEN => {
                let path = ascii(m, x(0));
                let ok = self.files.mount(&path);
                self.mounts += ok as u32;
                if ok {
                    self.mounted.insert(self.mounts, path);
                }
                m.w32(x(3), if ok { self.mounts } else { 0 });
                return ok as u32;
            }
            crate::asyncbig::FS_UNMOUNT_BIG => {
                let Some(path) = self.mounted.remove(&x(0)) else { return 0 };
                return self.files.unmount(&path) as u32;
            }
            // the front end's set-up (`cFE3D::cFE3D` 0x263280): its lists, the lesson's animation block, the
            // career's player count
            crate::fe_manager::setup::LIST_CTOR => return crate::fe_helpers::init(m, x(0)),
            crate::fe_manager::setup::LESSON_INIT => crate::animdata::init(m, self, x(0), x(1)),
            crate::fe_manager::setup::TWO_PLAYERS => {
                let mut c = crate::career::Career::default();
                let n = c.bytes.len() as u32;
                c.bytes = (0..n).map(|k| m.r8(crate::game_main::CAREER + k)).collect();
                return c.count_profiles();
            }
            // the front end's module virtuals (`cFE3D`, table 0x3a90c0)
            0x263b30 => {
                let buf = self.stack(0x100);
                crate::fe_manager::fe_init(m, self, x(0), buf);
            }
            0x2637a0 => crate::fe_manager::fe_start(m, self, x(0)),
            // vf1's steps 6 and 7 (row E1k2g3): the fog, the sprites' dummy textures, the riders' archives and their
            // loader, the characters and the camera
            crate::fe_manager::init::FOG_CTOR => {
                return crate::fog::manager_construct(m, self, x(0), x(1))
            }
            crate::fe_manager::init::DUMMY_TEXTURES => {
                crate::spriteload::dummy_textures(m, self, x(0))
            }
            crate::fe_manager::init::MEMBIG_CTOR => {
                return crate::memorybig::construct(m, self, x(0))
            }
            0x23ca08 => crate::memorybig::destruct(m, self, x(0), x(1)),
            0x23ca70 => crate::memorybig::vf1(m, self, x(0), x(1), x(2)),
            0x23caa0 => crate::memorybig::vf2(m, self, x(0)),
            // the rest of the archives' virtuals (`cMemoryBigFile` 0x23c9d0.., `cAsyncBigFile` 0x23bd10.., row
            // E1k2h1: the riders' files read through them); `sp` the stack pointer on entry
            // STANDIN: the start host runs one thread, the game's main one (the kernel's `GetThreadId` 0x3066d0 gives
            // it 1), and its semaphores never block, for the kernel's own
            0x2cf4d0 => crate::eamem::rec_mutex_lock(m, x(0), MAIN_THREAD, &mut |_, _| {}),
            0x2cf550 => {
                crate::eamem::rec_mutex_unlock(m, x(0));
            }
            0x3066d0 => return MAIN_THREAD,
            0x2cbdc0 => return crate::memorybig::big_lookup(m, x(0), x(1), x(2), x(3), x(4)),
            crate::asyncbig::COMPRESS_UNPACKED_SIZE => return crate::shapelib::unpacked_size(m, x(0)),
            crate::asyncbig::COMPRESS_DECODE => return crate::shapelib::decode(m, x(0), x(1)),
            crate::asyncbig::EAMEM_GET_SIZE => return crate::eamem::get_size(m, x(0)),
            0x23ca50 => crate::memorybig::vf7(m, x(1), x(2)),
            0x23cad8 => crate::memorybig::vf10(m, self, x(1)),
            0x23cb70 => crate::memorybig::vf6(),
            0x23cb78 => return crate::memorybig::vf11(),
            0x23cb80 => {
                let sp = self.stack(0x100) + 0x100;
                return crate::memorybig::vf12(m, self, x(0), x(1), x(2), sp);
            }
            0x23cdb8 => {
                let sp = self.stack(0x100) + 0x100;
                return crate::memorybig::vf13(m, self, x(0), x(1), x(2), sp);
            }
            0x23bea8 => crate::asyncbig::vf4(),
            0x23d080 => return crate::asyncbig::vf5(m, x(0)),
            0x23beb0 => {
                let sp = self.stack(0x100) + 0x100;
                crate::asyncbig::finish_read(m, self, x(0), sp);
            }
            0x23bf18 => crate::asyncbig::complete_request(m, self, x(0), x(1), x(2)),
            0x23c010 => return crate::asyncbig::vf8(m, self, x(1), x(2)),
            0x23c050 => crate::asyncbig::vf9(m, self, x(1)),
            0x23c088 => crate::asyncbig::vf6(m, self, x(0)),
            0x23c190 => crate::asyncbig::vf7(m, x(1), x(2)),
            0x23c1d0 => return crate::asyncbig::vf14(m),
            0x23c210 => {
                let sp = self.stack(0x200) + 0x200;
                return crate::asyncbig::vf15(m, self, x(0), x(1), x(2), x(3), x(4), sp);
            }
            0x23c370 => return crate::asyncbig::vf11(m, x(1)),
            0x23c398 => return crate::asyncbig::vf12(m, self, x(1), x(2)),
            0x23c5c0 => return crate::asyncbig::vf13(m, self, x(1), x(2), x(3)),
            0x23c8d0 => crate::asyncbig::vf10(m, self, x(0), x(1)),
            crate::fe_manager::init::BDR_INIT => return crate::bdrload::init(m, x(0)),
            crate::fe_manager::init::BDR_MODE => crate::bdrload::set_mode(m, x(0), x(1)),
            crate::fe_manager::init::BDR_MANAGERS => {
                crate::bdrload::set_managers(m, x(0), x(1), x(2), x(3))
            }
            crate::fe_manager::init::CHAR_INIT => {
                let buf = self.stack(0xd0);
                return crate::fe_scene::character_init(m, self, x(0), x(1), buf);
            }
            // the characters: the players' riders (`Career_AssignPlayerRider` 0x1635b8, on the career's bytes), the
            // rider object and its skin's memory, its outfit's parts, the request's end, the choice restored
            0x1635b8 => {
                let (mut c, cheats) = (
                    crate::career::Career::read(m),
                    crate::cheats::Cheats::read(m),
                );
                c.assign_player_rider(x(1) as i32, x(2) as i32, x(3) as i32, &cheats);
                c.write(m);
            }
            crate::boarder_obj::CTOR => return crate::boarder_obj::construct(m, self, x(0)),
            crate::boarder_obj::INIT_SKIN_MEM => {
                crate::boarder_obj::init_skin_mem(m, self, x(0), x(1))
            }
            crate::bdrload::LOAD_RIDER => crate::bdrload::load_rider(m, self, x(1), x(2)),
            0x202478 => crate::bdrload::base_destruct(m, self, x(0), x(1)),
            0x267b18 => {
                let (c, cheats) = (
                    crate::career::Career::read(m),
                    crate::cheats::Cheats::read(m),
                );
                let mut look = crate::fe_character::Look::read(m, x(0));
                look.restore_choice(&c, x(1) as i8, &cheats);
                look.write(m, x(0));
            }
            // the camera's animation frame: cleared (`AnimFrame_Clear` 0x1cb150), its type node (0x17d048), the shot's
            // name hashed (`Name_Hash` 0x240ed8) and found in the course (`Course_FindCamAnimByHash` 0x255150)
            crate::camera_rest::ANIM_FRAME_CLEAR => crate::snapshot::anim_frame_clear(m, x(0)),
            crate::camera_rest::TYPE_OBJ_NODE_NEW => {
                crate::bxlist::type_node_new(m, x(0), x(1), x(2))
            }
            crate::camera_rest::NAME_HASH => return crate::animdata::name_hash(m, x(0)),
            // `cCameraNode::EvalFrame` 0x148550(o) (its last virtual, the table's +0x64): a jump to `cCamAnimFrame::vf1`
            // 0x1cb768 → `cAnimFrame::vf1` 0x1cb300, the frame (+0x1c) at the node's time (+0x14)
            0x148550 => {
                let t = rf(m, x(0) + 0x14);
                crate::small_sys_x3r_check::c_anim_frame_vf1_1cb300(&mut Snd(m), x(0) + 0x1c, t);
            }
            crate::camera_rest::FIND_CAM_ANIM => {
                return crate::course_lookup::find(
                    m,
                    x(0),
                    crate::course_lookup::Hash::CamAnim,
                    x(1),
                );
            }
            // the shot set on a camera animation (`CamAnim_SetShot` 0x148350); a camera node destroyed
            // (`cCameraNode::~cCameraNode` 0x148478, `CameraNodeState_Destruct` 0x149448)
            crate::fe_scene::CAM_SET_SHOT => crate::camera_rest::cam_anim_set_shot(m, self, x(0), x(1)),
            0x148478 => crate::camera_misc::node_destruct(m, self, x(0), x(1)),
            0x149448 => crate::camera_misc::node_state_destruct(m, self, x(0), x(1)),
            0x1cba40 => crate::camera_misc::anim_frame_dtor(m, self, x(0), x(1)),
            0x17ddc0 => crate::controllers::bx_type_obj_node_dtor(m, self, x(0), x(1)),
            crate::fe_scene::CAM_FRAME_CREATE => {
                return crate::camera_rest::cam_anim_frame_create(m, self, x(0), x(1), x(2))
            }
            // the front end's drawn list (row E1k2g3a): `List_PushBack` 0x2ac140, `FE3D_AddWidget` 0x2abc68, and
            // `cFE3DThing` vf3 0x2accf8 / vf4 0x2accf0 (its +0x10 / +0x14 set)
            0x2ac140 => crate::fe_helpers::push_back(m, x(0), x(1)),
            // the rest of the list helpers (row E1k2g4)
            0x2abf10 => return crate::fe_helpers::is_sentinel(m, x(0)),
            0x2abec0 => return crate::fe_helpers::index(m, x(0)),
            0x2abf80 => return crate::fe_helpers::node_vf2(m, self, x(0), x(1)),
            0x2ac160 => crate::fe_helpers::reset(m, x(0)),
            0x2ac018 => return crate::fe_helpers::first(m, x(0)),
            0x2ac030 => return crate::fe_helpers::last(m, x(0)),
            0x2ac0c0 => return crate::fe_helpers::find_by_id(m, x(0), x(1)),
            0x2ac120 => crate::fe_helpers::push_front(m, x(0), x(1)),
            0x2ac178 => crate::fe_helpers::delete_all(m, self, x(0)),
            0x2ac1e8 => return crate::fe_helpers::count(m, x(0)),
            0x2ac348 => crate::fe_helpers::tween_start(m, x(0), x(1), x(2)),
            0x2ac3b0 => crate::fe_helpers::tween(m, x(0), x(1), x(2), x(3), x(4)),
            0x2afb30 => {
                let buf = self.stack(0x60);
                crate::fe_wentry::entry_layout(m, self, x(0), buf);
            }
            0x2abc68 => return crate::fe_wbar::add_widget(m, self, x(0), x(1)),
            0x2accf8 => crate::fe_wgroup::thing_set(m, x(0), 0x10, x(1)),
            0x2accf0 => crate::fe_wgroup::thing_set(m, x(0), 0x14, x(1)),
            // vf1's steps 8 to 10 (row E1k2g4): the models bound to the world's instances
            // (`FE3DGeometry_BindInstance` 0x269a70, `FE3DGeometry_GetPos` 0x269ad0, `FE3DNode_RefreshModel` 0x269be8,
            // `cFE3DGeometry::~cFE3DGeometry` 0x26cc40), the scene's sound (`cFE3DSound::cFE3DSound` 0x2702e0), the
            // fade (`FE3DTransition_Start` 0x1ff648) and the title (`cFE3DStateTitle::cFE3DStateTitle` 0x293390)
            0x269a70 => crate::fe_scene::bind_instance(m, self, x(0), x(1)),
            0x269ad0 => crate::fe_scene::geometry_pos(m, x(0), x(1)),
            0x269be8 => crate::fe_scene::thing_set_param(m, self, x(0), x(1), x(2)),
            // the flip's message (the front end's ports hand f12 on as the third word)
            0x1433d8 => crate::trigscript::tex_flip_node_on_message(m, self, x(0), x(1), f32::from_bits(x(2))),
            0x26cc40 => crate::fe_misc::anim_dtor(m, self, x(0), crate::fe_manager::init::GEOM_VT, x(1)),
            0x2702e0 => return crate::fe_sound::ctor(m, self, x(0), x(1)),
            0x293390 => return crate::fe_title::construct(m, self, x(0)),
            // the fade in on the career's mode 16 (the ports hand f12..f14 on after the words)
            0x1ff648 => {
                let t = |k: usize| f32::from_bits(x(k));
                crate::fe_transition::start(m, x(0), [t(3), t(4), t(5)], x(1), x(2));
            }
            0x2550c8 => return crate::course_lookup::find(m, x(0), crate::course_lookup::Hash::Instance, x(1)),
            0x2acd10 => crate::fe_wgroup::thing_dtor(m, self, x(0), x(1)),
            0x2715c8 => return crate::fe_misc::state_ctor(m, self, x(0)),
            0x270b18 => crate::fe_sound::vf34(m, self),
            0x293528 => {
                let buf = self.stack(0x20);
                crate::fe_title::build(m, self, x(0), buf);
            }
            // the title's screen (row E1k2g4): its widgets, its help bar and its layout
            0x2abf38 => crate::fe_helpers::unlink(m, x(0)),
            0x26d3b8 => return crate::fe_menu::menu_ctor(m, self, x(0), x(1), x(2), x(3), x(4), x(5)),
            0x274108 => {
                let buf = self.stack(0x10);
                crate::fe_builders::build_menu(m, self, x(0), x(1), buf);
            }
            0x2763f0 => crate::fe_helpers::add_widget(m, self, x(0), x(1)),
            0x2b1138 => return crate::fe_widget::text_construct(m, self, x(0), x(1), x(2), x(3)),
            0x2acb20 => {
                let buf = self.stack(0x10);
                crate::fe_helpers::place(m, self, x(0), x(1), buf);
            }
            0x2719c0 => {
                let buf = self.stack(0x30);
                crate::fe_builders::build_help_bar(m, self, x(0), x(1), x(2), buf);
            }
            0x2718f0 => crate::fe_helpers::set_buttons(m, self, x(0), x(1)),
            0x271848 => return crate::fe_helpers::find_button(m, x(0), x(1)),
            0x2742e8 => {
                let buf = self.stack(0x50);
                crate::fe_builders::layout(m, self, x(0), buf);
            }
            // the widgets' calls the title's screen makes (row E1k2g4)
            0x2ad988 => crate::fe_widget::update_colour(m, self, x(0)),
            0x2ada28 => crate::fe_widget::set_flag(m, self, x(0), 0xa4, x(1)),
            0x2ad828 => crate::fe_widget::vf38(m, x(0), x(1)),
            0x2b14e0 => crate::fe_widget::text_size(m, self, x(0), x(1)),
            0x2b15e8 => crate::fe_widget::text_set_id(m, self, x(0), x(1)),
            0x2acc80 => crate::fe_wgroup::thing_vf9(m, x(0), x(1)),
            0x2acaf8 => {
                let buf = self.stack(0x10);
                crate::fe_wgroup::thing_vf13(m, x(0), x(1), buf);
            }
            0x2af0b8 => crate::fe_wentry::entry_set_colour(m, self, x(0), 0x60, 0x50, x(1)),
            0x2ae230 => {
                let buf = self.stack(0x40);
                crate::fe_wbar::button_layout_2(m, self, x(0), x(1), x(2), buf);
            }
            0x26d658 => return crate::fe_menu::menu_add(m, self, x(0), x(1)),
            0x26d660 => {
                let buf = self.stack(0x60);
                crate::fe_menu::layout(m, self, x(0), buf);
            }
            0x26efd8 => {
                let buf = self.stack(0x20);
                crate::fe_menu::menu_size(m, self, x(0), x(1), buf);
            }
            0x26f5c0 => {
                let buf = self.stack(0x20);
                crate::fe_menu::menu_move(m, self, x(0), x(1), buf);
            }
            0x2b5ef0 => {
                let buf = self.stack(0x40);
                crate::fe_wlist::list_layout(m, self, x(0), buf);
            }
            0x2b6720 => {
                let buf = self.stack(0x20);
                crate::fe_wlist::list_move(m, self, x(0), x(1), buf);
            }
            0x2ac048 => return crate::fe_helpers::nth(m, x(0), x(1)),
            0x275468 => crate::fe_misc::set_focused(m, self, x(0), x(1)),
            0x2747b0 => crate::fe3dstate::hide(m, self, x(0)),
            0x2ad7d0 => {} // `cFE3DWidget` vf39: nothing
            0x2ad838 => crate::fe_widget::vf37(m, x(0), x(1)),
            0x2b1340 => crate::fe_widget::text_vf39(m, self, x(0)),
            0x2af8c0 => {
                let buf = self.stack(0x20);
                crate::fe_wentry::entry_size(m, self, x(0), x(1), buf);
            }
            0x26f2a0 => {
                let buf = self.stack(0x30);
                return crate::fe_menu::format_op_apply(m, self, x(0), x(1), buf);
            }
            0x2af360 => crate::fe_wentry::entry_set_word(m, self, x(0), 0x14, 0x28, x(1)),
            0x26f4d0 => crate::fe_menu::menu_set_chosen(m, self, x(0), x(1)),
            0x2699e8 => return crate::fe_wgroup::offset_op_apply(m, self, x(0), x(1)),
            // `cListFE3DUpdateOp` vf1 0x2693c0(op, child): the child's update (+0x68)
            0x2693c0 => return crate::fe_wgroup::op_plain(m, self, 0x68, x(1)),
            f if crate::fe_menu::OPERATOR_DTORS.contains(&f) => crate::fe_menu::operator_dtor(m, self, x(0), x(1)),
            0x2afe48 => crate::fe_wentry::entry_move(m, self, x(0), x(1)),
            0x2ada30 => crate::fe_widget::set_flag(m, self, x(0), 0xa0, x(1)),
            0x2758c0 => crate::fe3dstate::vf22(m, self, x(1), x(2)),
            // the front end's start (`cFE3D` vf4 0x2637a0, row E1k2h1): the characters' riders loaded through the
            // front end's async rider loader (`cAsyncBdrLoad`, `bdrload`)
            0x266320 => {
                let b = self.stack(0x10);
                crate::fe_scene::load_rider_async(m, self, x(0), b);
            }
            0x2663e8 => return crate::fe_scene::has_model(m, x(0)),
            0x266df8 => {
                let b = self.stack(0xc0);
                crate::fe_scene::character_update(m, self, x(0), b);
            }
            0x2661e8 => crate::fe_scene::set_pose(m, x(0), x(1)),
            0x116a68 => crate::boarder_obj::set_rider_info(m, x(0), x(1), x(2)),
            0x16b1d0 => return crate::career::board_word_at(m, x(1), x(2)),
            0x16b1f8 => return crate::career::outfit_word_at(m, x(1), x(2), 0),
            0x16b248 => return crate::career::outfit_word_at(m, x(1), x(2), 1),
            0x16b220 => return crate::career::outfit_word_at(m, x(1), x(2), 2),
            0x16b270 => return crate::career::outfit_word_at(m, x(1), x(2), 3),
            0x201a38 => crate::bdrload::fe_request(m, x(0)),
            0x201ad8 => crate::bdrload::fe_board_request(m, x(0)),
            0x201e68 => {
                let sp = self.stack(0xb0);
                return crate::bdrload::request(m, self, x(0), x(1), x(2), x(3), sp);
            }
            0x201d30 => return crate::bdrload::is_slot_ready(m, self, x(0), x(1)),
            0x2021f8 => crate::bdrload::bind_textures(m, self, x(0), x(1)),
            crate::fe_scene::ANIM_PLAYING => return crate::animctl::at_end(m, x(0), x(1)) as u32,
            crate::fe_scene::ANIM_PLAY => return crate::animctl::play_clip(m, self, x(0), x(1), x(2), x(3)),
            // the time step in f12 (`fe_scene` hands it as the second word)
            crate::fe_scene::ANIM_SPEED => {
                let dt = if fl.is_empty() { F(f32::from_bits(x(1))) } else { g(0) };
                crate::animctl::update_layers(m, self, x(0), dt)
            }
            crate::fe_scene::ANIM_STEP => crate::animctl::flush_ended(m, self, x(0)),
            crate::fe_scene::ANIM_STOP => crate::animctl::reset(m, self, x(0)),
            crate::animctl::BLEND_POSE => crate::animpose::blend_pose(m, x(0)),
            0x2abb58 => return crate::fe_wbar::state_set_name(m, self, x(0), x(1)),
            0x2ab910 => crate::fe_wbar::video_vf11(),
            0x2aba70 => crate::fe_video::set_start_word(m, x(0), x(1)),
            0x2ab9f8 => crate::fe_video::activate(m, self),
            0x2aba30 => crate::fe_video::deactivate(m, self),
            crate::fe3dstate::STACK_PUSH => crate::fe_helpers::push(m, self, x(0), x(1)),
            // the front end's frame (`cFE3D` vf5 0x265398): the fades, the films, the cheats, the drawn list, the
            // sound bank's lists, the screens' close
            0x1fece8 => crate::fe_transition::update(m, self, x(0)),
            0x2001f8 => crate::videoman::update(m, self, x(0)),
            0x26cf60 => crate::cheats::update_on(m, self, x(0)),
            crate::cheats::PAD_CONNECTED => return crate::fe_helpers::pad_connected(m, self, x(0)),
            crate::cheats::RUMBLE_PAD => crate::cheats::rumble_on_mem(m, self, x(0)),
            0x26ff88 => {
                let buf = self.stack(0x10);
                crate::fe_misc::update_all(m, self, x(0), buf)
            }
            0x17d950 => crate::bxlist::update_all(m, self, x(0), x(1)),
            0x275ac8 => crate::fe_helpers::stack_close(m, self, x(0)),
            // STANDIN: the sound system's tick (`Audio_InGameUpdate` 0x20ee58): nothing, the start host's sound system
            // being its stand-in (row E1k2g3b)
            0x20ee58 => {}
            // the scene's nodes' updates: the texture flips, the camera nodes, the emitters; the fog manager's vf1 0x1c9d50
            // does nothing
            0x1430b8 => crate::trigscript::tex_flip_node_update(m, self, x(0)),
            0x1484c8 => crate::camera_misc::node_update(m, self, x(0)),
            0x147e60 => crate::controllers::emitter_node_update(m, self, x(0)),
            0x1c9d50 => {}
            // the particles' tick (`ParticleNode_Update` 0x1d8b20, the record's 84 words)
            0x1d8b20 => {
                let mut ps: Vec<u32> = (0..84).map(|k| m.r32(x(0) + 4 * k)).collect();
                crate::emitter::node_update(&mut ps);
                for (k, v) in ps.iter().enumerate() {
                    m.w32(x(0) + 4 * k as u32, *v);
                }
            }
            // the front end's widgets' updates: the combined camera's inner camera, a group's children, a thing's +0x48
            0x26b450 => crate::fe_scene::combined_inner(m, self, x(0), 0x68),
            0x2abe60 => {
                let ev = self.stack(0x10);
                crate::fe_helpers::group_vf12(m, self, x(0), ev)
            }
            0x2acbb8 => crate::fe_wgroup::thing_vf12(m, self, x(0)),
            0x2acca8 => crate::fe_wgroup::thing_nothing(),
            0x26b2b0 => crate::fe_scene::scripted_update(m, self, x(0)),
            0x26a370 => crate::fe_scene::anim_rotate_update(m, x(0)),
            0x2b5a30 => crate::fe_wlist::list_update(m, self, x(0)),
            0x26eb98 => {
                let op = self.stack(0x10);
                crate::fe_menu::menu_update(m, self, x(0), op)
            }
            0x2ab860 => crate::fe_video::update(m, self, x(0)),
            0x2ab918 => crate::fe_video::vf12(m, self, x(0)),
            crate::fe_video::STACK_POP_TOP => return crate::fe_helpers::pop(m, self, x(0)),
            0x2abb60 => return crate::fe_wbar::state_dtor(m, self, x(0), crate::fe_wbar::VIDEO_VTABLE, x(1)),
            0x2abbc0 => return crate::fe_wbar::video_vf13(),
            crate::fe_wbar::STATE_DTOR => crate::fe_misc::state_base_dtor(m, self, x(0), x(1)),
            crate::fe_misc::STATE_VF12 => crate::fe3dstate::vf12(m, self, x(0)),
            0x2ac6b8 => crate::fe_wgroup::group_dtor(m, self, x(0), x(1)),
            // the screens: the title's `Activate` (0x293938), the state's update (`cFE3DState::Update` 0x275148), the
            // screens' numbers (their vf13), destructors and small virtuals (`fe_misc`)
            0x293938 => crate::fe_title::activate(m, self, x(0)),
            0x293a58 => crate::fe_title::deactivate(m, self, x(0)),
            0x262438 => crate::fe_scene::title_set_camera_and_music(m, self),
            0x271868 => return crate::fe_helpers::has_player(m, x(0), x(1)),
            0x265af8 => return crate::fe_manager::pads_rule(m),
            0x274c78 => crate::fe3dstate::update_transition(m, self, x(0)),
            0x26b4b8 => crate::fe_scene::combined_inner(m, self, x(0), 0xe8),
            crate::fe_scene::CAMERA_SET_MODE => return crate::fe_scene::set_mode(m, self, x(0), x(1)),
            0x270958 => crate::fe_sound::vf18(m, self, x(1), g(0), false),
            0x2709b8 => crate::fe_sound::vf18(m, self, x(1), g(0), true),
            0x2764a8 => crate::fe3dstate::vf6(m, x(0)),
            0x293ad8 => crate::fe_title::vf19(m, self),
            0x26c4f0 => return crate::fe_misc::camera_scripted_vf28(m, x(0)),
            crate::fe_scene::PLAY_SHOT => return crate::fe_misc::camera_play_shot(m, self, x(0), x(1)),
            crate::fe_misc::CAMERA_SHOT => {
                let buf = self.stack(0x20);
                crate::fe_scene::scripted_set_shot(m, self, x(0), x(1), buf)
            }
            0x270378 => crate::fe_sound::vf1(m, self, x(1), g(0)),
            0x275148 => {
                let buf = self.stack(0x10);
                crate::fe3dstate::update(m, self, x(0), buf)
            }
            _ if crate::fe_misc::SCREEN_NUMBERS.iter().any(|p| p.0 == f) => {
                return crate::fe_misc::SCREEN_NUMBERS.iter().find(|p| p.0 == f).unwrap().1
            }
            _ if crate::fe_misc::STATE_DTORS.iter().any(|p| p.0 == f) => {
                let vt = crate::fe_misc::STATE_DTORS.iter().find(|p| p.0 == f).unwrap().1;
                return crate::fe_wbar::state_dtor(m, self, x(0), vt, x(1));
            }
            _ if crate::fe_misc::NOTHINGS.contains(&f) || crate::fe_misc::ZEROS.contains(&f) => return 0,
            _ if crate::fe_misc::ONES.contains(&f) => return 1,
            0x2b30d8 => crate::fe_wentry::entry_update(m, self, x(0)),
            // STANDIN: no input frames are queued (`InputRecorder_Playback` 0x17a740 answers none): the host's pad is set
            // once a frame (`StartHost::frame`), for the game's input ring (`inputring`); a film's skip is the app's
            0x17a740 => return 0,
            // the riders' animations: a clip's animation (`AnimClip_ResolveAnmIndex` 0x15ada8, a `Rand_Game` draw for a
            // clip of variants), its tree (`SkelAnim_CreateTree` 0x158dc0), the clip's sound hook (`Sfx_OnClipPlay`
            // 0x235778 does nothing)
            crate::animctl::RESOLVE => {
                let (clip, rider) = (x(0), x(1));
                let r = if m.r32(0x325fac + 0x1c * clip) == 3 { self.game(m, 0x23d4d8, &[], &[]) } else { 0 };
                let stats_3c = if m.r32(0x325fac + 0x1c * clip) == 1 { m.r32(m.r32(rider + 0x464) + 0x3c) as i32 } else { 0 };
                let class = m.r32(rider + 0x420);
                return crate::aictl::resolve_anm_index(&|a| m.r32(a), clip, class, stats_3c, &mut || r);
            }
            0x158dc0 => return crate::animhost::skel_anim_create_tree(m, self, x(0), x(1)),
            crate::animctl::CLIP_STARTED => {}
            // the random streams (`Rand_Fx` 0x23d4a8, `Rand_Game` 0x23d4d8; 0x345e58, 0x345e70)
            0x23d4a8 | 0x23d4d8 => {
                let mut r = crate::rand::Streams::read(m);
                let v = if f == 0x23d4a8 { r.fx() } else { r.game() };
                r.write(m);
                return v;
            }
            // the film screens' player (`cPS2VideoPlayer`): made (`PS2VideoPlayer_Create` 0x2b9fd8, `PS2VideoPlayer_Init`
            // 0x2ba098), its input poll (vf2 0x2ba9f8), finished (vf4 0x2baaf8), skipped (vf5 0x2bab00), destroyed
            // (0x2ba190, `cVideoPlayer::~cVideoPlayer` 0x2bab58)
            0x2b9fd8 => return crate::render_x3m_check::ps2_video_player_create(&mut Snd(m), self),
            0x2ba098 => {
                let sp = self.stack(0x10);
                return crate::rendertail::ps2_video_player_init(m, self, x(0), sp);
            }
            0x2ba9f8 => crate::rendertail::ps2_video_player_poll_input(m, self, x(0)),
            0x2baaf8 => return crate::rendertail::ps2_video_player_vf4(m, x(0)),
            0x2bab00 => return crate::rendertail::ps2_video_player_vf5(m, x(0)),
            0x2ba190 => {
                let sp = self.stack(0x10);
                crate::rendertail::ps2_video_player_dtor(m, self, x(0), x(1), sp)
            }
            0x2bab58 => crate::videoman::player_dtor(m, self, x(0), x(1)),
            // STANDIN: `cPS2VideoPlayer` vf1 0x2ba560 plays the whole film before it returns (the stream, the MPEG
            // decode, the sound, vf2's skip and vf3's frames until +0x10); the host keeps the film's name for the app's
            // movie player (`src/movie.rs`) and leaves the player as the game's leaves it, played to the end
            // (`rendertail::ps2_video_player_play`: +8 0, +0xc the skip word, +0x14 0, then +0x10 1)
            0x2ba560 => {
                let p = x(0);
                m.w32(p + 8, 0);
                m.w32(p + 0x10, 0);
                m.w32(p + 0x14, 0);
                m.w32(p + 0xc, x(2));
                self.films.push(ascii(m, x(1)));
                m.w32(p + 0x10, 1);
            }
            crate::fe_wgroup::LIST_APPLY => return crate::fe_wgroup::list_apply(m, self, x(0), x(1)),
            crate::bdrload::BUILD_SKIN => {
                let sp = self.stack(0x100);
                crate::bdrload::build_skin(m, self, x(0), x(1), sp);
            }
            crate::bdrload::RESET_ANIM => {
                m.w32(x(0) + 0x46e4, x(0));
                crate::animctl::reset(m, self, x(0) + 0x46c0);
            }
            crate::bdrload::MPF_OPEN => crate::render_x3m_check::mpf_file_open(&mut Snd(m), x(0), x(1)),
            crate::bdrload::MPF_ADD_PART => crate::bdrload::mpf_add_part(m, self, x(0), x(1), x(2)),
            crate::bdrload::ADD_PART => crate::bdrload::add_part(m, self, x(1), x(2), x(3)),
            crate::bdrload::ALLOC_LODS => crate::riderskin::alloc_lods(m, x(0), x(1)),
            crate::bdrload::ALLOC_PARTS => crate::skinpart::alloc_parts(m, x(0), x(1)),
            crate::bdrload::LOD_ADD_PART => crate::skinpart::lod_add_part(m, self, x(0), x(1), x(2)),
            crate::bdrload::RESOLVE_NAMES => crate::riderskin::resolve_names(m, self, x(0), x(1)),
            crate::bdrload::RESOLVE_MATERIALS => crate::riderskin::resolve_materials(m, self, x(0), x(1)),
            crate::bdrload::REGISTER_SHAPES => crate::bdrload::register_shapes(m, self, x(0), x(1)),
            crate::bdrload::REBIND_SHAPES => crate::bdrload::rebind_shapes(m, self, x(0), x(1)),
            crate::bdrload::SHADOW_TEXTURE => crate::shadow::alloc_texture(m, self, x(0)),
            crate::bdrload::SKIN_BIND => crate::riderskin::bind(m, x(0), x(1), g(0)),
            crate::bdrload::SKIN_SCALE => crate::riderskin::scale(m, x(0), g(0)),
            0x2fb2b4 => return crate::libc::memcpy(m, x(0), x(1), x(2)),
            0x2fd008 => return crate::libc::strcmp(m, x(0), x(1)) as u32,
            crate::bdrload::STRNICMP => return crate::libc::strnicmp(m, x(0), x(1), x(2)) as u32,
            0x201c20 => crate::bdrload::free_slot(m, self, x(0), x(1)),
            // the widgets' tweens, colours, flags and events (`fe_widget`)
            0x2ac288 => {
                let b = self.stack(0x10);
                crate::fe_widget::thing_start_from_current(m, x(0), b);
            }
            0x2ad250 => {
                let b = self.stack(0x10);
                crate::fe_widget::vf5(m, self, x(0), b);
            }
            0x2ad2c0 => crate::fe_widget::vf7(m, self, x(0)),
            0x2ad380 => {
                let b = self.stack(0x10);
                crate::fe_widget::vf8(m, self, x(0), b);
            }
            0x2ad7d8 => return crate::fe_widget::vf15(),
            0x2ad7e0 => return crate::fe_widget::owner(m, x(0)),
            0x2ad848 => {
                let b = self.stack(0x10);
                crate::fe_widget::vf36(m, self, x(0), x(1), x(2), b);
            }
            0x2ad960 | 0x2ad938 | 0x2ad910 | 0x2ad8e8 => {
                let at = match f {
                    0x2ad960 => 0xac,
                    0x2ad938 => 0xbc,
                    0x2ad910 => 0xcc,
                    _ => 0xdc,
                };
                crate::fe_widget::set_colour_set(m, x(0), at, x(1));
            }
            0x2ada20 => crate::fe_widget::set_flag(m, self, x(0), 0xa8, x(1)),
            0x2ada38 => return crate::fe_widget::flag(m, x(0), 0xa8),
            0x2ada40 => return crate::fe_widget::flag(m, x(0), 0xa4),
            0x2ada48 => return crate::fe_widget::flag(m, x(0), 0xa0),
            0x2ada50 => return crate::fe_widget::flag(m, x(0), 0xf0),
            0x2ada58 => crate::fe_widget::post_event(m, self, x(0), x(1), x(2)),
            0x2adaa0 => return crate::fe_widget::vf28(),
            0x2adaa8 => return crate::fe_widget::destroy(m, self, x(0), x(1)),
            0x2b1328 => return crate::fe_widget::text_destroy(m, self, x(0), x(1)),
            0x2b14b8 => crate::fe_widget::text_vf12(m, self, x(0)),
            0x2b15d0 => crate::fe_widget::text_set_wide(m, x(0), x(1)),
            0x2b1638 => crate::fe_widget::text_set_narrow(m, x(0), x(1)),
            0x2b4a28 => return crate::fe_widget::text_vf43(),
            crate::fe_manager::init::CAMERA_CTOR => {
                let buf = self.stack(0x20);
                return crate::fe_scene::combined_ctor(m, self, x(0), buf);
            }

            0x265398 => crate::fe_manager::update(m, self, x(0)),
            // the app's start (`cApplication` vf1 0x17ba50)
            0x17ba50 => crate::app::app_start(m, self, x(0)),
            crate::app::BIG_INIT => return crate::asyncbig::archive_init(m, self, x(0)),
            crate::app::FADES_CTOR => return crate::fe_transition::construct(m, x(0)),
            crate::app::LOC_FOR_REGION => crate::game_helpers::loc_load_for_region(m, self, x(0), x(1)),
            crate::app::FILE_SIZE => return self.files.load(&ascii(m, x(0))).map_or(0, |b| b.len() as u32),
            crate::game_helpers::STRINGS_LOAD => {
                let b = self.files.load(&ascii(m, x(0))).unwrap_or_default();
                let n = (b.len() as u32).min(x(2));
                for k in 0..n {
                    m.w8(x(1) + k, b[k as usize]);
                }
                return n;
            }
            // the game's graphics manager (`PS2GraphicsMan_Create` 0x1dba58: 0x1da0 bytes of the heap,
            // `cPS2GraphicsMan::cPS2GraphicsMan` 0x1ea0c0). STANDIN: its table (+0x10) the host's (`RVT`, which
            // records the draws), for the game's drawing on the GS
            crate::app::RENDERER_NEW => {
                let r = crate::render_x3m_check::ps2_graphics_man_create(&mut Snd(m), self);
                m.w32(r + 0x10, RVT);
                return r;
            }
            0x1ea0c0 => return crate::rendertail::ps2_graphics_man_ctor(m, x(0)),
            // the front end's start (`cFE3D` vf1 0x263b30), step 3: the block pool, the world lists, the players'
            // pads, the animations, the effects' textures, the lens effects and the videos
            crate::fe_manager::init::BLOCKS_INIT => crate::mempool::init(m, x(0), x(1) as i32, x(2), &mut |_, _, size, _, _| {
                panic!("start screen host: out of heap ({size:#x} bytes)")
            }),
            crate::fe_manager::init::LISTS_INIT => crate::bxlist::init(m, self, x(0), x(1)),
            crate::fe_manager::init::PAD_WORD => crate::fe_helpers::set_pad_word(m, self, x(0), x(1)),
            crate::fe_manager::init::ANIM_OPEN => crate::animload::open_big(m, self, x(0), x(1), x(2) != 0, x(3), x(4) as i32),
            crate::app::EFFECTS_CTOR => return crate::game_x3s_check::effects_loader_load_textures(&mut Snd(m), self, x(0)),
            crate::fe_manager::init::LENS_FX => return crate::ps2lensfx::create(m, self, x(0), x(1)),
            crate::fe_manager::init::VIDEO_CTOR => return crate::videoman::new(m, self, x(0)),
            crate::fe_manager::init::VIDEO_ADD => return crate::videoman::add_stream(m, self, x(0), x(1), x(2)),
            0x1cbbc8 => return crate::lensfx::construct(m, self, x(0), x(1)),
            0x17cf50 | 0x17cf98 => crate::bxlist::node_new(m, x(0), x(1)),
            0x2c6e48 => return crate::strm::calc_mem_size(x(0), x(1), x(2)),
            0x2c6e70 => return crate::strm::create(m, self, x(0), x(1), x(2), x(3), x(4)),
            // step 4: the front end's archive opened for the course's render data, closed and deleted
            0x23bc28 => return crate::asyncbig::archive_open(m, self, x(0), x(1), x(2)),
            0x23bcc0 => return crate::asyncbig::archive_close(m, self, x(0)),
            0x23bb98 => crate::asyncbig::archive_delete(m, self, x(0), x(1)),
            // the hardware's: the DMA channel (`sceDmaGetChan` 0x2e5838) and the VU0 chain on it
            // (`App_SendVu0InitChain` 0x2575b8); `Debug_Printf` 0x23d5d0
            crate::app::WORLD_NEW | crate::app::WORLD_INIT | crate::app::PRINT => {}
            // the display's wait (`Sys_RunPollTasks` 0x2ced00: the host's frame is the wait), where the game's
            // poll tasks run the file system: the loads' callbacks waiting run
            crate::app::VSYNC_WAIT => self.poll(m),
            // STANDIN: the host's loads (`AsyncFile_Load` 0x2c5e20 above) are read at once; a load's callback
            // (`AsyncFile_SetCallback` 0x2c6070) runs at the next poll (`Sys_RunPollTasks` 0x2ced00), for the
            // file system's thread finishing the read later (`asyncfile::set_callback`; row E1k2h1a)
            0x2c6070 => self.callbacks.push((x(0), x(1))),
            // a lock (`Mutex_Init` 0x2cea98): the host runs one thread
            crate::strm::MUTEX_INIT => {}
            // the lights' manager (`PS2LightMan_Create` 0x1db9f0, `cLightMan::cLightMan` 0x1ce0f0); its virtuals
            // vf1..vf9 (0x1ea200..0x1ea238) do nothing (vf1 answers 0)
            crate::app::LIGHTS_NEW => return crate::render_x3m_check::ps2_light_man_create(&mut Snd(m), self),
            0x1ce0f0 => return crate::lights::light_man_construct(m, x(0)),
            0x1ea200 | 0x1ea208 | 0x1ea210 | 0x1ea218 | 0x1ea220 | 0x1ea228 | 0x1ea230 | 0x1ea238 => {}
            // the static constructors hosted: the world's (0x260ea8) and the sky's (0x185f90); the world and its
            // resolver (`cCourseResolve` 0x25ece8, `cCourseResolve_PS2` 0x2555a8, `cCourseResolve_Common` 0x2521e8,
            // its vf1 / vf3 and `Reset`)
            0x260ea8 => crate::courseload::static_init_world(m, self),
            0x185f90 => crate::sky::static_construct(m, self),
            // and the ones that only set constants: the header's vectors (`statics`), the colour records and tables
            f if crate::statics::HEADER_INITS.iter().any(|h| h.0 == f) => {
                let base = crate::statics::HEADER_INITS.iter().find(|h| h.0 == f).unwrap().1;
                crate::statics::init_header_vectors(m, base);
            }
            f if crate::statics::WIDE_INITS.iter().any(|h| h.0 == f) => {
                let (_, base, layout) = *crate::statics::WIDE_INITS.iter().find(|h| h.0 == f).unwrap();
                crate::statics::init_wide(m, base, layout);
            }
            f if crate::statics::BLOCK_INITS.iter().any(|h| h.0 == f) => {
                let (_, base, parts) = *crate::statics::BLOCK_INITS.iter().find(|h| h.0 == f).unwrap();
                crate::statics::init_blocks(m, base, parts);
            }
            0x10af18 => crate::statics::static_init_ground_motion(m),
            // and the six that also build objects (`statics::OBJECT_INITS`): the widgets' event record, the two
            // cameras, the race scene and its index, the career, the animation bank
            0x26d260 => crate::statics::static_init_cheat_codes(m),
            0x178e40 => crate::statics::static_init_camera2(m, self),
            0x177c60 => crate::statics::static_init_cam(m, self),
            0x169d58 => crate::statics::static_init_race_scene(m),
            0x167180 => crate::statics::static_init_career(m),
            0x15a990 => crate::statics::static_init_anim_layer(m, self),
            // the animation bank's archive (`cAsyncBigFile::cAsyncBigFile` 0x23bd10) and the lock the first one makes
            // (`RecMutex_Create` 0x2cf468) on a semaphore of the kernel's (`CreateSema` 0x3067e0: the host hands out
            // ids in order)
            crate::animdata::BIG_CTOR => return crate::asyncbig::construct(m, self, x(0)),
            // its virtuals vf1 0x23be90 and vf2 0x23bea0 (`AnimData_Reset` calls it once the archive is made): nothing
            crate::aiobj::ARCHIVE_OPEN => crate::asyncbig::vf1(),
            crate::animdata::BIG_RESET => crate::asyncbig::vf2(),
            crate::asyncbig::MUTEX_CREATE => {
                let sp = self.stack(0x30);
                return crate::eamem::rec_mutex_create(m, sp, &mut |m, p| self.game(m, crate::boot::CREATE_SEMA, &[p], &[]));
            }
            crate::boot::CREATE_SEMA => {
                self.semas += 1;
                return self.semas;
            }
            // `StaticInit_PS2FogVolume` 0x1cad38: a hundred empty constructions, a loop that stores nothing
            0x1cad38 => {}
            0x2b64b8 => crate::fe_wlist::static_init(m),
            0x268c38 => crate::fe_scene::scene_colours_init(m),
            0x265b10 => crate::fe_manager::set_lights(m),
            0x24ff58 => crate::loadscreen::static_init(m),
            0x23d5f8 => crate::memcard::static_init_memcard(m),
            0x20cdb0 => crate::banksys::static_init(m),
            0x208540 => crate::bdrload::static_init_bdr_load(m),
            0x1db640 => crate::bezier::static_init(m),
            0x1c9a18 => crate::snowfall::static_init(m),
            0x1c7c58 => crate::sky::node_static_init(m),
            0x1bd898 => crate::nextevent::help_static_init(m),
            0x18de60 => crate::dmdraw::static_init(m),
            0x188310 => crate::dmmenus::static_init(m),
            0x186a00 => crate::boot::video_static_init(m),
            0x1858c0 => crate::start_screen::static_init(m),
            0x1843a8 => crate::start_screen::reset_record(m),
            0x2bac00 => crate::videoman::static_init_video_player(m, self),
            // gcc's `__register_frame_info_table` 0x2f86d8: the host unwinds nothing (no C++ exceptions are thrown)
            crate::videoman::REGISTER_FRAME_INFO_TABLE => {}
            crate::courseload::COURSE_RESOLVE_CTOR => return crate::course_dma::construct(m, self, x(0)),
            crate::course_dma::RESOLVE_PS2_CONSTRUCT => return crate::course_resolve::construct_ps2(m, self, x(0)),
            0x2521e8 => return crate::course_resolve::construct(m, self, x(0)),
            0x252278 | 0x2522b8 => crate::course_resolve::vf1(m, self, x(0)),
            0x2522a0 => crate::course_resolve::reset(m, x(0)),
            // the world's resolve (`cCourseResolve_Common::Resolve` 0x252350, its frame 0x4e60 bytes); its steps are
            // answered by `course_resolve::answer` above
            0x252350 => {
                let top = self.sp;
                self.stack(0x4e60);
                return cr::resolve(m, self, x(0), x(1), x(2), top);
            }
            // the course's render data (`Course_LoadRenderData` 0x25edf0, its 0x400 bytes of names on the stack) and
            // what it calls: the patch cache (`CollCache_Init` 0x251ef8), the specular textures' shapes
            // (`Shape_FindByName` 0x2c2528), the sky's layers (`Sky_InitLayers` 0x1859c0), the UV scrollers
            // (`UVScroll_ClearRegistry` 0x149a88)
            crate::fe_manager::init::COURSE_LOAD => {
                let buf = self.stack(0x400);
                crate::courseload::load_render_data(m, self, x(0), x(1), buf);
            }
            // the `.ssf` (`Course_LoadSphereTrees` 0x25f598, its frame 0xb0 bytes) and what it calls: the trees'
            // constructor (0x239ba8) and load (`SphTree_Load` 0x239340, its frame 0x50), the trees' cache made
            // (`SphereTreeCache_Init` 0x238af0) and destroyed (0x23b520) on the loader's frame
            crate::sphload::LOAD_SPHERE_TREES => {
                let sp = self.stack(crate::sphload::FRAME);
                crate::sphload::load_sphere_trees(m, self, x(0), x(1), sp);
            }
            crate::sphload::SPHERE_TREE_CTOR => return crate::sphload::sphere_tree_construct(m, x(0)),
            crate::sphload::SPH_TREE_LOAD => {
                let sp = self.stack(crate::sphload::LOAD_FRAME);
                return crate::sphload::sph_tree_load(m, self, x(0), x(1), x(2), sp);
            }
            crate::sphload::CACHE_INIT => {
                let (na, da, nb, db) = (x(1) as i32, x(2) as i32, x(3) as i32, x(4) as i32);
                crate::rendertail::sphere_tree_cache_init(m, self, x(0), na, da, nb, db);
            }
            crate::sphload::CACHE_DTOR => crate::rendertail::sphere_tree_buf_cache_dtor(m, self, x(0), x(1)),
            // the models' DMA when the resolve gave 0 (`CourseDma_TryResolveModels` 0x255df0), the textures' and the
            // lightmaps' remaps (0x2606f8, frame 0x60; 0x260898, frame 0x80) on the `.ssh`'s table
            // (`World_LoadTextures` 0x2609d0, frame 0x90) and the shape library's directory
            crate::courseload::TRY_RESOLVE_MODELS => return crate::course_dma::try_resolve_models(m, self, x(0), x(1)),
            crate::texremap::REMAP_TEXTURES => {
                let sp = self.stack(crate::texremap::REMAP_FRAME);
                crate::texremap::remap_textures(m, self, x(0), x(1), sp);
            }
            crate::texremap::REMAP_LIGHTMAPS => {
                let sp = self.stack(crate::texremap::REMAP_LIGHTMAPS_FRAME);
                crate::texremap::remap_lightmaps(m, self, x(0), x(1), sp);
            }
            crate::texremap::LOAD_TEXTURES => {
                let sp = self.stack(crate::texremap::LOAD_FRAME);
                return crate::texremap::load_textures(m, self, x(0), x(1), x(2), sp);
            }
            0x2c266c => return crate::shapelib::get_entry(m, x(0), x(1)),
            0x2c2694 => return crate::shapelib::get_entry_name(m, x(0), x(1), x(2)),
            crate::courseload::COLL_CACHE_INIT => crate::patch_cache::init_coll(m, self, x(0), x(1)),
            crate::courseload::SHAPE_FIND => return crate::shapelib::find_by_name(m, x(0), x(1)),
            crate::courseload::SKY_INIT_LAYERS => crate::sky::init_layers(m, self, x(0)),
            crate::courseload::UV_SCROLL_CLEAR => crate::courseload::uv_scroll_clear_registry(m, self),
            // `Career_InitNewGame` 0x1617a0(career): the riders' relation table made once (`gRelTable` 0x3352b4: 0x900
            // bytes filled with 0xdeadc0de, `RelTable_Init` 0x167208), then the new profile on the career's bytes, the
            // random streams' states and the language (gApp+0x58), with the sound object's settings
            0x1617a0 => {
                assert_eq!(x(0), crate::career::CAREER_BASE);
                if m.r32(0x3352b4) == 0 {
                    let t = Self::alloc_named(m, 0x379d40, 0x900, 0);
                    if t != 0 {
                        crate::eamem::set(m, t, 0xdead_c0de, 0x900);
                    }
                    m.w32(0x3352b4, t);
                    crate::rivals::rel_table_init(m, t);
                }
                let mut rand = crate::rand::Streams::read(m);
                let language = m.r32(m.r32(crate::bxlist::GAPP) + 0x58);
                self.with_career_audio(m, |c, a| c.init_new_game(language, &mut rand, a));
                rand.write(m);
            }
            // the profile's sound settings: `Profile_SyncAudioSettings` 0x161928, `Profile_ApplyAudioSettings` 0x161a98
            0x161928 => {
                assert_eq!(x(0), crate::career::CAREER_BASE);
                let mut r = 0;
                self.with_career_audio(m, |c, mut a| r = c.sync_audio(&mut a));
                return r;
            }
            0x161a98 => {
                assert_eq!(x(0), crate::career::CAREER_BASE);
                self.with_career_audio(m, |c, mut a| c.apply_audio(&mut a));
            }
            // STANDIN: not hosted yet: the audio system (`Audio_CreateSystem` 0x20da50; the host's sound object stands
            // for it: its volumes and music effect 0, `SndMgr_GetVolume` 0x211f20, `Audio_GetMusicFx` 0x21e688, and its
            // settings kept nowhere, `SndMgr_SetVolume` 0x211db0, `Audio_SetSpeechLevel` 0x212210, `Audio_SetMusicFx`
            // 0x212270, the front end's sound config `Audio_LoadFEConfig` 0x20f160, its music started
            // `Audio_StartFrontendMusic` 0x20f430, row E1k2g3b) and the triggers' manager (`WorldTriggerMgr_Create`
            // 0x22be18)
            0x20da50 | 0x22be18 | 0x211db0 | 0x212210 | 0x212270 | 0x20f160 | 0x20f430 => {}
            0x211f20 | 0x21e688 => return 0,
            crate::app::STRCPY => {
                let s = ascii(m, x(1));
                put_ascii(m, x(0), &s);
                return x(0);
            }
            // the font
            ss::FONT_LOAD => self.font_parse_sfn(m, x(0), x(1), x(2)),
            ss::FONT_CTOR => return fd::font_init(m, x(0), x(1)),
            ss::FONT_RELEASE => fd::font_free(m, self, x(0)),
            ss::FONT_DTOR => fd::font_delete(m, self, x(0), x(1)),
            // the sprite sets: the front end's rectangles, then `data/textures/fe_1.ssh` (set 0x2c9) bound
            ss::SPRITES_RESET => crate::hud_eamem_x3t_check::sprite_set_init_front_end_rects(&mut Snd(m), x(0)),
            ss::SPRITES_PICK => crate::spriteload::load(m, self, 0, x(0), x(1), x(2)),
            // STANDIN: the files read whole from the player's disc by the host, for `File_Load` 0x2c8a70 and
            // `File_LoadAlloc` 0x2c8018 through the game's file system (`crate::fileload`)
            crate::spriteload::FILE_LOAD | crate::courseload::FILE_LOAD_ALLOC => {
                let name = ascii(m, x(0));
                let b = self.files.load(&name);
                self.loaded.push(name);
                return self.file(m, b.as_deref());
            }
            // the memory card: made (`MemCard_Create`) and deleted (`Object_Delete` 0x23d738)
            ss::CARD_NEW => return mc::memcard_create(m, self),
            ss::CARD_FREE => crate::mempool::object_delete(m, x(0), &mut |m, f, this, how| {
                self.game(m, f, &[this, how], &[]);
            }),
            mc::ASCII_TO_SJIS => mc::ascii_string_to_sjis(m, x(1), x(2)),
            mc::ASYNC_LOAD => {
                let name = ascii(m, x(0));
                let b = self.files.load(&name);
                // each load its own handle, never one still held by a request
                self.load_count += 1;
                let h = 0xff + self.load_count;
                self.loads.insert(h, b);
                return h;
            }
            mc::ASYNC_IS_DONE => return 1,
            mc::ASYNC_FINISH => {
                let b = self.loads.remove(&x(0)).flatten();
                let n = b.as_ref().map_or(0, |b| b.len() as u32);
                let p = self.file(m, b.as_deref());
                m.w32(x(1), p);
                if x(2) != 0 {
                    m.w32(x(2), n);
                }
                return p;
            }
            ss::GAME_CODE => mc::save_get_game_code(m, x(0)),
            ss::TAG_SET => mc::memcard_write_tag_set(m, x(0)),
            ss::TAG_REP => mc::memcard_write_tag_rep(m, x(0)),
            // the renderer's and the audio's around the career (the app applies the career's audio itself)
            ss::BRIGHTNESS => {
                for k in 0..3 {
                    m.w32(x(0) + 4 * k, 0x3f80_0000);
                }
            }
            ss::REND_COLOUR | ss::REND_ALPHA | ss::AUDIO_DELETE => {}
            // the next module (`cFirstLoad`, row E1k3): STANDIN, its block given back unmade
            ss::START_MODULE_CTOR => return x(0),
            crate::game_main::APP_SET_MODE => m.w32(x(0) + 4, x(1)),
            ss::CAREER_START => self.career_started = true,
            // the draws
            0x19b730 | 0x19bdf8 => {
                let rgba = Self::colour(m, x(0));
                let (sheet, uv) = (self.sheet, [g(4).0, g(5).0, g(6).0, g(7).0]);
                self.draws.push(Draw::Quad { sheet, uv, x: g(0).0, y: g(1).0, w: g(2).0, h: g(3).0, rgba });
            }
            0x19b108 => {
                let rgba = Self::colour(m, x(0));
                self.draws.push(Draw::Quad { sheet: NO_SHEET, uv: [0.0; 4], x: g(0).0, y: g(1).0, w: g(2).0, h: g(3).0, rgba });
            }
            0x19d0c0 | 0x19cf70 => {
                let text = if f == 0x19d0c0 { wide(m, x(1)) } else { ascii(m, x(1)) };
                let rgba = Self::colour(m, DRAWER);
                self.draws.push(Draw::Text { text, x: g(0).0, y: g(1).0, scale: g(2).0, rgba });
            }
            0x19dc78 => return crate::font::measure(m, true, g(0).0, x(0), x(1), x(2)) as u32,
            0x19da30 => return crate::font::measure(m, false, g(0).0, x(0), x(1), x(2)) as u32,
            ss::SPRITE_SET_RECT => return crate::hudsprites::sprite_rect(x(0), x(1) as i32),
            ss::SPRITE_DRAW => crate::hudsprites::draw_anchored(m, self, x(0), x(1), g(0).0, g(1).0, g(2).0, g(3).0),
            0x14eed0 => crate::hudsprites::draw_rect_scaled(m, self, x(0), x(1), g(0).0, g(1).0, g(2).0, g(3).0),
            // the colours
            0x14eee8 => {
                for k in 0..4 {
                    let v = m.r32(x(1) + 4 * k);
                    m.w32(x(0) + 4 * k, v);
                }
            }
            0x181a48 => crate::dmdraw::set_rgbv(m, self, x(0), x(1)),
            0x182040 => ss::set_rgb(m, x(0), g(0), g(1), g(2)),
            // the text box
            ss::TEXT_BOX_CTOR => return tb::init(m, x(0)),
            0x195ee8 => tb::reset(m, x(0)),
            0x195ff0 => tb::clear_text(m, x(0)),
            0x196028 => return tb::set_font(m, self, x(0), x(1)),
            0x196070 => tb::color_set4(m, x(0), [g(0), g(1), g(2), g(3)]),
            0x196088 => return tb::append_text(m, self, x(0), x(1)),
            0x1961e8 => tb::set_line_height(m, x(0), g(0)),
            0x1961f0 => tb::set_scale(m, x(0), g(0), g(1)),
            0x196218 => return tb::wrap_lines(m, self, x(0), x(1)),
            0x1964a0 => return tb::line_count(m, x(0)),
            0x1964d8 => return tb::max_line_width(m, x(0)),
            0x196530 => return tb::height(m, x(0)),
            0x1957d8 | 0x195c88 | 0x195de0 => {
                let scratch = self.stack(0x800);
                let draw = match f {
                    0x1957d8 => tb::draw,
                    0x195c88 => tb::draw_centered,
                    _ => tb::draw_vcentered,
                };
                draw(m, self, x(0), x(1) as i32, x(2), scratch);
            }
            // the font's draws and styles
            0x19df90 => {
                let scratch = self.stack(0x200);
                fd::draw_aligned(m, self, x(0), x(1), x(2), x(3) as i32, x(4), g(0), g(1), g(2), scratch);
            }
            0x19e460 => {
                let scratch = self.stack(0x200);
                fd::draw_with_cursor(m, self, x(0), x(1), x(2), x(3) as i32, x(4), x(5), g(0), g(1), g(2), scratch);
            }
            0x19dec0 | 0x19e388 => return fd::style_init(m, x(0)),
            0x19ded0 | 0x19e3b0 => fd::style_destruct(m, self, x(0), x(1)),
            0x19e380 => fd::style_set_font(m, x(0), x(1)),
            // the strings
            0x2c5160 => return crate::game_helpers::loc_get_string(m, x(0), x(1)),
            0x2fca28 => return Self::sprintf(m, x(0), x(1), &a[2.min(a.len())..]),
            0x2fd260 => return ascii(m, x(0)).len() as u32,
            0x17cc48 => return fd::wstr_count(m, x(0)),
            0x17cc80 => return fd::wstr_copy(m, x(0), x(1)),
            0x17ccb8 => return fd::wstr_set_ascii(m, x(0), x(1)),
            0x17ccf8 => return fd::wstr_to_ascii(m, x(0), x(1)),
            0x17ce00 => return fd::wstr_append(m, x(0), x(1)),
            0x17ce38 => return self.wformat(m, x(0), x(1), &a[2.min(a.len())..]),
            0x17ce70 => {
                let n = ascii(m, x(1)).len() as u32;
                let w = self.stack(2 * n + 2);
                fd::wstr_set_ascii(m, w, x(1));
                return self.wformat(m, x(0), w, &a[2.min(a.len())..]);
            }
            // the front end's pad key queries (`FEInput_Is*`, used by `cFEStateMCOverlay` vf2 0x290de0)
            0x26cde8 => return crate::fe_misc::input_is(m, x(0), 0xd),
            0x26cdf8 => return crate::fe_misc::input_is(m, x(0), 0x1b),
            0x26ce08 => return u32::from(matches!(m.r32(x(0)), 0x64 | 0xd)),
            0x26ce30 => return u32::from(matches!(m.r32(x(0)), 0x62 | 0x1b)),
            0x26ce68 => return u32::from(m.r32(x(0)) == 0x63),
            0x26ce78 => return u32::from(m.r32(x(0)) == 0x4800),
            0x26ce88 => return u32::from(m.r32(x(0)) == 0x5000),
            // the memory card manager (`cMCOverlayManager`, [`crate::cardsave`]): its state's set-up and reset
            0x1ce9f8 => {
                let scratch = self.stack(0x30);
                crate::frontend_x3o2_check::cselect_next_event_overlay_vf54(&mut Snd(m), self, x(0), x(1), scratch);
            }
            0x1d0ec8 => crate::frontend_x3o1_check::cselect_next_event_overlay_vf1(&mut Snd(m), self, x(0)),
            // its owner, the front end's `cFEStateMCOverlay` (its second table 0x3b1398, row G9y4 / E1k2e):
            // vf2 0x290de0 (`fe_mcard::pad_buttons`), vf54 0x2917b0 (state screen snapshot), vf1 clear, vf55 show
            0x290de0 => {
                if self.pad != 0 || m.r32(APP + 0x734) == 0 {
                    return self.pad;
                }
                return crate::fe_mcard::pad_buttons(m, self, x(0));
            }
            0x2917b0 => {
                self.game(m, 0x1ce9f8, &[x(0), x(1)], &[]);
                self.message = self.read_manager_message(m, x(0));
                self.card_screen = crate::cardsave::build_screen(m, self, x(0));
            }
            0x292c70 => return self.game(m, 0x1d0ec8, &[x(0)], &[]),
            0x292d40 => {
                mc::mc_overlay_set_mode(m, x(0), x(1));
                self.card_screen = crate::cardsave::build_screen(m, self, x(0));
            }
            0x290fd0 | 0x2914d0 | 0x2916c8 | 0x2914a0 | 0x293210 | 0x293218 => {}
            0x291498 => return 0,
            0x291470 => return crate::fe_mcard::vf3(m, self, x(0)),
            0x2914a8 => return crate::fe_mcard::vf5(m, self, x(0)),
            0x291178 => crate::fe_mcard::career_save_mark(m, self, x(0), false),
            0x291450 => crate::fe_mcard::career_save_mark(m, self, x(0), true),
            0x291198 => return crate::fe_mcard::begin(m, self, x(0)),
            0x291240 => return crate::fe_mcard::read_more(m, self, x(0), x(1)),
            0x2912e8 => return crate::fe_mcard::finish(m, self, x(0)),
            0x291648 => return self.game(m, 0x1d21c8, &[x(0)], &[]),
            0x291688 => return self.game(m, 0x1d2200, &[x(0)], &[]),
            0x292918 => {
                let r = self.game(m, 0x1d2278, &[x(0)], &[]);
                self.card_screen = crate::cardsave::build_screen(m, self, x(0));
                return r;
            }
            0x292940 => {
                let r = self.game(m, 0x1d2230, &[x(0)], &[]);
                self.card_screen = crate::cardsave::build_screen(m, self, x(0));
                return r;
            }
            // the memory library
            0x2ccf70 | 0x2ccf98 => return Self::alloc_named(m, x(0), x(1), x(2)),
            // `EAMem_AllocEx` 0x2cca00 and `EAMem_AllocAligned` 0x2ccf50 (name, size, align, offset, flags)
            0x2cca00 | 0x2ccf50 => {
                return crate::eamem::alloc_ex(m, x(0), x(1), x(2), x(3), x(4), &mut |_, _, size, _, _| {
                    panic!("start screen host: out of heap ({size:#x} bytes)")
                })
            }
            0x2cc808 => crate::eamem::set(m, x(0), x(1), x(2)),
            0x2ce114 => crate::eamem::copy(m, x(0), x(1), x(2)),
            0x2ce04c => {
                let b: Vec<u8> = (0..x(1)).map(|k| m.r8(x(0) + k)).collect();
                return crate::career::crc16(&b);
            }
            0x2ccfc0 => return crate::eamem::free(m, x(0)),
            0x114f80 | 0x14a040 => return crate::mempool::mem_free(m, x(0)),
            0x23d3b0 => return crate::mempool::alloc(m, x(0), x(1), x(3), x(4), x(5)),
            0x2fd478 => return crate::libc::strncmp(m, x(0), x(1), x(2)) as u32,
            // the rider objects' parts: the clip ids' tables (`AnimIds_Init` 0x15aec0), a skin bank's memory
            // (`MdfMemBank_Init` 0x203e98)
            0x15aec0 => crate::animids::init(m),
            0x203e98 => crate::bdrload::mem_bank_init(m, self, x(0), x(1)),
            // the front end's sound's calls handed on to the sound system (`cFE3DSound` vf32 0x270af8 and the rest)
            _ if crate::fe_sound::FORWARDS.iter().any(|&(v, _)| v == f) => {
                let to = crate::fe_sound::FORWARDS.iter().find(|&&(v, _)| v == f).map_or(0, |&(_, t)| t);
                return crate::fe_sound::forward(m, self, to, x(1), g(0));
            }
            // STANDIN: the sound system's pause and resume around a video (`Audio_ResumeAfterSpeech` 0x21e4f0, 0x21e520,
            // reached from `cFE3DSound` vf32 / vf33): nothing, the start host's sound system being its stand-in
            // (row E1k2g3b)
            0x21e4f0 | 0x21e520 => {}
            // STANDIN: the music the front end's frame reaches through `cFE3DSound` (vf18, vf22 and the forwards): the
            // song resumed (`Audio_ResumeSong` 0x225260) and the front end's music events (`Music_SetFEEvent0`..`5`
            // 0x225a90..0x225be8, `musicsys::set_fe_event`) and the speech's front end lines (`Speech_PlayFELine`
            // 0x22e5a8) do nothing while the start host's sound system is its stand-in (row E1k2g3b)
            0x22e5a8 | 0x225260 | 0x225a90 | 0x225ac8 | 0x225b10 | 0x225b58 | 0x225ba0 | 0x225be8 => {}
            _ => {
                let top = self.sp;
                self.sp -= 0x2000;
                if let Some(r) = mc::call(m, self, f, a, top) {
                    return r;
                }
                if let Some(r) = mc::manager_call(m, self, f, a, top) {
                    return r;
                }
                self.note_unknown(f);
            }
        }
        0
    }
}

impl FeEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        match int_args(f) {
            Some(n) if args.len() > n => {
                let fl: Vec<F> = args[n..].iter().map(|v| F(f32::from_bits(*v))).collect();
                self.game(m, f, &args[..n], &fl)
            }
            _ => self.game(m, f, args, &[]),
        }
    }
}

impl crate::cull::CullEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) {
        self.game(m, f, args, &[]);
    }
}

impl crate::particledraw::ParticleDrawEnv for Env {
    fn vcall(&mut self, m: &mut Mem, f: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[])
    }
}

impl TextBoxEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32], fargs: &[F]) -> u32 {
        self.game(m, f, args, fargs)
    }
}

impl SpritesEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, ints: &[u32], floats: &[f32]) -> (u32, f32) {
        let fl: Vec<F> = floats.iter().map(|v| F(*v)).collect();
        (self.game(m, f, ints, &fl), 0.0)
    }
    fn renderer(&mut self, m: &mut Mem, slot: u32, ints: &[u32], _floats: &[f32]) -> u32 {
        let mut a = vec![m.r32(APP + 0x724)];
        a.extend_from_slice(ints);
        Env::renderer(self, m, slot, &a)
    }
}

impl SpriteEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
    fn async_finish(&mut self, _m: &mut Mem, _h: u32) -> u32 {
        0
    }
}

/// The calls of the ports written over the engine's memory as a trait object (`speechlib::Mem`, `SndMem`): the host's
/// memory taken back from it
fn host_mem<'a>(m: Option<&'a mut Mem>) -> &'a mut Mem {
    m.expect("a host's call on memory that is not the host's")
}

impl crate::speechload::LoadEnv for Env {
    fn call(&mut self, m: &mut dyn crate::speechlib::Mem, f: u32, args: &[u32]) -> u32 {
        self.game(host_mem(m.pf()), f, args, &[])
    }
}

impl crate::render_x3_check::RenderX3Env for Env {
    fn call(&mut self, m: &mut dyn SndMem, f: u32, args: &[u32]) -> u32 {
        self.game(host_mem(m.pf()), f, args, &[])
    }
}

impl Env {
    /// A virtual call through the table at `obj + at`, its function at `off` and its adjust at `off - 4` (the
    /// manager's state machine counts its slots this way), `this` the object's start plus the adjust
    fn vcall_fn(&mut self, m: &mut Mem, obj: u32, at: u32, off: u32, args: &[u32]) -> i64 {
        let vt = m.r32(obj + at);
        let me = obj.wrapping_add(m.r16(vt + off - 4) as i16 as u32);
        let f = m.r32(vt + off);
        let mut a = vec![me];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[]) as i32 as i64
    }
}

impl crate::mcoverlay::CardEnv for Env {
    fn card(&mut self, m: &mut dyn crate::speechlib::Mem, off: u32, args: &[u32]) -> i64 {
        let m = host_mem(m.pf());
        let c = m.r32(self.manager + 0x224);
        self.vcall_fn(m, c, 0, off, args)
    }
    fn owner(&mut self, m: &mut dyn crate::speechlib::Mem, off: u32, args: &[u32]) -> i64 {
        let m = host_mem(m.pf());
        let o = self.manager;
        self.vcall_fn(m, o, 0x428, off, args)
    }
}

/// What `BxCamera_Init` 0x173820 calls (the static constructors' cameras): `CamScript_Stop` 0x175eb8 on the game's
/// memory; the rest by the game's addresses (`Camera_Cut` 0x177db0, `Camera_TrackRider` 0x173270, `CamScript_CutTo`
/// 0x174c98 on the name put on the stack); the two that are handed no memory (`CamCamera::CamCamera` 0x16dd68,
/// `Race_GetRider` 0x1814a8) are noted unanswered
impl crate::camera_ctl::CamCtlEnv for Env {
    fn find_camera(&mut self, _name: &str) -> u32 {
        self.note_unknown(0x16dd68);
        0
    }
    fn cut(&mut self, m: &mut Mem, cam: u32) {
        self.game(m, 0x177db0, &[cam], &[]);
    }
    fn script_stop(&mut self, m: &mut Mem, cam: u32) {
        crate::camscript::stop_mem(m, cam, true, &mut |m, f, a| self.game(m, f, a, &[]));
    }
    fn rider(&mut self, _i: u32) -> u32 {
        self.note_unknown(0x1814a8);
        0
    }
    fn track_rider(&mut self, m: &mut Mem, slot: u32, cut: u32) {
        self.game(m, 0x173270, &[slot, cut], &[]);
    }
    fn cut_to(&mut self, m: &mut Mem, cam: u32, name: &str) {
        let p = self.stack(name.len() as u32 + 1);
        for (k, b) in name.bytes().chain([0]).enumerate() {
            m.w8(p + k as u32, b);
        }
        self.game(m, 0x174c98, &[cam, p], &[]);
    }
}

impl crate::asyncbig::BigEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::animseq::SeqEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::trigscript::TrigEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32], fl: &[f32]) -> u32 {
        let fl: Vec<F> = fl.iter().map(|&v| F(v)).collect();
        self.game(m, f, a, &fl)
    }
}

/// The sound object's place in [`AudioCalls`]'s recorded arguments
const SND_SELF: u32 = 0xffff_fff0;

/// The sound object's settings as read before the career's port runs, and the sets it makes (function, words,
/// floats), for [`Env::with_career_audio`]
#[derive(Default)]
struct AudioCalls {
    vol: [f32; 5],
    speech: f32,
    mode: u32,
    sets: Vec<(u32, Vec<u32>, Vec<F>)>,
}

impl crate::career::AudioSettings for AudioCalls {
    fn volume(&self, ch: u32) -> f32 {
        self.vol[ch as usize]
    }
    fn speech(&self) -> f32 {
        self.speech
    }
    fn mode(&self) -> u32 {
        self.mode
    }
    /// `SndMgr_SetVolume` 0x211db0(volume, gAudio, channel)
    fn set_volume(&mut self, ch: u32, v: f32) {
        self.sets.push((0x211db0, vec![SND_SELF, ch], vec![F(v)]));
    }
    /// `Audio_SetSpeechLevel` 0x212210(level, gAudio)
    fn set_speech(&mut self, v: f32) {
        self.sets.push((0x212210, vec![SND_SELF], vec![F(v)]));
    }
    /// `Audio_SetMusicFx` 0x212270(gAudio, mode)
    fn set_mode(&mut self, mode: u32) {
        self.sets.push((0x212270, vec![SND_SELF, mode], vec![]));
    }
}

impl crate::fog::FogEnv for Env {
    fn base_construct(&mut self, m: &mut Mem, this: u32, a1: u32) {
        crate::bxlist::node_new(m, this, a1);
    }
    fn base_destruct(&mut self, m: &mut Mem, this: u32, a1: u32) {
        crate::bxlist::node_destroy(m, self, this, a1);
    }
    fn alloc(&mut self, m: &mut Mem, name: u32, size: u32) -> u32 {
        Self::alloc_named(m, name, size, 0)
    }
    fn mem_free(&mut self, m: &mut Mem, p: u32) {
        crate::mempool::mem_free(m, p);
    }
    fn delete(&mut self, m: &mut Mem, p: u32) {
        crate::mempool::mem_free(m, p);
    }
    fn update_matrices(&mut self, m: &mut Mem, r: u32) {
        self.game(m, 0x1e85b0, &[r], &[]);
    }
    fn renderer(&mut self, m: &mut Mem, func: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, func, &a, &[])
    }
    fn cull_box(&mut self, m: &mut Mem, func: u32, this: u32, min: [u32; 4], max: [u32; 4]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(&min);
        a.extend_from_slice(&max);
        self.game(m, func, &a, &[])
    }
    fn submit(&mut self, m: &mut Mem, r: u32, packet: u32, end: u32) {
        self.game(m, 0x1e8838, &[r, packet, end, 0], &[]);
    }
}

impl crate::bxlist::NodeEnv for Env {
    fn virtual_call(&mut self, m: &mut Mem, func: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, func, &a, &[])
    }
    fn alloc(&mut self, m: &mut Mem, size: u32) -> u32 {
        Self::alloc_named(m, 0, size, 0)
    }
    fn free(&mut self, m: &mut Mem, p: u32) {
        crate::mempool::mem_free(m, p);
    }
    fn delete(&mut self, m: &mut Mem, p: u32) {
        crate::mempool::mem_free(m, p);
    }
}

impl crate::game_x3s_check::GameX3sHost for Env {
    fn file_load_alloc(&mut self, m: &mut dyn SndMem, path: u32, align: u32) -> u32 {
        self.game(host_mem(m.pf()), crate::spriteload::FILE_LOAD, &[path, align], &[])
    }
    fn shape_find_by_name(&mut self, m: &mut dyn SndMem, shp: u32, name: u32) -> u32 {
        crate::shapelib::find_by_name(host_mem(m.pf()), shp, name)
    }
    fn gfx_vcall_150(&mut self, m: &mut dyn SndMem, f: u32, this: u32, shape: u32, name: u32, flags: u32) -> u32 {
        self.game(host_mem(m.pf()), f, &[this, shape, name, flags], &[])
    }
    fn ea_mem_free(&mut self, m: &mut dyn SndMem, p: u32) {
        crate::eamem::free(host_mem(m.pf()), p);
    }
}

/// The hardware's registers: none here (the host draws)
impl crate::ps2lensfx::Ps2LensEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
    fn io_read(&mut self, _m: &mut Mem, _addr: u32, _wide: bool) -> u64 {
        0
    }
    fn io_write(&mut self, _m: &mut Mem, _addr: u32, _v: u64, _wide: bool) {}
}

impl crate::videoman::VideoEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

/// The animations' files. STANDIN: `File_Open` 0x2c8018's file read whole by the host's file system (a handle of
/// ours), for its file object; the BIG file's reads go to the game's `cAsyncBigFile` (its table at +0x10)
impl crate::animload::LoadEnv for Env {
    fn open(&mut self, path: &[u8]) -> u32 {
        let b = self.files.load(&String::from_utf8_lossy(path)).unwrap_or_default();
        let h = 0x1000 + self.opened.len() as u32;
        self.opened.insert(h, b);
        h
    }
    fn size(&mut self, h: u32) -> u32 {
        self.opened.get(&h).map_or(0, |b| b.len() as u32)
    }
    fn read(&mut self, m: &mut Mem, h: u32, dst: u32) {
        for (k, v) in self.opened.get(&h).into_iter().flatten().enumerate() {
            m.w8(dst + k as u32, *v);
        }
    }
    fn free(&mut self, h: u32) {
        self.opened.remove(&h);
    }
    fn big_request(&mut self, m: &mut Mem, big: u32, path: &[u8]) -> u32 {
        let p = self.stack(path.len() as u32 + 1);
        for (k, v) in path.iter().chain([&0]).enumerate() {
            m.w8(p + k as u32, *v);
        }
        self.vcall_fn(m, big, 0x10, 0x84, &[p, 0x10, 0, 0]) as u32
    }
    fn big_ready(&mut self, m: &mut Mem, big: u32, h: u32) -> bool {
        self.vcall_fn(m, big, 0x10, 0x64, &[h]) != 0
    }
    fn big_size(&mut self, m: &mut Mem, big: u32, h: u32) -> u32 {
        self.game(m, 0x23c7c8, &[big, h], &[])
    }
    fn big_read(&mut self, m: &mut Mem, big: u32, h: u32, dst: u32) {
        self.game(m, 0x23c818, &[big, h, dst], &[]);
    }
    fn big_close(&mut self, m: &mut Mem, big: u32, h: u32) {
        self.vcall_fn(m, big, 0x10, 0x5c, &[h]);
    }
    fn big_open(&mut self, m: &mut Mem, big: u32) {
        self.game(m, 0x23be98, &[big, crate::animload::BIG_PATH, 0x10], &[]);
    }
    fn big_reset(&mut self, m: &mut Mem, big: u32) {
        self.game(m, 0x23bea0, &[big], &[]);
    }
}

impl crate::strm::StrmEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

/// The lens effects' calls. STANDIN: the host's renderer (`RVT`) answers the view, the hiding and the projection
/// with nothing (no flares are drawn), for the game's renderer's +0xc0, +0xd0, +0x270 and +0x278
/// The world's and its resolver's calls (`course_dma`, `course_resolve`, `patch_cache`, `sky`): the game's
impl crate::course_dma::DmaEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::controllers::NodeEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::camera_misc::CamMiscEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
    fn call_f(&mut self, m: &mut Mem, f: u32, args: &[u32], f12: f32) -> u32 {
        self.game(m, f, args, &[F(f12)])
    }
}

impl crate::course_resolve::ResolveEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
    fn call_f(&mut self, m: &mut Mem, f: u32, args: &[u32], f12: f32) -> u32 {
        self.game(m, f, args, &[F(f12)])
    }
}

impl crate::rendertail::RenderEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::patch_cache::CacheEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
}

impl crate::sky::SkyEnv for Env {
    fn vcall(&mut self, m: &mut Mem, f: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[])
    }
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) -> u32 {
        self.game(m, f, args, &[])
    }
    fn call_path(&mut self, m: &mut Mem, f: u32, path: &[u8], args: &[u32]) -> u32 {
        let p = self.stack(path.len() as u32 + 1);
        for (k, b) in path.iter().chain([0u8].iter()).enumerate() {
            m.w8(p + k as u32, *b);
        }
        let mut a = vec![p];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[])
    }
    fn texture_table(&mut self, m: &mut Mem, path: &[u8]) -> (u32, u32) {
        let word = self.stack(0x10);
        m.w32(word, 0);
        let p = self.stack(path.len() as u32 + 1);
        for (k, b) in path.iter().chain([0u8].iter()).enumerate() {
            m.w8(p + k as u32, *b);
        }
        let r = self.game(m, crate::sky::LOAD_TEXTURES, &[crate::sky::WORLD, p, word], &[]);
        (r, m.r32(word))
    }
    // STANDIN: the start host draws no sky yet (the sky box's draw, row E1k2h)
    fn lights_build(&mut self, _m: &mut Mem, _ambient: [u32; 4], _lights: [[u32; 4]; 6]) -> Vec<u32> {
        panic!("start host: the sky box's lights are not hosted")
    }
    fn draw_model(&mut self, _m: &mut Mem, _f: u32, _this: u32, _model: u32, _part: u32, _matrix: [u32; 16], _lights: &[u32]) {
        panic!("start host: the sky box's draw is not hosted")
    }
}

impl crate::lensfx::LensEnv for Env {
    fn call(&mut self, m: &mut Mem, f: u32, args: &[u32]) {
        self.game(m, f, args, &[]);
    }
    fn vcall(&mut self, m: &mut Mem, f: u32, this: u32, args: &[u32]) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[])
    }
    fn view_quad(&mut self, _m: &mut Mem, _f: u32, _this: u32) -> [u32; 4] {
        [0; 4]
    }
    fn view_values(&mut self, _m: &mut Mem, _f: u32, _this: u32) -> [u32; 3] {
        [0; 3]
    }
    fn hidden(&mut self, _m: &mut Mem, _f: u32, _this: u32, _p: [u32; 4]) -> u32 {
        1
    }
    fn project(&mut self, _m: &mut Mem, _f: u32, _this: u32, _p: [u32; 4]) -> [u32; 4] {
        [0; 4]
    }
    fn node_vcall(&mut self, m: &mut Mem, f: u32, this: u32, args: &[u32], f12: u32) -> u32 {
        let mut a = vec![this];
        a.extend_from_slice(args);
        self.game(m, f, &a, &[F(f32::from_bits(f12))])
    }
}
