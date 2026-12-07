//! The small films (board row G11a1): `.SSS` files (`DATA/VIDEO/*.SSS`, the courses' previews; the trick book's in
//! `DATA/VIDEO/TB/*.BIG`), as `cVideoStreamMan` plays them.
//!
//! A film is a run of chunks, each an 8-byte head (the tag `SSSF`, then the chunk's size with the head, little
//! endian) and one frame: a shape (`.ssh` block) of type 0x60, a DXT1 picture. `VideoStreamMan_UpdateFrame`
//! 0x1ffa88 takes the stream's next chunk (EA's stream library, 0x2c7a28) at the film's rate (60 / the frames a
//! second given to `VideoStream_Open` 0x1ff990, 1..30) and hands chunk + 8 to `VideoStreamMan_DecodeFrame`
//! 0x1ff928, which sets the shape's type byte to 0x60, unpacks it with `Shape_Unpack` 0x2c2318 and copies the
//! pixels (past the 16-byte header) into the film's texture.
//!
//! `Shape_Unpack`'s converted types: 0x60 (DXT1), 0x61 and 0x62 (the same 8-byte colour blocks, 16 bytes apart:
//! DXT3 and DXT5 with their alpha halves skipped) become a 16-byte header (the source's, its type byte
//! `Shape_PixelFormatIndex(0xf)`, 3) and 16-bit PS2 pixels (`0x8000 | b << 10 | g << 5 | r`) decoded by
//! `Compress_Decode18Rows` 0x2c2bf8 ([`crate::compress::decode18_rows`]); the buffer is the width × (2 bytes for
//! 0x60, 4 for 0x61 and 0x62) × the height. For 0x61 and 0x62 only its first half is written (2-byte pixels); the
//! game leaves the rest as the allocator gave it, the port zeros (STANDIN; the disc's films are all 0x60). Its
//! packed types (bit 0x80) use the compression codecs and are not read here.

/// A film's chunks: (the tag, the frame's bytes past the 8-byte head), until a chunk doesn't fit
pub fn chunks(film: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= film.len() {
        let tag = [film[pos], film[pos + 1], film[pos + 2], film[pos + 3]];
        let size = u32::from_le_bytes([film[pos + 4], film[pos + 5], film[pos + 6], film[pos + 7]]) as usize;
        if size < 8 || pos + size > film.len() {
            break;
        }
        out.push((tag, &film[pos + 8..pos + size]));
        pos += size;
    }
    out
}

/// A film's frames (its `SSSF` chunks' shapes)
pub fn frames(film: &[u8]) -> Vec<&[u8]> {
    chunks(film).into_iter().filter(|(t, _)| t == b"SSSF").map(|(_, f)| f).collect()
}

/// `Shape_Unpack` 0x2c2318 for an unpacked shape: the converted types 0x60..0x62 decoded (see the module); any other
/// type as it is
pub fn unpack(shape: &[u8]) -> Vec<u8> {
    if shape.len() < 0x10 {
        return shape.to_vec();
    }
    let ty = shape[0];
    let (mode, bytes) = match ty {
        0x60 => (1, 0x10),
        0x61 => (3, 0x20),
        0x62 => (5, 0x20),
        _ => return shape.to_vec(),
    };
    let width = i16::from_le_bytes([shape[4], shape[5]]) as i32;
    let height = i16::from_le_bytes([shape[6], shape[7]]) as i32;
    let size = (width.wrapping_mul(bytes) >> 3).wrapping_mul(height);
    let mut out = shape[..0x10].to_vec();
    let mut pixels = Vec::new();
    crate::compress::decode18_rows(&shape[0x10..], &mut pixels, width, size, mode);
    pixels.resize(size.max(0) as usize, 0);
    out.extend_from_slice(&pixels);
    out[0] = 3;
    out
}

/// `VideoStreamMan_DecodeFrame` 0x1ff928: the frame's pixels (type byte 0x60 first, then unpacked, past the header)
pub fn decode_frame(frame: &[u8]) -> Vec<u8> {
    let mut f = frame.to_vec();
    if let Some(b) = f.first_mut() {
        *b = 0x60;
    }
    let u = unpack(&f);
    u.get(0x10..).map(|p| p.to_vec()).unwrap_or_default()
}

/// A frame's size in pixels (the shape's +4 and +6)
pub fn frame_size(frame: &[u8]) -> (usize, usize) {
    if frame.len() < 8 {
        return (0, 0);
    }
    (i16::from_le_bytes([frame[4], frame[5]]).max(0) as usize, i16::from_le_bytes([frame[6], frame[7]]).max(0) as usize)
}

/// 16-bit PS2 pixels (`a << 15 | b << 10 | g << 5 | r`) as RGBA, 8 bits each (5-bit channels widened, alpha 0 or 255)
pub fn rgba(pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len() * 2);
    for p in pixels.chunks_exact(2) {
        let v = u16::from_le_bytes([p[0], p[1]]);
        let wide = |c: u16| ((c << 3) | (c >> 2)) as u8;
        out.extend_from_slice(&[wide(v & 0x1f), wide(v >> 5 & 0x1f), wide(v >> 10 & 0x1f), if v & 0x8000 != 0 { 255 } else { 0 }]);
    }
    out
}

/// MPEG-2 sequence header metadata (`00 00 01 B3`, ISO/IEC 13818-2) read from an `.MPC` `MPCh` stream (row G11a2a).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mpeg2SeqHeader {
    pub width: u16,
    pub height: u16,
    pub aspect_ratio_code: u8,
    pub frame_rate_code: u8,
}

impl Mpeg2SeqHeader {
    /// Nominal frame rate in Hz from MPEG-2 `frame_rate_code` (ISO/IEC 13818-2 Table 6-4).
    pub fn fps(&self) -> f32 {
        match self.frame_rate_code {
            1 => 24000.0 / 1001.0,
            2 => 24.0,
            3 => 25.0,
            4 => 30000.0 / 1001.0,
            5 => 30.0,
            6 => 50.0,
            7 => 60000.0 / 1001.0,
            8 => 60.0,
            _ => 0.0,
        }
    }
}

/// Decoded interleaved EA `SCHl`/`SCCl`/`SCDl`/`SCEl` audio track from an `.MPC` film (row G11a2a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MpcAudio {
    pub rate: u32,
    pub channels: usize,
    /// Interleaved 16-bit signed PCM samples.
    pub pcm: Vec<i16>,
    /// Optional `SCCl` chunk frame/block count if present.
    pub scc_count: Option<u32>,
}

/// Demuxed `.MPC` movie (`cPS2VideoPlayer` `0x2ba560` / `VideoPlayer_FeedMpeg` `0x2ba300`, row G11a2a):
/// raw MPEG-2 elementary video stream from `MPCh` chunks (terminated by sequence end `00 00 01 B7`),
/// parsed sequence header, picture count, and decoded EA `SCHl`/`SCDl` audio.
#[derive(Clone, Debug)]
pub struct MpcFilm {
    pub seq: Option<Mpeg2SeqHeader>,
    pub mpeg: Vec<u8>,
    pub mpch_chunks: usize,
    pub picture_count: usize,
    pub audio: Option<MpcAudio>,
}

/// Find and parse the first MPEG-2 sequence header (`00 00 01 B3`) in an elementary stream.
pub fn parse_mpeg2_seq_header(es: &[u8]) -> Option<Mpeg2SeqHeader> {
    for i in 0..es.len().saturating_sub(7) {
        if es[i] == 0x00 && es[i + 1] == 0x00 && es[i + 2] == 0x01 && es[i + 3] == 0xb3 {
            let width = ((es[i + 4] as u16) << 4) | ((es[i + 5] as u16) >> 4);
            let height = (((es[i + 5] as u16) & 0x0f) << 8) | (es[i + 6] as u16);
            let aspect_ratio_code = es[i + 7] >> 4;
            let frame_rate_code = es[i + 7] & 0x0f;
            return Some(Mpeg2SeqHeader { width, height, aspect_ratio_code, frame_rate_code });
        }
    }
    None
}

/// Demux an `.MPC` movie file (`cPS2VideoPlayer::vf1_2ba560` `0x2ba560` / `VideoPlayer_FeedMpeg` `0x2ba300`):
/// concatenates every `MPCh` payload into an MPEG-2 elementary stream (appending the `00 00 01 B7` sequence end code
/// as `VideoPlayer_FeedMpeg` does at EOF), parses its sequence header and picture count, and decodes the interleaved
/// `SCHl`/`SCCl`/`SCDl`/`SCEl` audio stream via `pfsong::decode_stream`.
pub fn demux_mpc(film: &[u8]) -> MpcFilm {
    let mut mpeg = Vec::new();
    let mut mpch_chunks = 0usize;
    let mut schl_off: Option<usize> = None;
    let mut scc_count: Option<u32> = None;
    let mut pos = 0usize;
    while pos + 8 <= film.len() {
        let tag = &film[pos..pos + 4];
        let size = u32::from_le_bytes([film[pos + 4], film[pos + 5], film[pos + 6], film[pos + 7]]) as usize;
        if size < 8 || pos + size > film.len() {
            break;
        }
        let body = &film[pos + 8..pos + size];
        match tag {
            b"MPCh" => {
                mpeg.extend_from_slice(body);
                mpch_chunks += 1;
            }
            b"SCHl" if schl_off.is_none() => {
                schl_off = Some(pos);
            }
            b"SCCl" if body.len() >= 4 => {
                scc_count = Some(u32::from_le_bytes([body[0], body[1], body[2], body[3]]));
            }
            _ => {}
        }
        pos += size;
    }
    if mpch_chunks > 0 && !mpeg.ends_with(&[0x00, 0x00, 0x01, 0xb7]) {
        // `VideoPlayer_FeedMpeg` 0x2ba300 feeds `0xb701_0000` (MPEG-2 sequence end code) at stream end.
        mpeg.extend_from_slice(&[0x00, 0x00, 0x01, 0xb7]);
    }
    let seq = parse_mpeg2_seq_header(&mpeg);
    let picture_count = mpeg.windows(4).filter(|w| *w == [0x00, 0x00, 0x01, 0x00]).count();
    let audio = schl_off
        .and_then(|off| crate::pfsong::decode_stream(film, off))
        .map(|(rate, channels, pcm)| MpcAudio { rate, channels, pcm, scc_count });
    MpcFilm { seq, mpeg, mpch_chunks, picture_count, audio }
}

/// One decoded `.MPC` video frame in tightly-packed RGBA8 (`width * height * 4` bytes, row G11a2b).
#[derive(Clone, Debug)]
pub struct MpcFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// Convert a planar MPEG-2 YCbCr [`oxideav_mpeg12video::frame_assembly::FrameBuffer`] into tightly-packed RGBA8
/// using BT.601 studio-swing coefficients (matching PS2 IPU CSC).
fn frame_buffer_to_rgba(fb: &oxideav_mpeg12video::frame_assembly::FrameBuffer) -> MpcFrame {
    let w = fb.width;
    let h = fb.height;
    let (cw, ch) = fb.visible_chroma_dims();
    let y_stride = fb.y.width();
    let c_stride = fb.cb.width();
    let y_buf = fb.y.samples();
    let cb_buf = fb.cb.samples();
    let cr_buf = fb.cr.samples();
    let (sx, sy) = oxideav_mpeg12video::frame_assembly::chroma_shift(fb.chroma_format);
    let mut rgba = vec![255u8; w * h * 4];
    for row in 0..h {
        let cy = (row >> sy).min(ch.saturating_sub(1));
        let y_row = row * y_stride;
        let c_row = cy * c_stride;
        let dst_row = row * w * 4;
        for col in 0..w {
            let cx = (col >> sx).min(cw.saturating_sub(1));
            let y = (y_buf[y_row + col] as i32 - 16).max(0);
            let cb = cb_buf[c_row + cx] as i32 - 128;
            let cr = cr_buf[c_row + cx] as i32 - 128;
            let c = 298 * y;
            let r = ((c + 409 * cr + 128) >> 8).clamp(0, 255) as u8;
            let g = ((c - 100 * cb - 208 * cr + 128) >> 8).clamp(0, 255) as u8;
            let b = ((c + 516 * cb + 128) >> 8).clamp(0, 255) as u8;
            let o = dst_row + col * 4;
            rgba[o] = r;
            rgba[o + 1] = g;
            rgba[o + 2] = b;
            rgba[o + 3] = 255;
        }
    }
    MpcFrame { width: w, height: h, rgba }
}

/// Downmix an `.MPC` audio track to interleaved stereo `i16` PCM (1ch -> duplicate, 2ch -> copy, 6ch -> ITU-R BS.775
/// stereo fold-down for surround films like `SSXINTRO.MPC`).
pub fn downmix_mpc_audio_stereo(audio: &MpcAudio) -> Vec<i16> {
    let ch = audio.channels.max(1);
    let frames = audio.pcm.len() / ch;
    let mut out = Vec::with_capacity(frames * 2);
    match ch {
        1 => {
            for &s in &audio.pcm {
                out.push(s);
                out.push(s);
            }
        }
        2 => out.extend_from_slice(&audio.pcm),
        6 => {
            for f in audio.pcm.chunks_exact(6) {
                let l = f[0] as f32 + 0.7071 * f[2] as f32 + 0.7071 * f[4] as f32;
                let r = f[1] as f32 + 0.7071 * f[2] as f32 + 0.7071 * f[5] as f32;
                out.push(l.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
                out.push(r.clamp(i16::MIN as f32, i16::MAX as f32) as i16);
            }
        }
        _ => {
            for f in audio.pcm.chunks_exact(ch) {
                out.push(f[0]);
                out.push(f[1.min(ch - 1)]);
            }
        }
    }
    out
}

/// Streaming `.MPC` movie decoder (`cPS2VideoPlayer` `0x2ba560` / `VideoPlayer_FeedMpeg` `0x2ba300`, row G11a2b):
/// feeds `MPCh` chunks incrementally into pure-Rust `oxideav_mpeg12video::SequenceDecoder` and exposes the decoded
/// `SCHl`/`SCDl` audio track.
pub struct MpcDecoder {
    raw: Vec<u8>,
    mpch_ranges: Vec<(usize, usize)>,
    next_chunk: usize,
    finished: bool,
    seq: Option<Mpeg2SeqHeader>,
    decoder: oxideav_mpeg12video::SequenceDecoder,
    audio: Option<MpcAudio>,
}

impl MpcDecoder {
    /// Open an `.MPC` file buffer for streaming MPEG-2 video + EA-XA audio playback.
    pub fn open(raw: Vec<u8>) -> Self {
        let mut mpch_ranges = Vec::new();
        let mut schl_off: Option<usize> = None;
        let mut scc_count: Option<u32> = None;
        let mut seq: Option<Mpeg2SeqHeader> = None;
        let mut pos = 0usize;
        while pos + 8 <= raw.len() {
            let tag = &raw[pos..pos + 4];
            let size = u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
            if size < 8 || pos + size > raw.len() {
                break;
            }
            let start = pos + 8;
            let end = pos + size;
            match tag {
                b"MPCh" => {
                    if seq.is_none() {
                        seq = parse_mpeg2_seq_header(&raw[start..end]);
                    }
                    mpch_ranges.push((start, end));
                }
                b"SCHl" if schl_off.is_none() => schl_off = Some(pos),
                b"SCCl" if end - start >= 4 => {
                    scc_count = Some(u32::from_le_bytes([raw[start], raw[start + 1], raw[start + 2], raw[start + 3]]));
                }
                _ => {}
            }
            pos = end;
        }
        let audio = schl_off
            .and_then(|off| crate::pfsong::decode_stream(&raw, off))
            .map(|(rate, channels, pcm)| MpcAudio { rate, channels, pcm, scc_count });
        Self {
            raw,
            mpch_ranges,
            next_chunk: 0,
            finished: false,
            seq,
            decoder: oxideav_mpeg12video::SequenceDecoder::with_concealment(),
            audio,
        }
    }

    /// Nominal frame rate from the MPEG-2 sequence header (defaults to 29.97 fps NTSC).
    pub fn fps(&self) -> f32 {
        self.seq.map(|s| s.fps()).filter(|&f| f > 0.0).unwrap_or(30000.0 / 1001.0)
    }

    /// Nominal frame dimensions `(width, height)` from the MPEG-2 sequence header.
    pub fn dimensions(&self) -> (usize, usize) {
        self.seq.map_or((512, 448), |s| (s.width as usize, s.height as usize))
    }

    /// Take the decoded audio track (once, to hand to the audio sink when playback begins).
    pub fn take_audio(&mut self) -> Option<MpcAudio> {
        self.audio.take()
    }

    /// Decode and return the next display-order RGBA8 frame, or `None` at end-of-stream.
    pub fn next_frame(&mut self) -> Option<MpcFrame> {
        loop {
            match self.decoder.next_frame() {
                Ok(Some(decoded)) => return Some(frame_buffer_to_rgba(&decoded.frame)),
                Ok(None) => {
                    if let Some(&(s, e)) = self.mpch_ranges.get(self.next_chunk) {
                        self.decoder.push(&self.raw[s..e]);
                        self.next_chunk += 1;
                    } else if !self.finished {
                        self.decoder.push(&[0x00, 0x00, 0x01, 0xb7]);
                        self.decoder.finish();
                        self.finished = true;
                    } else {
                        return None;
                    }
                }
                Err(_) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_and_frames() {
        // two SSSF chunks of a 4 × 4 DXT1 frame: header 16 bytes, one block
        let mut frame = vec![0x60u8, 0x20, 0, 0, 4, 0, 4, 0];
        frame.extend_from_slice(&[0; 8]);
        frame.extend_from_slice(&[0x1f, 0, 0xe0, 0x07, 0, 0x55, 0xaa, 0xff]);
        let mut film = Vec::new();
        for _ in 0..2 {
            film.extend_from_slice(b"SSSF");
            film.extend_from_slice(&((frame.len() + 8) as u32).to_le_bytes());
            film.extend_from_slice(&frame);
        }
        let f = frames(&film);
        assert_eq!(f.len(), 2);
        assert_eq!(frame_size(f[0]), (4, 4));
        let px = decode_frame(f[0]);
        assert_eq!(px.len(), 4 * 4 * 2);
        // row 0 all colour 0: RGB565 0x001f is blue, which the PS2 pixel keeps at bits 10..14
        let first = u16::from_le_bytes([px[0], px[1]]);
        assert_eq!(first, 0x8000 | 0x1f << 10);
        assert_eq!(rgba(&px[..2]), vec![0, 0, 255, 255]);
    }

    #[test]
    fn other_chunks_and_a_bad_size() {
        let mut film = Vec::new();
        film.extend_from_slice(b"XXXX");
        film.extend_from_slice(&12u32.to_le_bytes());
        film.extend_from_slice(&[1, 2, 3, 4]);
        film.extend_from_slice(b"SSSF");
        film.extend_from_slice(&12u32.to_le_bytes());
        film.extend_from_slice(&[5, 6, 7, 8]);
        // a chunk claiming a size under its head ends the walk
        film.extend_from_slice(b"SSSF");
        film.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(chunks(&film).len(), 2);
        assert_eq!(frames(&film), vec![&[5u8, 6, 7, 8][..]]);
    }

    #[test]
    fn other_types_stay() {
        let s = vec![2u8; 0x20];
        assert_eq!(unpack(&s), s);
    }

    #[test]
    fn demux_mpc_synthetic_video_and_seq_header() {
        // Minimal MPEG-2 sequence header for 512x448, aspect 2 (4:3), frame_rate_code 4 (29.97 fps) + 1 picture
        let mut es = vec![
            0x00, 0x00, 0x01, 0xb3, // sequence_header_code
            0x20, 0x01, 0xc0, // 512 (0x200) x 448 (0x1c0)
            0x24, // aspect 2, fps code 4 (29.97)
            0x00, 0x00, 0x01, 0x00, // picture_start_code
        ];
        let mut film = Vec::new();
        film.extend_from_slice(b"MPCh");
        film.extend_from_slice(&((es.len() + 8) as u32).to_le_bytes());
        film.append(&mut es);
        let mpc = demux_mpc(&film);
        assert_eq!(mpc.mpch_chunks, 1);
        assert_eq!(mpc.picture_count, 1);
        let seq = mpc.seq.expect("sequence header");
        assert_eq!((seq.width, seq.height), (512, 448));
        assert_eq!(seq.frame_rate_code, 4);
        assert!((seq.fps() - 29.97).abs() < 0.01);
        assert!(mpc.mpeg.ends_with(&[0x00, 0x00, 0x01, 0xb7]));
        assert!(mpc.audio.is_none());
    }

    #[test]
    fn demux_disc_mpc_films() {
        let Ok(disc_path) = std::env::var("TRICKY_DISC") else { return };
        let mut disc = crate::disc::Disc::open(&disc_path).expect("open disc");
        let files: Vec<_> = disc
            .files()
            .iter()
            .filter(|f| f.path.to_ascii_uppercase().ends_with(".MPC"))
            .cloned()
            .collect();
        assert!(!files.is_empty(), "expected .MPC files on disc");
        // Verify EABIG.MPC (fallback boot logo) plus first 3 other .MPC files to keep test fast
        let mut checked = 0usize;
        for f in files.iter().filter(|f| f.path.to_ascii_uppercase().contains("EABIG.MPC")).chain(files.iter().take(3)) {
            let bytes = disc.read(f).expect("read mpc");
            let mpc = demux_mpc(&bytes);
            assert!(mpc.mpch_chunks > 0, "{}: no MPCh chunks", f.path);
            let seq = mpc.seq.unwrap_or_else(|| panic!("{}: missing MPEG-2 sequence header", f.path));
            assert!(seq.width > 0 && seq.height > 0, "{}: bad size {:?}", f.path, seq);
            assert!(mpc.picture_count > 0, "{}: no pictures", f.path);
            let aud = mpc.audio.as_ref().unwrap_or_else(|| panic!("{}: missing decoded SCHl audio", f.path));
            assert!(aud.rate > 0 && aud.channels > 0 && !aud.pcm.is_empty(), "{}: empty audio", f.path);
            eprintln!(
                "mpc {}: {}x{} @ {:.2} fps, {} MPCh chunks, {} pics, audio {} Hz {}ch {} samples",
                f.path,
                seq.width,
                seq.height,
                seq.fps(),
                mpc.mpch_chunks,
                mpc.picture_count,
                aud.rate,
                aud.channels,
                aud.pcm.len() / aud.channels
            );
            checked += 1;
        }
        assert!(checked >= 2);
    }

    #[test]
    fn decode_disc_eabig_mpc_frames() {
        let Ok(disc_path) = std::env::var("TRICKY_DISC") else { return };
        let mut disc = crate::disc::Disc::open(&disc_path).expect("open disc");
        let f = disc.find("DATA/VIDEO/EABIG.MPC").expect("EABIG.MPC").clone();
        let bytes = disc.read(&f).expect("read EABIG.MPC");
        let mut dec = MpcDecoder::open(bytes);
        assert_eq!(dec.dimensions(), (512, 448));
        assert!((dec.fps() - 29.97).abs() < 0.01);
        let aud = dec.take_audio().expect("EABIG audio");
        assert_eq!((aud.rate, aud.channels), (48000, 2));
        assert!(!downmix_mpc_audio_stereo(&aud).is_empty());

        let mut count = 0usize;
        let mut non_black = 0usize;
        while let Some(frame) = dec.next_frame() {
            assert_eq!((frame.width, frame.height), (512, 448));
            assert_eq!(frame.rgba.len(), 512 * 448 * 4);
            if frame.rgba.chunks_exact(4).any(|px| px[0] > 32 || px[1] > 32 || px[2] > 32) {
                non_black += 1;
            }
            count += 1;
        }
        eprintln!("EABIG.MPC decoded {count} frames ({non_black} non-black)");
        assert!(count >= 70, "expected ~77 frames from EABIG.MPC, got {count}");
        assert!(non_black > 20, "expected visible non-black frames, got {non_black}");
    }
}
