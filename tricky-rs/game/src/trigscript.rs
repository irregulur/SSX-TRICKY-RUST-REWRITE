//! The world's scripts on the game's memory (board row E1k2g2g): a `.ssf` function run by name (`World_RunScript`
//! 0x13bad8), its thread (`cScriptNode`, 0xf0 bytes from the block pool 0x345e48, list 3 of the world's set) and the
//! thread's ops (`TriggerScript_ExecOp` 0x13bfd0), with what the front end's start script makes ported here too: the
//! texture flips (`cTexFlipNode`, op 0 type 0xb) and the particle emitters (`cEmitterNode`, op 2 type 0). Every other
//! callee (the other controllers, the rider's pickups, the sounds, the camera) is the host's ([`TrigEnv::call`]).
//! `cellhost.rs` runs the same scripts on its own data for the race; this is the start host's, on the game's bytes.
//! `tests/trigscript_game.rs` checks it against the game in the function runner. Notes:
//! `docs/port-notes/app.md`, "The start script".

use crate::bxlist;
use crate::course_lookup;
use crate::eamem;
use crate::emitter;
use crate::mempool;
use crate::pf::Mem;
use crate::ps2f::F;
use crate::rand::Rand;

/// `gWorld`
pub const WORLD: u32 = 0x346488;
/// The block pool the threads and the controllers come from
pub const POOL: u32 = 0x345e48;
/// `Rand_Fx`'s and `Rand_Game`'s state
pub const RAND_FX: u32 = 0x345e58;
pub const RAND_GAME: u32 = 0x345e70;
/// The world's set of nodes (the app's +8)
pub const SET: u32 = 0x337c60;
/// `cScriptNode`'s table, its type, its block's name
pub const VT_SCRIPT_NODE: u32 = 0x36bc20;
pub const SCRIPT_TYPE: u32 = 0x3e9;
const NAME_SCRIPT: u32 = 0x36b600;
/// `cTexFlipNode`'s and `cTexFlip`'s tables
pub const VT_TEX_FLIP_NODE: u32 = 0x36cf58;
pub const VT_TEX_FLIP: u32 = 0x36d038;
/// `cEmitterNode`'s table and type
pub const VT_EMITTER_NODE: u32 = 0x36c7f8;
pub const EMITTER_TYPE: u32 = 0x3eb;
/// The speech system (`Speech_OnScriptCue47`'s and 48's first argument, `Sfx_ScriptSoundPlay`'s)
const SPEECH: u32 = 0x343050;

pub const RUN_SCRIPT: u32 = 0x13bad8;
pub const FIND_SCRIPT: u32 = 0x260dd8;
pub const SCRIPT_ENTRY: u32 = 0x260e68;
pub const EFFECT_HEADER: u32 = 0x25feb8;
pub const DELETE_SCRIPT_OBJECT: u32 = 0x13bbc0;
pub const SCRIPT_NODE_BY_NAME: u32 = 0x13b978;
pub const SCRIPT_NODE_EFFECT: u32 = 0x13b8c0;
pub const SCRIPT_NODE_BY_INDEX: u32 = 0x13bc78;
pub const SCRIPT_NODE_DTOR: u32 = 0x13bd20;
pub const SCRIPT_NODE_UPDATE: u32 = 0x13bd38;
pub const RUN: u32 = 0x13be78;
pub const EXEC_OP: u32 = 0x13bfd0;
pub const SPAWN_CONTROLLER: u32 = 0x13c5d0;
pub const SPAWN_EFFECT: u32 = 0x13d130;
pub const TEX_FLIP_NODE_CTOR: u32 = 0x142e90;
pub const TEX_FLIP_CTOR: u32 = 0x142ac8;
pub const TEX_FLIP_INIT: u32 = 0x142af0;
pub const TEX_FLIP_SET_FRAME: u32 = 0x142c78;
pub const EMITTER_NODE_CTOR: u32 = 0x147cf8;
pub const PARTICLE_NODE_INIT_MEM: u32 = 0x1d8488;
pub const PARTICLE_SYS_CREATE: u32 = 0x1d8490;
pub const RAND_FX_FN: u32 = 0x23d4a8;
pub const RAND_GAME_RANGE: u32 = 0x23d4f8;
pub const BX_OBJ_NODE_DTOR: u32 = 0x17cfe0;

/// The calls the scripts make that are not ported here (the other controllers' constructors, the rider's, the
/// sounds', the camera's), with their float arguments (f12, f13); the result's bits (v0, or f0 for a float).
/// The nodes' virtuals and the frees are [`bxlist::NodeEnv`]'s.
pub trait TrigEnv: bxlist::NodeEnv {
    fn call(&mut self, m: &mut Mem, f: u32, a: &[u32], fl: &[f32]) -> u32;
}

/// The functions here by address, for a host's dispatch; `None` for the others
pub fn answer(m: &mut Mem, env: &mut dyn TrigEnv, f: u32, a: &[u32], fl: &[f32]) -> Option<u32> {
    let x = |k: usize| a.get(k).copied().unwrap_or(0);
    let g = |k: usize| fl.get(k).copied().unwrap_or(0.0);
    Some(match f {
        RUN_SCRIPT => {
            run_script(m, env, x(0));
            0
        }
        FIND_SCRIPT => find_script(m, x(0), x(1)) as u32,
        SCRIPT_ENTRY => script_entry(m, x(0), x(1) as i32),
        EFFECT_HEADER => effect_header(m, x(0), x(1)),
        DELETE_SCRIPT_OBJECT => {
            delete_script_object(m, env, x(0) as i32);
            0
        }
        SCRIPT_NODE_BY_NAME => script_node_by_name(m, env, x(0), x(1), x(2), x(3), x(4), x(5)),
        SCRIPT_NODE_EFFECT => script_node_effect(m, env, x(0), x(1), x(2), x(3), x(4), x(5), x(6)),
        SCRIPT_NODE_BY_INDEX => script_node_by_index(m, env, x(0), x(1), x(2), x(3), x(4), x(5)),
        SCRIPT_NODE_DTOR => {
            script_node_dtor(m, env, x(0), x(1));
            0
        }
        RUN | SCRIPT_NODE_UPDATE => {
            run(m, env, x(0));
            0
        }
        EXEC_OP => exec_op(m, env, x(0)) as u32,
        SPAWN_CONTROLLER => {
            spawn_controller(m, env, x(0), x(1));
            0
        }
        SPAWN_EFFECT => {
            spawn_effect(m, env, x(0), x(1));
            0
        }
        TEX_FLIP_NODE_CTOR => tex_flip_node_new(m, x(0), x(1), x(2), x(3)),
        TEX_FLIP_CTOR => {
            tex_flip_new(m, x(0));
            x(0)
        }
        TEX_FLIP_INIT => {
            tex_flip_init(m, x(0), x(1), x(2) as i32);
            0
        }
        TEX_FLIP_SET_FRAME => {
            tex_flip_set_frame(m, x(0), x(1) as i32);
            0
        }
        EMITTER_NODE_CTOR => emitter_node_new(m, x(0), x(1), x(2), x(3)),
        PARTICLE_NODE_INIT_MEM => x(0),
        PARTICLE_SYS_CREATE => {
            particle_sys_create(m, x(0), x(1), x(2));
            0
        }
        RAND_FX_FN => rand_fx(m),
        RAND_GAME_RANGE => rand_game_range(m, g(0), g(1)).to_bits(),
        BX_OBJ_NODE_DTOR => {
            bxlist::node_destroy(m, env, x(0), x(1));
            0
        }
        _ => return None,
    })
}

/// `Rand_Next` 0x2401e0 on a state in the memory
fn rand_next(m: &mut Mem, at: u32) -> u32 {
    let mut r = Rand::read(m, at);
    let v = r.draw();
    r.write(m, at);
    v
}

/// `Rand_Fx` 0x23d4a8: `Rand_Next` on 0x345e58
pub fn rand_fx(m: &mut Mem) -> u32 {
    rand_next(m, RAND_FX)
}

/// `Rand_GameRange` 0x23d4f8(lo, hi): `lo + (hi − lo) × u`, `u` a `Rand_Game` draw in [0, 1)
pub fn rand_game_range(m: &mut Mem, lo: f32, hi: f32) -> f32 {
    let r = rand_next(m, RAND_GAME);
    (F(lo) + (F(hi) - F(lo)) * (F(f32::from_bits(r & 0x7f_ffff | 0x3f80_0000)) - F(1.0))).0
}

/// A float in the memory
fn rf(m: &Mem, a: u32) -> F {
    F(f32::from_bits(m.r32(a)))
}

/// `cvt.w.s`: toward zero
fn cvt_w(f: F) -> i32 {
    f.ee() as i32
}

/// A node's virtual at a table slot (+0xc vf0, ...) on `obj` with its adjustment (the short 4 bytes before)
fn vcall(m: &mut Mem, env: &mut dyn TrigEnv, obj: u32, slot: u32, a: &[u32], fl: &[f32]) -> u32 {
    let vt = m.r32(obj + 8);
    let func = m.r32(vt + slot);
    let this = obj.wrapping_add(m.r16(vt + slot - 4) as i16 as i32 as u32);
    let mut args = vec![this];
    args.extend_from_slice(a);
    env.call(m, func, &args, fl)
}

/// A node deleted: its vf0 (the destructor) with 3
fn delete(m: &mut Mem, env: &mut dyn TrigEnv, node: u32) {
    vcall(m, env, node, 0xc, &[3], &[]);
}

/// A block of `size` from the pool (`MemPool_Alloc` 0x23d3b0), filled with `fill` (`EAMem_Set` 0x2cc808) when made
fn pool_block(m: &mut Mem, size: u32, name: u32, fill: u32) -> u32 {
    let p = mempool::alloc(m, POOL, size, name, 0, 0);
    if p != 0 {
        eamem::set(m, p, fill, size);
    }
    p
}

/// `World_FindScript` 0x260dd8(w, name): the `.ssf` (+0x14) function's number whose name (`stricmp`) is `name`, or
/// −1. The functions: 0x18 bytes each at +0x30, their count at +0x2c, the name at +8.
pub fn find_script(m: &Mem, w: u32, name: u32) -> i32 {
    let mut ssf = m.r32(w + 0x14);
    if ssf == 0 || m.r32(ssf + 0x2c) as i32 <= 0 {
        return -1;
    }
    let mut i = 0i32;
    loop {
        let e = m.r32(ssf + 0x30).wrapping_add(i as u32 * 0x18);
        if crate::libc::stricmp(m, name, e + 8) == 0 {
            return i;
        }
        ssf = m.r32(w + 0x14);
        i += 1;
        if i >= m.r32(ssf + 0x2c) as i32 {
            return -1;
        }
    }
}

/// `Course_GetScriptEntry` 0x260e68(w, i): the `.ssf` function `i`'s record, 0 without a `.ssf` or for a negative `i`
pub fn script_entry(m: &Mem, w: u32, i: i32) -> u32 {
    let ssf = m.r32(w + 0x14);
    if ssf != 0 && i >= 0 {
        m.r32(ssf + 0x30).wrapping_add(i as u32 * 0x18)
    } else {
        0
    }
}

/// `Course_GetEffectHeader` 0x25feb8(w, i): the `.ssf` effect `i`'s header (8 bytes each at +0x28)
pub fn effect_header(m: &Mem, w: u32, i: u32) -> u32 {
    m.r32(m.r32(w + 0x14) + 0x28).wrapping_add(i.wrapping_mul(8))
}

/// `World_DeleteScriptObject` 0x13bbc0(i): the first thread on list 3 (a `cScriptNode`, type 0x3e9) running the
/// function `i`'s record (+0xe0) deleted
pub fn delete_script_object(m: &mut Mem, env: &mut dyn TrigEnv, i: i32) {
    let e = script_entry(m, WORLD, i);
    if e == 0 {
        return;
    }
    let mut n = bxlist::first(m, SET, 3);
    if n == 0 {
        return;
    }
    while !(m.r32(n + 0x14) == SCRIPT_TYPE && m.r32(n + 0xe0) == e) {
        n = bxlist::next_or_null(m, SET, n, 3);
        if n == 0 {
            return;
        }
    }
    delete(m, env, n);
}

/// `World_RunScript` 0x13bad8(name): the `.ssf` function `name` (if there) run on a new thread, its old thread
/// deleted first. The thread's block filled with 0xdeadc0de; its constructor runs even when the pool is out.
pub fn run_script(m: &mut Mem, env: &mut dyn TrigEnv, name: u32) {
    let i = find_script(m, WORLD, name);
    if i < 0 {
        return;
    }
    delete_script_object(m, env, i);
    let n = pool_block(m, 0xf0, NAME_SCRIPT, 0xdead_c0de);
    script_node_by_name(m, env, n, 3, name, 0, 0, 0);
}

/// The three constructors' common part: `cBxSortObjNode::cBxSortObjNode` 0x17d0e0(list, 0x3e9), the table, the
/// context (`TriggerScript_SetContext` 0x13ba30)
fn script_node_base(m: &mut Mem, n: u32, l: u32, rider: u32, a: u32, b: u32) {
    bxlist::sort_node_new(m, n, l, SCRIPT_TYPE);
    m.w32(n + 8, VT_SCRIPT_NODE);
    crate::controllers::trigger_script_set_context(m, n, rider, a, b);
}

/// The record set, the op counter (+0x38), the op's offset (+0x3c) and the wait (+0x40) cleared, the thread run
fn script_node_start(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, rec: u32) -> u32 {
    m.w32(n + 0x3c, 0);
    m.w32(n + 0x40, 0);
    m.w32(n + 0x38, 0);
    m.w32(n + 0xe0, rec);
    run(m, env, n);
    n
}

/// `cScriptNode::cScriptNode` 0x13b978(n, list, name, rider, a, b): the function `name`'s thread. Its object
/// (+0xe4) is left as the block was.
#[allow(clippy::too_many_arguments)]
pub fn script_node_by_name(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, l: u32, name: u32, rider: u32, a: u32, b: u32) -> u32 {
    script_node_base(m, n, l, rider, a, b);
    let i = find_script(m, WORLD, name);
    let rec = script_entry(m, WORLD, i);
    script_node_start(m, env, n, rec)
}

/// `cScriptNode::cScriptNode` 0x13b8c0(n, list, effect, object, rider, a, b): the effect `effect`'s thread on an
/// object (+0xe4)
#[allow(clippy::too_many_arguments)]
pub fn script_node_effect(
    m: &mut Mem,
    env: &mut dyn TrigEnv,
    n: u32,
    l: u32,
    effect: u32,
    object: u32,
    rider: u32,
    a: u32,
    b: u32,
) -> u32 {
    script_node_base(m, n, l, rider, a, b);
    m.w32(n + 0xe4, object);
    let rec = effect_header(m, WORLD, effect);
    script_node_start(m, env, n, rec)
}

/// `cScriptNode::cScriptNode` 0x13bc78(n, list, i, rider, a, b): the function `i`'s thread, no object
#[allow(clippy::too_many_arguments)]
pub fn script_node_by_index(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, l: u32, i: u32, rider: u32, a: u32, b: u32) -> u32 {
    script_node_base(m, n, l, rider, a, b);
    m.w32(n + 0xe4, 0);
    let rec = script_entry(m, WORLD, i as i32);
    script_node_start(m, env, n, rec)
}

/// `cScriptNode::~cScriptNode` 0x13bd20(n, flags): its table back, then `cBxSortObjNode`'s and `cBxTypeObjNode`'s
/// destructors (0x17dd00, 0x17ddc0: each its table back) and `cBxObjNode::~cBxObjNode` 0x17cfe0 (unlinked, deleted
/// with flag 1)
pub fn script_node_dtor(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, flags: u32) {
    m.w32(n + 8, VT_SCRIPT_NODE);
    m.w32(n + 8, crate::controllers::VT_BX_SORT_OBJ_NODE);
    m.w32(n + 8, crate::controllers::VT_BX_TYPE_OBJ_NODE);
    bxlist::node_destroy(m, env, n, flags);
}

/// `TriggerScript_Run` 0x13be78(n) (and `cScriptNode::Update` 0x13bd38, the same code): a wait (+0x40, seconds)
/// counted down by a 60th first; then the ops run (`TriggerScript_ExecOp`) until one waits (0: the next op kept
/// for the next tick) or stops the thread (−1); the thread deleted when it stops or runs out of ops. The record
/// (+0xe0): its op count, then the ops' address; each op's size at its +4.
pub fn run(m: &mut Mem, env: &mut dyn TrigEnv, n: u32) {
    let wait = rf(m, n + 0x40);
    if 0.0 < wait.ee() {
        let w = wait - F(1.0 / 60.0);
        m.w32(n + 0x40, w.0.to_bits());
        if 0.0 <= w.ee() {
            return;
        }
        m.w32(n + 0x40, 0);
    }
    let rec = m.r32(n + 0xe0);
    if rec != 0 && (m.r32(n + 0x38) as i32) < m.r32(rec) as i32 {
        let mut i = m.r32(n + 0x38) as i32;
        let mut count = m.r32(rec) as i32;
        while i < count {
            let r = exec_op(m, env, n);
            if r == -1 {
                break;
            }
            let rec = m.r32(n + 0xe0);
            let size = m.r32(m.r32(rec + 4).wrapping_add(m.r32(n + 0x3c)) + 4);
            i = m.r32(n + 0x38) as i32 + 1;
            m.w32(n + 0x38, i as u32);
            m.w32(n + 0x3c, m.r32(n + 0x3c).wrapping_add(size));
            count = m.r32(m.r32(n + 0xe0)) as i32;
            if r == 0 {
                if i < count {
                    return;
                }
                break;
            }
        }
    }
    if n != 0 {
        delete(m, env, n);
    }
}

/// The object's controller (`*(object + 0xe4)`), 0 without an object
fn object_controller(m: &Mem, n: u32) -> u32 {
    let o = m.r32(n + 0xe4);
    if o == 0 {
        0
    } else {
        m.r32(o + 0xe4)
    }
}

/// `TriggerScript_ExecOp` 0x13bfd0(n): the thread's op at +0x3c of its record's ops run. Returns 1 to go on, 0 to
/// wait (op 4) and −1 to stop (op 5's tests).
pub fn exec_op(m: &mut Mem, env: &mut dyn TrigEnv, n: u32) -> i32 {
    let op = m.r32(m.r32(n + 0xe0) + 4).wrapping_add(m.r32(n + 0x3c));
    let rider = m.r32(n + 0xe8);
    let w = |m: &Mem, k: u32| m.r32(op + k);
    match m.r32(op) {
        0 => spawn_controller(m, env, n, op),
        1 => {
            env.call(m, 0x13d0b8, &[n, op], &[]);
        }
        2 => spawn_effect(m, env, n, op),
        // the object's controller's vf +0xc4 (op +8, the float at +0xc); op 9 reads the object without testing it
        3 | 9 => {
            let c = if m.r32(op) == 3 { object_controller(m, n) } else { m.r32(m.r32(n + 0xe4) + 0xe4) };
            if c != 0 {
                let (a, f) = (w(m, 8), rf(m, op + 0xc).0);
                vcall(m, env, c, 0xc4, &[a], &[f]);
            }
        }
        // the wait: its seconds
        4 => {
            m.w32(n + 0x40, w(m, 8));
            return 0;
        }
        5 => return test(m, n, op),
        6 => {
            env.call(m, 0x11e608, &[rider, w(m, 8)], &[]);
        }
        7 => {
            let inst = course_lookup::instance(m, WORLD, w(m, 8));
            if inst != 0 {
                let (a, b) = contexts(m, n);
                let node = pool_block(m, 0xf0, NAME_SCRIPT, 0xdead_c0de);
                script_node_effect(m, env, node, 3, w(m, 0xc), inst, m.r32(n + 0xe8), a, b);
            }
        }
        8 => {
            let s = m.r32(SPEECH);
            env.call(m, 0x2165c8, &[s, m.r32(n + 0xe4), w(m, 8)], &[]);
        }
        // the object's controller's vf +0xb4 with 0 or 1
        10 => {
            let c = object_controller(m, n);
            let k = w(m, 8);
            if c != 0 && k < 2 {
                vcall(m, env, c, 0xb4, &[k], &[]);
            }
        }
        // its vf +0xbc when op +8 is 0
        11 => {
            let c = object_controller(m, n);
            if c != 0 && w(m, 8) == 0 {
                vcall(m, env, c, 0xbc, &[], &[]);
            }
        }
        // the rider reset (`Boarder_RequestReset` 0x118f10, 101.46 its float), +0x304 set first
        0xd => {
            m.w32(rider + 0x304, 1);
            env.call(m, 0x118f10, &[rider], &[f32::from_bits(0x42ca_ebe0)]);
        }
        // the pickups: `Pickup_Multiplier` 0x11e660, `Pickup_Meter` 0x11e958, `Pickup_Time` 0x11e8a0
        0xe => {
            env.call(m, 0x11e660, &[rider], &[rf(m, op + 8).0]);
        }
        0xf => {
            env.call(m, 0x11e958, &[rider], &[rf(m, op + 8).0]);
        }
        0x10 => {
            env.call(m, 0x11e8a0, &[rider], &[rf(m, op + 8).0]);
        }
        // the boosts' time (`Boarder_AddSpeedBoostTime` 0x11e910, `Boarder_AddSpinBoostTime` 0x11e930) and their
        // speech (`Speech_OnScriptCue47` 0x2340b8, `Speech_OnScriptCue48` 0x234308)
        0x11 | 0x12 => {
            let (boost, cue) = if m.r32(op) == 0x11 { (0x11e910, 0x2340b8) } else { (0x11e930, 0x234308) };
            env.call(m, boost, &[rider], &[rf(m, op + 8).0]);
            let s = m.r32(SPEECH);
            let rider = m.r32(n + 0xe8);
            env.call(m, cue, &[s, rider], &[]);
        }
        // the function op +8 run on a thread of its own, with the rider and the contexts
        0x15 => {
            if (w(m, 8) as i32) >= 0 {
                let (a, b) = contexts(m, n);
                let node = pool_block(m, 0xf0, NAME_SCRIPT, 0xdead_c0de);
                script_node_by_index(m, env, node, 3, w(m, 8), m.r32(n + 0xe8), a, b);
            }
        }
        // the rider's camera shaken (`Boarder_GetCamera` 0x11ca88, `Cam_Shake` 0x177758)
        0x17 => {
            if env.call(m, 0x11ca88, &[rider], &[]) != 0 {
                let cam = env.call(m, 0x11ca88, &[m.r32(n + 0xe8)], &[]);
                env.call(m, 0x177758, &[cam], &[rf(m, op + 0xc).0, rf(m, op + 8).0]);
            }
        }
        // the rider moved to an object (`Boarder_TeleportToInstance` 0x11a098)
        0x18 => {
            let inst = course_lookup::instance(m, WORLD, w(m, 8));
            if inst != 0 {
                env.call(m, 0x11a098, &[m.r32(n + 0xe8), inst], &[]);
            }
        }
        // `RailMan_SetRail` 0x149030
        0x19 => {
            env.call(m, 0x149030, &[w(m, 8), w(m, 0xc)], &[]);
        }
        // the function op +8 on a thread of its own, alone
        0x1a if (w(m, 8) as i32) >= 0 => {
            let node = pool_block(m, 0xf0, NAME_SCRIPT, 0xdead_c0de);
            script_node_by_index(m, env, node, 3, w(m, 8), 0, 0, 0);
        }
        _ => {}
    }
    1
}

/// The thread's two matrices (+0x50, +0x90) where set (+0xd0, +0xd4), else 0
fn contexts(m: &Mem, n: u32) -> (u32, u32) {
    let a = if m.r32(n + 0xd0) != 0 { n + 0x50 } else { 0 };
    let b = if m.r32(n + 0xd4) != 0 { n + 0x90 } else { 0 };
    (a, b)
}

/// Op 5, the tests (−1 stops the thread): op +8 1 a `Rand_GameRange`(0, 1) draw against op +0x10 (+0xc 0: the
/// draw above it stops, 1: below it); 2 the rider's +0x41c clear; 3 the object has a controller; 0 the rider's
/// +0x150 vector's length (VU0: x² + y² + z² + w², its square root) above op +0x10 (+0xc 0) or below op +0x10 ×
/// 27.777777 (+0xc 1). Anything else goes on.
fn test(m: &mut Mem, n: u32, op: u32) -> i32 {
    let stop = |b: bool| if b { -1 } else { 1 };
    match m.r32(op + 8) {
        0 => {
            let rider = m.r32(n + 0xe8);
            if rider == 0 {
                return 1;
            }
            let v = |k: u32| rf(m, rider + 0x150 + 4 * k);
            // inferred: the VU0 sum's rounding taken as the FPU's
            let len = (v(0) * v(0) + v(1) * v(1) + F(1.0) * (v(2) * v(2)) + F(1.0) * (v(3) * v(3))).sqrt();
            let x = rf(m, op + 0x10);
            match m.r32(op + 0xc) {
                0 => stop(x.ee() < len.ee()),
                1 => stop(len.ee() < (x * F(f32::from_bits(0x41de_38e3))).ee()),
                _ => 1,
            }
        }
        1 => {
            let x = rf(m, op + 0x10);
            match m.r32(op + 0xc) {
                0 => stop(x.ee() < F(rand_game_range(m, 0.0, 1.0)).ee()),
                1 => stop(F(rand_game_range(m, 0.0, 1.0)).ee() < x.ee()),
                _ => 1,
            }
        }
        2 => stop(m.r32(m.r32(n + 0xe8) + 0x41c) == 0),
        3 => stop(m.r32(m.r32(n + 0xe4) + 0xe4) != 0),
        _ => 1,
    }
}

/// A controller's constructor by type in `TriggerScript_Op0_SpawnController`: its block's size, name and fill,
/// its address, and its arguments after (node, 3)
enum Args {
    /// (object, op)
    ObjectOp,
    /// (type, object, op)
    TypeObjectOp,
    /// (object, op, the thread's +0x50)
    ObjectOpMatrix,
    /// (object, op, the context)
    ObjectOpContext,
}

/// The constructors not ported here, by type: (size, block name, constructor, arguments)
fn controller(ty: u32) -> Option<(u32, u32, u32, Args)> {
    use Args::*;
    Some(match ty {
        2 => (0x30, 0x36b6b8, 0x13fbf0, ObjectOp),
        6 => (0x3c, 0x36b6f8, 0x13b0b8, ObjectOp),
        7 => (0x100, 0x36b700, 0x140498, TypeObjectOp),
        8 => (0x3c, 0x36b708, 0x13fdd0, ObjectOp),
        9 => (0x40, 0x36b710, 0x1400d8, ObjectOp),
        10 => (0x6c, 0x36b718, 0x141ff0, TypeObjectOp),
        0xc => (0x1b8, 0x36b740, 0x143550, ObjectOpMatrix),
        0xd => (0x19c, 0x36b748, 0x144778, ObjectOp),
        0xe => (0x2b8, 0x36b750, 0x145458, ObjectOpMatrix),
        0xf => (0x100, 0x36b758, 0x140948, ObjectOp),
        0x10 => (400, 0x36b768, 0x141208, ObjectOp),
        0x11 => (0x104, 0x36b778, 0x145b28, ObjectOp),
        0x12 => (0x100, 0x36b788, 0x141af0, ObjectOp),
        0x13 => (0x330, 0x36b730, 0x1460f0, ObjectOp),
        0x16 => (0x1a0, 0x36b7b0, 0x147f88, ObjectOp),
        0x17 => (0x30, 0x36b7c0, 0x148a70, ObjectOp),
        0x18 => (0x1c0, 0x36b7c8, 0x141688, ObjectOp),
        0x101 => (0x6c, 0x36b6d8, 0x199d10, ObjectOpContext),
        0x102 => (0x88, 0x36b6e8, 0x199f20, ObjectOpContext),
        0x103 => (0x2f8, 0x36b790, 0x19a5a8, ObjectOpContext),
        _ => return None,
    })
}

/// `cMeshAnimNode::cMeshAnimNode` 0x1466b8(node, 3, object, op, context, old): its block (0x6e0, 0xdeadc0ed), made
/// only when the pool has one
fn mesh_anim(m: &mut Mem, env: &mut dyn TrigEnv, object: u32, op: u32, ctx: u32, old: u32) {
    let node = pool_block(m, 0x6e0, 0x36b6a0, 0xdead_c0ed);
    if node != 0 {
        env.call(m, 0x1466b8, &[node, 3, object, op, ctx, old], &[]);
    }
}

/// `TriggerScript_Op0_SpawnController` 0x13c5d0(n, op): a controller of type op +8 put on the thread's object
/// (+0xe4). The object's old one (its +0xe4) kept when it is a type-5, or when it is of the same type and busy
/// (its vf +0x64 nonzero: vf +0x74 then; idle, nothing); otherwise deleted after (a mesh animation takes it) or
/// before the new one is made. Each controller's block from the pool, filled with 0xdeadc0de (0xdeadc0ed for the
/// mesh animation), its constructor run even when the pool is out (but the mesh animation's and the trick
/// trigger's, made only with a rider).
pub fn spawn_controller(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, op: u32) {
    let object = m.r32(n + 0xe4);
    let c = m.r32(object + 0xe4);
    let ctx = if m.r32(n + 0xd0) != 0 { n + 0x50 } else { 0 };
    if c != 0 {
        if m.r32(c + 0x14) == 5 {
            return;
        }
        let busy = vcall(m, env, c, 0x64, &[], &[]);
        let ty = m.r32(op + 8);
        let same = m.r32(c + 0x14) == ty;
        if busy != 0 && same {
            vcall(m, env, c, 0x74, &[], &[]);
            return;
        }
        if busy == 0 && same {
            return;
        }
        if ty == 0x14 {
            mesh_anim(m, env, object, op, ctx, c);
            delete(m, env, c);
            return;
        }
        delete(m, env, c);
    }
    let ty = m.r32(op + 8);
    let object = m.r32(n + 0xe4);
    match ty {
        0 => {
            let node = pool_block(m, 0x350, 0x36b6b0, 0xdead_c0de);
            env.call(m, 0x13d6c0, &[node, 3, object, m.r32(n + 0xe8), n + 0x50, n + 0x90, op], &[]);
        }
        5 => {
            env.call(m, 0x13ac88, &[object, op], &[]);
        }
        0xb => {
            let node = pool_block(m, 0x2d4, 0x36b728, 0xdead_c0de);
            tex_flip_node_new(m, node, 3, object, op);
        }
        0x14 => mesh_anim(m, env, object, op, ctx, 0),
        0x15 => {
            let rider = m.r32(n + 0xe8);
            if rider != 0 {
                let node = pool_block(m, 0xd8, 0x36b7a0, 0xdead_c0de);
                env.call(m, 0x1478f0, &[node, 3, object, op, rider], &[]);
            }
        }
        0x100 => {
            let node = pool_block(m, 0x68, 0x36b6c8, 0xdead_c0de);
            env.call(m, 0x198810, &[node, 3, 0x100, object, op, ctx, 1], &[]);
        }
        _ => {
            if let Some((size, name, ctor, args)) = controller(ty) {
                let node = pool_block(m, size, name, 0xdead_c0de);
                let a: Vec<u32> = match args {
                    Args::ObjectOp => vec![node, 3, object, op],
                    Args::TypeObjectOp => vec![node, 3, ty, object, op],
                    Args::ObjectOpMatrix => vec![node, 3, object, op, n + 0x50],
                    Args::ObjectOpContext => vec![node, 3, object, op, ctx],
                };
                env.call(m, ctor, &a, &[]);
            }
        }
    }
}

/// `TriggerOp_SpawnEffect` 0x13d130(n, op): an effect of type op +8 on the thread's object, unless the object's
/// controller is a type-5: 0 a particle emitter (`cEmitterNode`, list 4, its block 400 bytes of 0xdeadc0ed, made
/// only when the pool has one); 1 a spline model (`SplineModelNode_Create` 0x1fa108, 0xa0 bytes of 0xdeadc0de)
/// unless op +0xc is −1; 2 a collision emitter (`cCollideEmitterNode` 0x148560, list 4, 0x1e0 bytes of 0xdeadc0ed)
/// when the rider has room (`CollideEmitterNode_RiderHasRoom` 0x148900)
pub fn spawn_effect(m: &mut Mem, env: &mut dyn TrigEnv, n: u32, op: u32) {
    let c = object_controller(m, n);
    if c != 0 && m.r32(c + 0x14) == 5 {
        return;
    }
    let object = m.r32(n + 0xe4);
    match m.r32(op + 8) {
        0 => {
            let node = pool_block(m, 400, 0x36bbf8, 0xdead_c0ed);
            if node != 0 {
                emitter_node_new(m, node, 4, m.r32(n + 0xe4), op);
            }
        }
        1 => {
            if m.r32(op + 0xc) != u32::MAX {
                let node = pool_block(m, 0xa0, 0x36bc10, 0xdead_c0de);
                env.call(m, 0x1fa108, &[node, 3, object, op], &[]);
            }
        }
        2 if env.call(m, 0x148900, &[m.r32(n + 0xe8)], &[]) != 0 => {
            let node = pool_block(m, 0x1e0, 0x36bc00, 0xdead_c0ed);
            if node != 0 {
                let (object, rider) = (m.r32(n + 0xe4), m.r32(n + 0xe8));
                env.call(m, 0x148560, &[node, 4, object, rider, n + 0x50, op], &[]);
            }
        }
        _ => {}
    }
}

/// `cTexFlipNode::cTexFlipNode` 0x142e90(node, list, inst, op): a controller of type 0xb (`cControllerNode`
/// 0x13a840) flipping the object's textures. +0x38 op +0x18 × 60 (ticks), +0x4c op +0x10, +0x40 and +0x44 op +0x14
/// × 0.016666668, +0x3c 0, +0x50 30, +0x34 op +0x1c, +0x2d0 1; the start frame (+0x48) op +0xc, or a `Rand_Fx`
/// draw in [0, 8) rounded up when it is negative; +0x54 whether op +0xc is −2. Its flip (+0x58: `cTexFlip`
/// 0x142ac8, `TexFlip_Init` 0x142af0) made on the object, whose flags (+0xe8) lose bit 1 and get bit 2.
pub fn tex_flip_node_new(m: &mut Mem, node: u32, l: u32, inst: u32, op: u32) -> u32 {
    crate::snapshot::controller_new(m, node, l, 0xb, inst);
    m.w32(node + 8, VT_TEX_FLIP_NODE);
    tex_flip_new(m, node + 0x58);
    m.w32(node + 0x38, cvt_w(rf(m, op + 0x18) * F(60.0)) as u32);
    m.w32(node + 0x4c, m.r32(op + 0x10));
    let rate = rf(m, op + 0x14) * F(f32::from_bits(0x3c88_8889));
    m.w32(node + 0x3c, 0);
    m.w32(node + 0x50, 0x1e);
    m.w32(node + 0x34, m.r32(op + 0x1c));
    let base = rf(m, node + 0x3c);
    m.w32(node + 0x2d0, 1);
    m.w32(node + 0x44, rate.0.to_bits());
    m.w32(node + 0x40, rate.0.to_bits());
    let mut frame = m.r32(op + 0xc);
    if F(frame as i32 as f32).ee() < base.ee() {
        let r = rand_fx(m);
        let f = (F(f32::from_bits(r & 0x7f_ffff | 0x3f80_0000)) - F(1.0)) * F(8.0) + base;
        let mut g = F(cvt_w(f) as f32);
        if g.ee() < f.ee() {
            g = g + F(1.0);
        }
        frame = cvt_w(g) as u32;
    }
    m.w32(node + 0x48, frame);
    let start = m.r32(op + 0xc) as i32 as f32;
    m.w32(node + 0x54, (F(start).ee() == -2.0) as u32);
    tex_flip_init(m, node + 0x58, m.r32(node + 0x28), m.r32(node + 0x48) as i32);
    let inst = m.r32(node + 0x28);
    m.w32(inst + 0xe8, m.r32(inst + 0xe8) & 0xffff_fffd | 4);
    node
}

/// `cTexFlip::cTexFlip` 0x142ac8(tf): the object (+0), the frame (+4), the count (+8), the frames (+0xc) cleared,
/// its table (+0x274)
pub fn tex_flip_new(m: &mut Mem, tf: u32) {
    m.w32(tf, 0);
    m.w32(tf + 0x274, VT_TEX_FLIP);
    m.w32(tf + 4, 0);
    m.w32(tf + 8, 0);
    m.w32(tf + 0xc, 0);
}

/// `TexFlip_Init` 0x142af0(tf, inst, frame): the object's meshes (+0xf0: their count, then their addresses), the
/// frames' count from the first mesh with a flip list (+0x44: its count first), the frame set (`TexFlip_SetFrame`),
/// +0x10..+0x274 cleared; then per mesh: a mesh without a list kept as it is (+0x14 + 4i), one with a list given a
/// copy at +0x34 + 0x48i (its +0x40 the mesh's, its first half-word the list's entry for the frame). The
/// original writes the three 0xffff half-words at +0x36 for every mesh, not at the copy's (kept).
pub fn tex_flip_init(m: &mut Mem, tf: u32, inst: u32, frame: i32) {
    m.w32(tf, inst);
    let n = m.r32(m.r32(inst + 0xf0)) as i32;
    m.w32(tf + 8, n as u32);
    if n > 0 {
        let mut list = m.r32(m.r32(m.r32(inst + 0xf0) + 4) + 0x44);
        let mut i = 1;
        while list == 0 && i < n {
            list = m.r32(m.r32(m.r32(m.r32(tf) + 0xf0) + 4 * i as u32 + 4) + 0x44);
            i += 1;
        }
        if list != 0 {
            m.w32(tf + 0xc, m.r32(list));
        }
    }
    tex_flip_set_frame(m, tf, frame);
    eamem::set(m, tf + 0x10, 0, 0x264);
    let mut n = m.r32(tf + 8) as i32;
    m.w32(tf + 0x10, n as u32);
    let obj = m.r32(tf);
    let mut i = 0;
    while i < n {
        let e = m.r32(m.r32(obj + 0xf0) + 4 * i as u32 + 4);
        if m.r32(e + 0x44) == 0 {
            m.w32(tf + 0x14 + 4 * i as u32, e);
        } else {
            let rec = tf + 0x34 + 0x48 * i as u32;
            m.w32(rec + 0x40, m.r32(e + 0x40));
            m.w32(tf + 0x14 + 4 * i as u32, rec);
            let at = m.r32(tf + 4);
            n = m.r32(tf + 8) as i32;
            for k in 0..3 {
                m.w16(tf + 0x36 + 2 * k, 0xffff);
            }
            let list = m.r32(e + 0x44);
            m.w16(rec, m.r16(list.wrapping_add(at.wrapping_mul(4)) + 4));
        }
        i += 1;
    }
}

/// `TexFlip_SetFrame` 0x142c78(tf, frame): a negative frame is 1, or with more than two frames a `Rand_Fx` draw
/// in [1, count) rounded up; then kept below the count (+0xc). Stored at +4.
pub fn tex_flip_set_frame(m: &mut Mem, tf: u32, frame: i32) {
    let mut f = frame;
    let mut k = m.r32(tf + 0xc) as i32;
    if f < 0 {
        f = 1;
        if 2 < k {
            let r = rand_fx(m);
            let x = (F(k as f32) - F(1.0)) * (F(f32::from_bits(r & 0x7f_ffff | 0x3f80_0000)) - F(1.0)) + F(1.0);
            let mut g = F(cvt_w(x) as f32);
            if g.ee() < x.ee() {
                g = g + F(1.0);
            }
            f = cvt_w(g);
            k = m.r32(tf + 0xc) as i32;
        }
    }
    if k <= f {
        f = k - 1;
    }
    m.w32(tf + 4, f as u32);
}

/// `cTexFlipNode::Update` 0x1430b8(node) on the game's memory (`texanim::TexFlipNode::update`): the contact cooldown
/// (+0x50) down; the life (+0x38) down, at 0 the node finished (its table's +0xb4 with 1); then with a rate (+0x40)
/// above 0 the clock (+0x3c) on by it, and each time it passes 1 the frame (+0x48) stepped by the mode (+0x34): 0
/// forward or back (+0x4c), wrapping at the flip's count (+0x64), or a random frame (+0x54; `Rand_Fx` 0x23d4a8, the
/// mantissa as a fraction of count − 1, rounded up); 1 a flicker (mode 2, the rate 1/6); 2 back to 1 with a random
/// rate (the base +0x44 × (0.25 + 0.75 × random)); the frame set on the flip (+0x58, `TexFlip_SetFrame`)
pub fn tex_flip_node_update(m: &mut Mem, env: &mut dyn TrigEnv, node: u32) {
    let cd = m.r32(node + 0x50) as i32;
    if 0 < cd {
        m.w32(node + 0x50, (cd - 1) as u32);
    }
    let life = m.r32(node + 0x38) as i32;
    if 0 < life {
        m.w32(node + 0x38, (life - 1) as u32);
        if life - 1 == 0 {
            vcall(m, env, node, 0xb4, &[1], &[]);
            return;
        }
    }
    let rate = F(f32::from_bits(m.r32(node + 0x40)));
    if rate.ee() <= 0.0 {
        return;
    }
    let one = F(1.0);
    let acc = F(f32::from_bits(m.r32(node + 0x3c))) + rate;
    m.w32(node + 0x3c, acc.0.to_bits());
    if acc.ee() < one.ee() {
        return;
    }
    let mode = m.r32(node + 0x34);
    m.w32(node + 0x3c, (acc - one).0.to_bits());
    let frame = |m: &Mem| m.r32(node + 0x48) as i32;
    let count = |m: &Mem| m.r32(node + 0x64) as i32;
    let unit = |m: &mut Mem, env: &mut dyn TrigEnv| {
        let r = env.call(m, crate::aiobj::RAND_FX, &[], &[]);
        F(f32::from_bits(r & 0x7f_ffff | 0x3f80_0000)) - one
    };
    match mode {
        0 => {
            let n = count(m);
            if m.r32(node + 0x54) != 0 && 1 < n {
                let u = unit(m, env);
                let v = (F((n - 1) as f32) - F(0.0)) * u + F(0.0);
                let mut f = F(cvt_w(v) as f32);
                if f.ee() < v.ee() {
                    f = f + one;
                }
                m.w32(node + 0x48, cvt_w(f) as u32);
            } else if m.r32(node + 0x4c) == 0 {
                let f = frame(m) + 1;
                m.w32(node + 0x48, f as u32);
                if count(m) <= f {
                    m.w32(node + 0x48, 0);
                }
            } else {
                let f = frame(m) - 1;
                m.w32(node + 0x48, f as u32);
                if f < 0 {
                    m.w32(node + 0x48, (count(m) - 1) as u32);
                }
            }
        }
        1 => {
            m.w32(node + 0x34, 2);
            let f = frame(m) + 1;
            m.w32(node + 0x48, f as u32);
            m.w32(node + 0x40, 0x3e2a_aaab);
            if count(m) <= f {
                m.w32(node + 0x48, 0);
            }
        }
        2 => {
            let u = unit(m, env);
            let f = frame(m) + 1;
            m.w32(node + 0x34, 1);
            m.w32(node + 0x48, f as u32);
            let base = F(f32::from_bits(m.r32(node + 0x44)));
            m.w32(node + 0x40, (base * (u * F(0.75) + F(0.25))).0.to_bits());
            if count(m) <= f {
                m.w32(node + 0x48, 0);
            }
        }
        _ => {}
    }
    tex_flip_set_frame(m, node + 0x58, frame(m));
}

/// `cTexFlipNode::OnMessage` 0x1433d8(node, kind; f12 the value): 2 a frame (0 to below 9, rounded up) kept (+0x48)
/// and set on the flip (+0x58, `TexFlip_SetFrame`), 1 the rate (+0x40), 3 the next frame (back to 1 at the flip's
/// count, +0x64) set, 4 shown (+0x2d0) when the value is not 0; the others `cControllerNode::OnMessage` 0x13aa48
pub fn tex_flip_node_on_message(m: &mut Mem, env: &mut dyn TrigEnv, node: u32, kind: u32, v: f32) {
    let v = F(v);
    match kind as i32 {
        2 => {
            if F(0.0).ee() <= v.ee() && v.ee() < F(9.0).ee() {
                let mut f = F(cvt_w(v) as f32);
                if f.ee() < v.ee() {
                    f = f + F(1.0);
                }
                let f = cvt_w(f);
                m.w32(node + 0x48, f as u32);
                tex_flip_set_frame(m, node + 0x58, f);
            }
        }
        1 => m.w32(node + 0x40, v.0.to_bits()),
        3 => {
            let f = m.r32(node + 0x48).wrapping_add(1);
            m.w32(node + 0x48, f);
            if m.r32(node + 0x64) as i32 <= f as i32 {
                m.w32(node + 0x48, 1);
            }
            tex_flip_set_frame(m, node + 0x58, m.r32(node + 0x48) as i32);
        }
        4 => m.w32(node + 0x2d0, (v.0 != 0.0) as u32),
        _ => {
            env.call(m, 0x13aa48, &[node, kind], &[v.0]);
        }
    }
}

/// `cEmitterNode::cEmitterNode` 0x147cf8(node, list, inst, op): a `cBxTypeObjNode` (0x17d048, type 0x3eb), its
/// table, the object (+0x18) and the op (+0x1c); its particle system (+0x20, `ParticleNode_InitMem` 0x1d8488 does
/// nothing) made from the object's matrix and the op's record (+0xc; none without an op)
pub fn emitter_node_new(m: &mut Mem, node: u32, l: u32, inst: u32, op: u32) -> u32 {
    bxlist::type_node_new(m, node, l, EMITTER_TYPE);
    m.w32(node + 8, VT_EMITTER_NODE);
    m.w32(node + 0x18, inst);
    m.w32(node + 0x1c, op);
    let rec = if op == 0 { 0 } else { op + 0xc };
    particle_sys_create(m, node + 0x20, inst, rec);
    node
}

/// `ParticleSys_Create` 0x1d8490(ps, mat, rec) on the memory: [`emitter::create`] on the 0x170 bytes at `ps`, the
/// 4×4 matrix at `mat` and the 51 words at `rec`, drawing from `Rand_Fx`
pub fn particle_sys_create(m: &mut Mem, ps: u32, mat: u32, rec: u32) {
    let mut sys: Vec<u32> = (0..emitter::SYS_WORDS as u32).map(|k| m.r32(ps + 4 * k)).collect();
    let mut mx = [[0f32; 4]; 4];
    for (r, row) in mx.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = f32::from_bits(m.r32(mat + 16 * r as u32 + 4 * c as u32));
        }
    }
    let mut words = [0u32; 51];
    for (k, w) in words.iter_mut().enumerate() {
        *w = m.r32(rec + 4 * k as u32);
    }
    {
        let mut draw = || rand_fx(m);
        emitter::create(&mut sys, &mx, &words, &mut draw);
    }
    for (k, w) in sys.iter().enumerate() {
        m.w32(ps + 4 * k as u32, *w);
    }
}
