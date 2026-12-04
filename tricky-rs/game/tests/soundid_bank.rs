//! Function-runner check for row X6d: `SoundId_ToBankProgram` 0x22d8a8 against
//! `tricky_game::worldemitter::sound_id_to_bank_program`, for every id 0..0x200.

use r5900::Runner;
use tricky_game::worldemitter as we;

#[test]
fn sound_id_to_bank_program_matches_the_game() {
    let Some(mut r) = Runner::from_env() else { return };
    r.allow(0x22e388); // SoundId_IsAmbient
    r.allow(0x22e3f0); // SoundId_IsAmbientExtra
    let (kind, prog) = (0x0150_0000u32, 0x0150_0010u32);
    for id in 0..0x200u32 {
        r.mem.write_u32(kind, 0xdead);
        r.mem.write_u32(prog, 0xdead);
        for (k, v) in [0u32, id, kind, prog].into_iter().enumerate() {
            r.cpu.set_gpr(4 + k, v as i32 as i64 as u64);
        }
        r.call(0x22d8a8).unwrap();
        assert_eq!(r.cpu.gpr(2) as u32, 1, "id {id:#x}: return");
        let got = (r.mem.read_u32(kind), r.mem.read_u32(prog));
        let (k, p) = we::sound_id_to_bank_program(id);
        assert_eq!(got, (k, p.unwrap_or(0xdead)), "id {id:#x}");
    }
}
