//! Writes every shape of an `.ssh` from the disc as raw RGBA (row E3b check):
//! `cargo run -p tricky-data --example ssh_dump -- <image> <path> <out dir> [archive]` (the archive mounted first, as
//! `data/models/gari.big` for a course's textures) writes `<name>.rgba` (u32 w, u32 h, pixels).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut files = tricky_data::big::Files::new(tricky_data::disc::Disc::open(&a[1]).expect("mount"));
    files.mount_game_archives().expect("archives");
    if let Some(big) = a.get(4) {
        files.mount(big).expect("archive");
    }
    let bytes = files.load(&a[2]).expect("read").expect("not found");
    let ssh = tricky_data::ssh::SshFile::open(&bytes).expect("ssh");
    for s in &ssh.shapes {
        let Some(img) = &s.image else { continue };
        let mut out = (img.width as u32).to_le_bytes().to_vec();
        out.extend((img.height as u32).to_le_bytes());
        out.extend(&img.rgba);
        // the course's shapes have no long name: their short one (the shape's number)
        let name = if s.name().is_empty() { s.short.to_string() } else { s.name().replace('/', "_") };
        std::fs::write(format!("{}/{}.rgba", a[3], name), out).unwrap();
        println!("{} {} {}x{}", s.short, s.name(), img.width, img.height);
    }
}
