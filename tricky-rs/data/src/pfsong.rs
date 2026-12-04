//! A Pathfinder song as it is on the disc (board row X6b): its graph (`.mpf`, "PFDx" version 0x103) and its audio
//! (`.mus`: one EA `SCHl` stream of EA-XA blocks per segment), read in memory for the app's music player.
//!
//! Proven: the graph's layout as Pathfinder reads it (`tricky_game::pf`, `PF_LoadTrack`, its node records, the event
//! grid, actions and routers) and the stream's layout as the sound driver reads it (`SndSound_ParseHeader` 0x2d60b0
//! for the `SCHl` tags, `SndStream_OnDataChunk` 0x2d1e88 for the `SCDl` blocks: the sample count, one offset per
//! channel, each channel's two history samples then 15-byte EA-XA frames, `SndXa_DecodeFrames` 0x2e28c8).
//! Checked against `tools/music/musicbig.py` + `pack.py`'s export (`audio/pf/<song>/graph.json`).

use std::collections::BTreeMap;

/// One graph node: its segment number (0 the start, below 0 an end), its column in the event grid (`flags & 0x7f`),
/// its loop count, its router (1-based, 0 none) and its branches (path value low, high, destination node).
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub seg: i16,
    pub track: u8,
    pub col: u8,
    pub lp: u8,
    pub router: u8,
    pub branches: Vec<(i8, i8, i16)>,
}

/// The `.mpf` graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    /// `events[track][event][column]`: the action's index
    pub events: Vec<Vec<Vec<u8>>>,
    /// (volume, flags, target node)
    pub actions: Vec<(u8, u8, i16)>,
    /// (source node, destination node) pairs per router
    pub routers: Vec<Vec<(i32, i32)>>,
    /// per track, per segment (from 1): (byte offset in the `.mus`, length in ms)
    pub segments: Vec<Vec<(u32, u32)>>,
}

fn u16le(d: &[u8], o: usize) -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) }
fn u32le(d: &[u8], o: usize) -> Option<u32> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) }

/// Parse a "PFDx" version 0x103 graph.
pub fn parse_mpf(d: &[u8]) -> Option<Graph> {
    if d.get(..4)? != b"xDFP" || u16le(d, 4)? != 0x103 {
        return None;
    }
    let (ntr, ncol, nev, nact, nrt) = (d[0xd] as usize, d[0xe] as usize, d[0xf] as usize, d[0x10] as usize, d[0x11] as usize);
    let n = u16le(d, 0x12)? as usize;
    let offs: Vec<usize> = (0..n).map(|i| u16le(d, 0x24 + 2 * i).map(|w| w as usize * 4)).collect::<Option<_>>()?;
    let mut nodes = Vec::with_capacity(n);
    for &o in &offs {
        let nb = *d.get(o + 0xb)? as usize;
        let branches = (0..nb)
            .map(|k| { let b = o + 0xc + 4 * k; Some((*d.get(b)? as i8, *d.get(b + 1)? as i8, u16le(d, b + 2)? as i16)) })
            .collect::<Option<_>>()?;
        nodes.push(Node { seg: u16le(d, o)? as i16, track: d[o + 2], col: d[o + 3] & 0x7f, lp: d[o + 9], router: d[o + 10], branches });
    }
    let last = *offs.last()?;
    let mut p = last + 0xc + *d.get(last + 0xb)? as usize * 4;
    let grid = d.get(p..p + ntr * nev * ncol)?;
    let events = (0..ntr).map(|t| (0..nev).map(|e| grid[(t * nev + e) * ncol..][..ncol].to_vec()).collect()).collect();
    p += (ntr * nev * ncol + 3) & !3;
    let actions = (0..nact).map(|i| Some((*d.get(p + 4 * i)?, *d.get(p + 4 * i + 1)?, u16le(d, p + 4 * i + 2)? as i16))).collect::<Option<_>>()?;
    p += nact * 4;
    let rofs: Vec<usize> = (0..=nrt).map(|k| u32le(d, p + 4 * k).map(|x| x as usize)).collect::<Option<_>>()?;
    let mut routers = Vec::with_capacity(nrt);
    for k in 1..=nrt {
        routers.push((rofs[k - 1]..rofs[k]).map(|j| {
            let e = u32le(d, 4 * j)?;
            Some(((e >> 16) as u16 as i16 as i32, (e & 0xffff) as i32))
        }).collect::<Option<_>>()?);
    }
    let tofs: Vec<usize> = (0..ntr).map(|t| u32le(d, rofs[nrt] * 4 + 4 * t).map(|x| x as usize * 4)).collect::<Option<_>>()?;
    let mut segments = Vec::with_capacity(ntr);
    for t in 0..ntr {
        let (a, b) = (tofs[t], if t + 1 < ntr { tofs[t + 1] } else { d.len() });
        segments.push((0..(b.saturating_sub(a)) / 8).map(|k| Some((u32le(d, a + 8 * k)? * 4, u32le(d, a + 8 * k + 4)?))).collect::<Option<_>>()?);
    }
    Some(Graph { nodes, events, actions, routers, segments })
}

/// One `SCHl` stream at `mus[at]` decoded: (rate, channels, interleaved samples). EA-XA (codec 0x0a) only, as every
/// Tricky song is.
pub fn decode_stream(mus: &[u8], at: usize) -> Option<(u32, usize, Vec<i16>)> {
    let (rate, ch, codec, end) = schl_header(mus, at)?;
    if codec != 0x0a {
        return None;
    }
    let ch = ch.max(1);
    let mut chans: Vec<Vec<i16>> = vec![Vec::new(); ch];
    let mut p = end;
    while p + 8 <= mus.len() {
        let tag = &mus[p..p + 4];
        let size = u32le(mus, p + 4)? as usize;
        if size < 8 {
            break;
        }
        if tag == b"SCDl" {
            let ns = u32le(mus, p + 8)? as usize;
            for (c, out) in chans.iter_mut().enumerate() {
                let a = p + 12 + 4 * ch + u32le(mus, p + 12 + 4 * c)? as usize;
                let h1 = i16::from_le_bytes(mus.get(a..a + 2)?.try_into().ok()?) as i32;
                let h2 = i16::from_le_bytes(mus.get(a + 2..a + 4)?.try_into().ok()?) as i32;
                out.extend(crate::bnk::decode_eaxa_from(mus, a + 4, ns, h1, h2));
            }
        }
        p += size;
        if tag == b"SCEl" {
            break;
        }
    }
    let frames = chans.iter().map(Vec::len).min().unwrap_or(0);
    let mut pcm = Vec::with_capacity(frames * ch);
    for i in 0..frames {
        for c in &chans {
            pcm.push(c[i]);
        }
    }
    Some((rate, ch, pcm))
}

/// The `SCHl` header at `d[at]` as `SndSound_ParseHeader` 0x2d60b0 reads it: the rate (tag 0x84, 22050), channels
/// (0x82, 1) and codec (0xa0, 5), and where the first chunk after it starts.
fn schl_header(d: &[u8], at: usize) -> Option<(u32, usize, u32, usize)> {
    if d.get(at..at + 4)? != b"SCHl" {
        return None;
    }
    let (mut rate, mut ch, mut codec) = (22050u32, 1usize, 5u32);
    let end = at + u32le(d, at + 4)? as usize;
    let mut p = at + 12; // "PT" and two bytes
    while p < end {
        match *d.get(p)? {
            0xff => break,
            0xfc..=0xfe => p += 1,
            tag => {
                let mut size = *d.get(p + 1)? as usize;
                p += 2;
                if size == 0xff {
                    size = u32::from_be_bytes(d.get(p..p + 4)?.try_into().ok()?) as usize;
                    p += 4;
                }
                let v = d.get(p..p + size.min(4))?.iter().fold(0u32, |v, &b| v << 8 | b as u32);
                match tag {
                    0x84 => rate = v,
                    0x82 => ch = v as usize,
                    0xa0 => codec = v,
                    _ => {}
                }
                p += size;
            }
        }
    }
    Some((rate, ch, codec, end))
}

/// A whole song for the player: the graph, and the audio of every segment that a node plays (track 0's nodes with
/// a segment number above 0), concatenated in segment order, with each one's (first frame, frames).
pub struct Song {
    pub graph: Graph,
    pub rate: u32,
    pub channels: usize,
    pub pcm: Vec<i16>,
    pub segs: BTreeMap<i16, (usize, usize)>,
}

pub fn load(mpf: &[u8], mus: &[u8]) -> Option<Song> {
    let graph = parse_mpf(mpf)?;
    let mut want: BTreeMap<i16, u32> = BTreeMap::new();
    for n in &graph.nodes {
        if n.seg > 0 {
            want.insert(n.seg, graph.segments.get(n.track as usize)?.get(n.seg as usize - 1)?.0);
        }
    }
    let (mut rate, mut channels, mut pcm, mut segs) = (0, 0, Vec::new(), BTreeMap::new());
    for (seg, off) in want {
        let (r, c, s) = decode_stream(mus, off as usize)?;
        (rate, channels) = (r, c);
        segs.insert(seg, (pcm.len() / c, s.len() / c));
        pcm.extend(s);
    }
    Some(Song { graph, rate, channels, pcm, segs })
}

#[cfg(test)]
mod tests {
    /// Against `tools/music/mus2wav.py`'s export of the same song (TRICKY_PF_EXPORT = `<dir>` holding `<song>.mpf`,
    /// `<song>.mus` and mus2wav's `out/` (song.json, node_###.wav); TRICKY_PF_SONG = the song's name; skipped
    /// without them): every node's graph and every segment's samples.
    #[test]
    fn song_matches_the_mus2wav_export() {
        let (Ok(dir), Ok(name)) = (std::env::var("TRICKY_PF_EXPORT"), std::env::var("TRICKY_PF_SONG")) else { return };
        let dir = std::path::PathBuf::from(dir);
        let mpf = std::fs::read(dir.join(format!("{name}.mpf"))).unwrap();
        let mus = std::fs::read(dir.join(format!("{name}.mus"))).unwrap();
        let song = super::load(&mpf, &mus).expect("song");
        let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("out/song.json")).unwrap()).unwrap();
        let int = |v: &serde_json::Value| v.as_i64().unwrap();
        let nodes = j["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), song.graph.nodes.len());
        let mut compared = 0;
        for (n, g) in nodes.iter().zip(&song.graph.nodes) {
            assert_eq!(int(&n["seg"]) as i16, g.seg);
            assert_eq!(int(&n["flags"]) as u8 & 0x7f, g.col);
            assert_eq!((int(&n["loop"]) as u8, int(&n["router"]) as u8), (g.lp, g.router));
            let br: Vec<(i8, i8, i16)> = n["branches"].as_array().unwrap().iter().map(|b| (int(&b["lo"]) as i8, int(&b["hi"]) as i8, int(&b["dest"]) as i16)).collect();
            assert_eq!(br, g.branches);
            if let Some(w) = n.get("wav").and_then(|w| w.as_str()) {
                let wav = std::fs::read(dir.join("out").join(w)).unwrap();
                let want: Vec<i16> = wav[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                let (a, len) = song.segs[&g.seg];
                let ch = song.channels;
                assert_eq!(&song.pcm[a * ch..(a + len) * ch], &want[..], "node {} (segment {})", int(&n["id"]), g.seg);
                assert_eq!(int(&n["rate"]) as u32, song.rate);
                compared += 1;
            }
        }
        assert!(compared > 0);
        let ev: Vec<Vec<u8>> = j["events"][0].as_array().unwrap().iter().map(|e| e.as_array().unwrap().iter().map(|x| int(x) as u8).collect()).collect();
        assert_eq!(ev, song.graph.events[0]);
        let acts: Vec<(u8, i16)> = j["actions"].as_array().unwrap().iter().map(|a| (int(&a["flags"]) as u8, int(&a["target"]) as i16)).collect();
        assert_eq!(acts, song.graph.actions.iter().map(|a| (a.1, a.2)).collect::<Vec<_>>());
        let rts: Vec<Vec<(i32, i32)>> = j["routers"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|p| (int(&p["src"]) as i32, int(&p["dst"]) as i32)).collect()).collect();
        assert_eq!(rts, song.graph.routers);
    }
}
