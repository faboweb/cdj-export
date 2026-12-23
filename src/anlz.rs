//! Writes rekordbox ANLZ analysis files (`ANLZ0000.DAT` / `.EXT` / `.2EX`)
//! for a USB stick. Layout per Deep Symmetry's crate-digger spec
//! (rekordbox_anlz.ksy); every multi-byte value is big-endian.
//!
//! A file is a `PMAI` header followed by tagged sections. Two ways in:
//! * the track was analyzed by Rekordbox: its own files (grid, waveforms,
//!   phrases) are kept, with the path tag pointing at the stick copy and the
//!   cue lists replaced by ours;
//! * it wasn't: we write the path, a beatgrid built from Traktor's BPM and
//!   grid anchor, the cues, and (when the audio could be decoded) waveforms.

/// One beat of the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    /// Position in the bar, 1–4.
    pub number: u16,
    pub bpm_x100: u16,
    pub ms: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// 0 = memory cue, 1–8 = hot cue A–H.
    pub hot: u32,
    pub ms: u32,
    pub loop_end_ms: Option<u32>,
    pub comment: String,
    /// Rekordbox hot cue palette index (1–62), 0 = none.
    pub color: u8,
}

/// Waveforms in rekordbox's one-byte encoding: low 5 bits height (0–31),
/// high 3 bits whiteness.
#[derive(Debug, Clone, Default)]
pub struct Waves {
    /// 400 columns over the whole track (PWAV).
    pub preview: Vec<u8>,
    /// 100 columns (PWV2, the tiny CDJ-900 style preview).
    pub tiny: Vec<u8>,
    /// 150 columns per second (PWV3, the scrolling detail).
    pub detail: Vec<u8>,
}

pub struct Files {
    pub dat: Vec<u8>,
    pub ext: Vec<u8>,
    /// Only when Rekordbox had one (its 3-band waveforms).
    pub two_ex: Option<Vec<u8>>,
}

/// What a Rekordbox-made analysis contributes, as read from its share dir.
#[derive(Default)]
pub struct Base {
    pub dat: Option<Vec<u8>>,
    pub ext: Option<Vec<u8>>,
    pub two_ex: Option<Vec<u8>>,
}

impl Base {
    pub fn read(dir: &std::path::Path) -> Base {
        let get = |n: &str| std::fs::read(dir.join(n)).ok().filter(|b| b.starts_with(b"PMAI"));
        Base { dat: get("ANLZ0000.DAT"), ext: get("ANLZ0000.EXT"), two_ex: get("ANLZ0000.2EX") }
    }

    pub fn has_grid(&self) -> bool {
        self.dat.as_deref().is_some_and(|d| tags(d).iter().any(|(cc, _)| cc == b"PQTZ"))
    }
}

fn be32(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

/// Splits a PMAI file into its tags (fourcc, whole tag bytes).
pub fn tags(file: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = vec![];
    if file.len() < 12 || &file[..4] != b"PMAI" {
        return out;
    }
    let u32_at = |o: usize| u32::from_be_bytes([file[o], file[o + 1], file[o + 2], file[o + 3]]) as usize;
    let mut off = u32_at(4);
    while off + 12 <= file.len() {
        let len = u32_at(off + 8);
        if len < 12 || off + len > file.len() {
            break;
        }
        let mut cc = [0u8; 4];
        cc.copy_from_slice(&file[off..off + 4]);
        out.push((cc, file[off..off + len].to_vec()));
        off += len;
    }
    out
}

fn file(tags: &[Vec<u8>]) -> Vec<u8> {
    let body: usize = tags.iter().map(Vec::len).sum();
    let mut f = Vec::with_capacity(28 + body);
    f.extend(b"PMAI");
    f.extend(be32(28));
    f.extend(be32((28 + body) as u32));
    // Constant in every file Rekordbox writes.
    f.extend([0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for t in tags {
        f.extend(t);
    }
    f
}

fn tag(cc: &[u8; 4], header_rest: &[u8], body: &[u8]) -> Vec<u8> {
    let len_header = 12 + header_rest.len();
    let mut t = Vec::with_capacity(len_header + body.len());
    t.extend(cc);
    t.extend(be32(len_header as u32));
    t.extend(be32((len_header + body.len()) as u32));
    t.extend(header_rest);
    t.extend(body);
    t
}

fn utf16be(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_be_bytes).collect()
}

/// PPTH: the audio file's path on the stick ("/Contents/…").
pub fn ppth(stick_path: &str) -> Vec<u8> {
    let p = utf16be(stick_path);
    tag(b"PPTH", &be32(p.len() as u32), &p)
}

/// PQTZ: the beatgrid.
pub fn pqtz(beats: &[Beat]) -> Vec<u8> {
    let mut h = vec![];
    h.extend(be32(0));
    h.extend(be32(0x0008_0000));
    h.extend(be32(beats.len() as u32));
    let mut body = Vec::with_capacity(beats.len() * 8);
    for b in beats {
        body.extend(b.number.to_be_bytes());
        body.extend(b.bpm_x100.to_be_bytes());
        body.extend(be32(b.ms));
    }
    tag(b"PQTZ", &h, &body)
}

/// The beats of a DAT's `PQTZ` grid (empty when it has none or it is empty),
/// e.g. to reuse the grid an earlier export wrote.
pub fn read_beats(dat: &[u8]) -> Vec<Beat> {
    let Some((_, t)) = tags(dat).into_iter().find(|(cc, _)| cc == b"PQTZ") else { return vec![] };
    let h = u32::from_be_bytes([t[4], t[5], t[6], t[7]]) as usize;
    t.get(h..)
        .unwrap_or_default()
        .chunks_exact(8)
        .map(|b| Beat { number: u16::from_be_bytes([b[0], b[1]]), bpm_x100: u16::from_be_bytes([b[2], b[3]]), ms: u32::from_be_bytes([b[4], b[5], b[6], b[7]]) })
        .collect()
}

/// PCOB: the basic cue list, hot cues (`hot = true`) or memory cues.
pub fn pcob(cues: &[&Cue], hot: bool) -> Vec<u8> {
    let mut h = vec![];
    h.extend(be32(hot as u32));
    h.extend(0u16.to_be_bytes());
    h.extend((cues.len() as u16).to_be_bytes());
    // rekordbox writes 0xffffffff here for hot cues and for an empty memory
    // list, and count - 1 for a memory list. With 0xffffffff on a non-empty
    // memory list rekordbox rejects the whole ANLZ0000.DAT: no grid, no
    // cues, no overview (found by bisecting on a real stick).
    h.extend(be32(if hot || cues.is_empty() { 0xFFFF_FFFF } else { cues.len() as u32 - 1 }));
    let mut body = vec![];
    for (i, c) in cues.iter().enumerate() {
        let mut e = Vec::with_capacity(56);
        e.extend(b"PCPT");
        e.extend(be32(28));
        e.extend(be32(56));
        e.extend(be32(c.hot));
        e.extend(be32(if c.loop_end_ms.is_some() { 4 } else { 1 })); // status: enabled / loop
        e.extend(be32(0x0001_0000));
        // Memory cues form a list in time order; 0xffff ends it. Hot cues
        // are not linked (rekordbox writes 0xffff both ways).
        let prev = if hot || i == 0 { 0xFFFF } else { i as u16 - 1 };
        let next = if hot || i + 1 == cues.len() { 0xFFFF } else { i as u16 + 1 };
        e.extend(prev.to_be_bytes());
        e.extend(next.to_be_bytes());
        e.push(if c.loop_end_ms.is_some() { 2 } else { 1 });
        e.push(0);
        e.extend(0x03E8u16.to_be_bytes());
        e.extend(be32(c.ms));
        e.extend(be32(c.loop_end_ms.unwrap_or(0xFFFF_FFFF)));
        e.extend([0u8; 16]);
        body.extend(e);
    }
    tag(b"PCOB", &h, &body)
}

/// PCO2: the extended cue list (colors, comments) that nexus-era players read.
pub fn pco2(cues: &[&Cue], hot: bool) -> Vec<u8> {
    let mut h = vec![];
    h.extend(be32(hot as u32));
    h.extend((cues.len() as u16).to_be_bytes());
    h.extend(0u16.to_be_bytes());
    let mut body = vec![];
    for c in cues {
        let comment = utf16be(&c.comment);
        let mut len_entry = 44 + comment.len() + 4;
        len_entry += (4 - len_entry % 4) % 4;
        let mut e = Vec::with_capacity(len_entry);
        e.extend(b"PCP2");
        e.extend(be32(16));
        e.extend(be32(len_entry as u32));
        e.extend(be32(c.hot));
        e.push(if c.loop_end_ms.is_some() { 2 } else { 1 });
        e.extend([0u8; 3]);
        e.extend(be32(c.ms));
        e.extend(be32(c.loop_end_ms.unwrap_or(0xFFFF_FFFF)));
        // Only the palette index is known; RGB 0 lets the player use its own.
        let (code, r, g, b) = (c.color, 0u8, 0u8, 0u8);
        e.push(code);
        e.extend([0u8; 7]);
        e.extend(0u16.to_be_bytes()); // loop numerator
        e.extend(0u16.to_be_bytes()); // loop denominator
        e.extend(be32(comment.len() as u32));
        e.extend(&comment);
        e.extend([code, r, g, b]);
        e.resize(len_entry, 0);
        body.extend(e);
    }
    tag(b"PCO2", &h, &body)
}

fn pwav(cc: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut h = vec![];
    h.extend(be32(data.len() as u32));
    h.extend(be32(0x0001_0000));
    tag(cc, &h, data)
}

fn pwv3(data: &[u8]) -> Vec<u8> {
    let mut h = vec![];
    h.extend(be32(1)); // bytes per entry
    h.extend(be32(data.len() as u32));
    h.extend(be32(0x0096_0000)); // 150 entries per second
    tag(b"PWV3", &h, data)
}

/// Colour preview, 1200 columns of 6 bytes, from the detail waveform.
/// rekordbox draws its list preview from this tag and shows nothing when the
/// EXT lacks it. The byte meanings aren't documented; these are linear fits
/// to the preview height across rekordbox's own exports.
fn pwv4(detail: &[u8]) -> Vec<u8> {
    const N: usize = 1200;
    let mut data = Vec::with_capacity(N * 6);
    for i in 0..N {
        let a = i * detail.len() / N;
        let b = ((i + 1) * detail.len() / N).max(a + 1).min(detail.len());
        let h = detail[a..b].iter().map(|x| x & 31).max().unwrap_or(0) as f32 * 25.0 / 31.0;
        let byte = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        data.extend([
            byte((60.0 + 2.7 * h).min(127.0)),
            byte(170.0 - 1.0 * h),
            byte((16.0 + 4.0 * h).min(113.0)),
            byte((4.6 * h - 11.0).min(104.0)),
            byte((28.0 + h).min(108.0)),
            byte((30.0 + h / 2.0).min(126.0)),
        ]);
    }
    let mut h = vec![];
    h.extend(be32(6)); // bytes per entry
    h.extend(be32(N as u32));
    h.extend(be32(0));
    tag(b"PWV4", &h, &data)
}

/// Colour detail, one u16 per PWV3 entry: red, green, blue (3 bits each),
/// then the PWV3 height (5 bits), low 2 bits zero. Bright (high-whiteness)
/// columns lean blue, dull ones red.
fn pwv5(detail: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(detail.len() * 2);
    for &d in detail {
        let (h, w) = ((d & 31) as u16, (d >> 5) as u16);
        let (r, g, b) = ((7 - w).max(3), 4 + (w > 3) as u16, 7);
        data.extend((r << 13 | g << 10 | b << 7 | h << 2).to_be_bytes());
    }
    let mut h = vec![];
    h.extend(be32(2)); // bytes per entry
    h.extend(be32(detail.len() as u32));
    h.extend(be32(0x0096_0305)); // 150 entries per second, as rekordbox writes
    tag(b"PWV5", &h, &data)
}

/// A grid from Traktor's BPM and anchor (first downbeat, seconds): beats
/// back to the start of the track and on to its end, the anchor on beat 1.
pub fn grid(bpm: f64, anchor_sec: f64, duration_sec: f64) -> Vec<Beat> {
    // Also rejects NaN.
    if !(bpm > 20.0 && bpm < 400.0 && duration_sec > 0.0) {
        return vec![];
    }
    let period = 60.0 / bpm;
    let back = (anchor_sec.max(0.0) / period).floor() as i64;
    let first = anchor_sec - back as f64 * period;
    let bpm_x100 = (bpm * 100.0).round() as u16;
    let mut out = vec![];
    let mut i = 0i64;
    loop {
        let t = first + i as f64 * period;
        if t > duration_sec {
            break;
        }
        let k = i - back; // beats after the anchor
        out.push(Beat { number: (k.rem_euclid(4) + 1) as u16, bpm_x100, ms: (t * 1000.0).round() as u32 });
        i += 1;
    }
    out
}

/// rekordbox stores phrase analysis (PSSI) in plain form in its own library
/// but XOR-masks it in USB exports, and players expect the masked form. The
/// mask runs from byte 18 of the tag (the mood field) to its end and is keyed
/// on len_entries. A tag that is already masked is left alone: a plain one
/// has mood 1–3 there.
fn mask_pssi(t: Vec<u8>) -> Vec<u8> {
    const MASK: [u8; 19] = [
        0xCB, 0xE1, 0xEE, 0xFA, 0xE5, 0xEE, 0xAD, 0xEE, 0xE9, 0xD2, 0xE9, 0xEB, 0xE1, 0xE9, 0xF3, 0xE8, 0xE9, 0xF4,
        0xE1,
    ];
    if t.len() < 20 || !(1..=3).contains(&u16::from_be_bytes([t[18], t[19]])) {
        return t;
    }
    let n = u16::from_be_bytes([t[16], t[17]]) as u8;
    let mut t = t;
    for (i, b) in t.iter_mut().enumerate().skip(18) {
        *b ^= MASK[(i - 18) % 19].wrapping_add(n);
    }
    t
}

/// PVBR: rekordbox's seek table. On every export we have seen (CBR and VBR
/// MP3, FLAC, M4A) its 400 entries are zero and the 401st is the MP3's sample
/// count (0 for other formats). rekordbox refuses a DAT without it.
pub fn pvbr(samples: u32) -> Vec<u8> {
    let mut body = vec![0u8; 400 * 4];
    body.extend(be32(samples));
    tag(b"PVBR", &be32(0), &body)
}

/// An MP3's sample count as rekordbox writes it in PVBR: the frame count from
/// the Xing/Info header (plus one for LAME 3.99 files, whose count leaves out
/// the header frame), else the number of frames, times samples per frame.
/// Checked against 193 rekordbox exports. None if it isn't an MP3.
pub fn mp3_samples(data: &[u8]) -> Option<u32> {
    const BR1: [u32; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const BR2: [u32; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let rate = |ver: u32, i: u32| match ver {
        3 => [44100, 48000, 32000][i as usize],
        2 => [22050, 24000, 16000][i as usize],
        _ => [11025, 12000, 8000][i as usize],
    };
    let mut o = 0usize;
    if data.len() >= 10 && &data[..3] == b"ID3" {
        let n = data[6..10].iter().fold(0usize, |a, b| (a << 7) | (*b as usize & 0x7f));
        o = 10 + n + if data[5] & 0x10 != 0 { 10 } else { 0 };
    }
    let end = if data.len() >= 128 && &data[data.len() - 128..data.len() - 125] == b"TAG" { data.len() - 128 } else { data.len() };
    let (mut frames, mut spf, mut first) = (0u32, 1152u32, None);
    while o + 4 <= end {
        let h = u32::from_be_bytes(data[o..o + 4].try_into().unwrap());
        let (ver, layer, bri, sri) = ((h >> 19) & 3, (h >> 17) & 3, (h >> 12) & 15, (h >> 10) & 3);
        if h >> 21 != 0x7ff || ver == 1 || layer != 1 || bri == 0 || bri == 15 || sri == 3 {
            o += 1;
            continue;
        }
        let br = if ver == 3 { BR1[bri as usize] } else { BR2[bri as usize] } * 1000;
        let len = ((if ver == 3 { 144 } else { 72 }) * br / rate(ver, sri) + ((h >> 9) & 1)) as usize;
        if o + len > end {
            break;
        }
        spf = if ver == 3 { 1152 } else { 576 };
        if first.is_none() {
            first = Some(&data[o..o + len]);
        }
        frames += 1;
        o += len;
    }
    let first = first?;
    let xing = first.windows(4).position(|w| w == b"Xing" || w == b"Info");
    if let Some(i) = xing {
        let rd = |p: usize| first.get(p..p + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
        let flags = rd(i + 4)?;
        if flags & 1 != 0 {
            let count = rd(i + 8)?;
            let mut p = i + 12;
            p += if flags & 2 != 0 { 4 } else { 0 } + if flags & 4 != 0 { 100 } else { 0 } + if flags & 8 != 0 { 4 } else { 0 };
            let lame399 = first.get(p..p + 8) == Some(b"LAME3.99");
            return Some((count + lame399 as u32) * spf);
        }
    }
    Some(frames * spf)
}

/// Builds the files for one track.
/// `samples` is the MP3's sample count for the PVBR tag (0 for other formats);
/// see [`mp3_samples`].
pub fn build(
    stick_path: &str,
    base: &Base,
    beats: &[Beat],
    cues: &[Cue],
    waves: Option<&Waves>,
    samples: u32,
) -> Files {
    let mut hot: Vec<&Cue> = cues.iter().filter(|c| c.hot > 0).collect();
    hot.sort_by_key(|c| c.hot);
    let mut mem: Vec<&Cue> = cues.iter().filter(|c| c.hot == 0).collect();
    mem.sort_by_key(|c| c.ms);
    let cob = [pcob(&hot, true), pcob(&mem, false)];
    let co2 = [pco2(&hot, true), pco2(&mem, false)];
    let path = ppth(stick_path);

    // Keeps a Rekordbox file's tags in order, swapping in our path and cue
    // lists (where its first cue list was, or at the end).
    let rebuild = |src: &[u8], lists: &[&[Vec<u8>]]| -> Vec<u8> {
        let mut out = vec![path.clone()];
        let mut placed = false;
        for (cc, t) in tags(src) {
            match &cc {
                b"PPTH" => {}
                b"PCOB" | b"PCO2" => {
                    if !placed {
                        for l in lists {
                            out.extend(l.iter().cloned());
                        }
                        placed = true;
                    }
                }
                b"PSSI" => out.push(mask_pssi(t)),
                _ => out.push(t),
            }
        }
        if !placed {
            for l in lists {
                out.extend(l.iter().cloned());
            }
        }
        file(&out)
    };

    let dat = match &base.dat {
        Some(src) => rebuild(src, &[&cob]),
        None => {
            // rekordbox rejects a DAT without PVBR: no grid, cues or overview.
            // It also rejects one without PQTZ, so a track with no grid gets
            // an empty one (verified on a stick).
            let mut t = vec![path.clone(), pvbr(samples), pqtz(beats)];
            if let Some(w) = waves {
                if !w.preview.is_empty() {
                    t.push(pwav(b"PWAV", &w.preview));
                }
                if !w.tiny.is_empty() {
                    t.push(pwav(b"PWV2", &w.tiny));
                }
            }
            t.extend(cob.iter().cloned());
            file(&t)
        }
    };
    let ext = match &base.ext {
        Some(src) => rebuild(src, &[&cob, &co2]),
        None => {
            // Tag order as rekordbox writes it. Without PWV4 rekordbox shows
            // no preview for the track (verified on a stick).
            let detail = waves.map(|w| w.detail.as_slice()).filter(|d| !d.is_empty());
            let mut t = vec![path.clone()];
            if let Some(d) = detail {
                t.push(pwv3(d));
            }
            t.extend(cob.iter().cloned());
            t.extend(co2.iter().cloned());
            if let Some(d) = detail {
                t.push(pwv5(d));
                t.push(pwv4(d));
            }
            file(&t)
        }
    };
    let two_ex = base.two_ex.as_ref().map(|src| rebuild(src, &[]));
    Files { dat, ext, two_ex }
}

/// A stable ANLZ folder for a stick path, shaped like Rekordbox's:
/// `/PIONEER/USBANLZ/P0xx/xxxxxxxx`. Rekordbox follows the analyze path
/// stored in `export.pdb`, so the hash itself doesn't have to match its own.
pub fn dir_for(stick_path: &str) -> String {
    // FNV-1a: stable across runs and platforms.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in stick_path.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("/PIONEER/USBANLZ/P{:03X}/{:08X}", (h >> 32) & 0xFFF, h as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_puts_the_anchor_on_beat_one() {
        let g = grid(120.0, 1.25, 10.0); // 0.5 s per beat
        assert_eq!(g[0].ms, 250);
        let anchor = g.iter().find(|b| b.ms == 1250).unwrap();
        assert_eq!(anchor.number, 1);
        assert_eq!(g[0].number, 3, "two beats before the anchor");
        assert!(g.iter().all(|b| b.bpm_x100 == 12000));
        assert_eq!(g.last().unwrap().ms, 9750);
    }

    #[test]
    fn built_files_parse_back() {
        let beats = grid(128.0, 0.1, 30.0);
        let cues = vec![
            Cue { hot: 2, ms: 16_000, loop_end_ms: None, comment: "Drop".into(), color: 0 },
            Cue { hot: 0, ms: 1_000, loop_end_ms: Some(3_000), comment: String::new(), color: 0 },
        ];
        let f = build("/Contents/A/B/x.mp3", &Base::default(), &beats, &cues, None, 0);
        for b in [&f.dat, &f.ext] {
            let len = u32::from_be_bytes(b[8..12].try_into().unwrap()) as usize;
            assert_eq!(len, b.len(), "len_file");
            let total: usize = tags(b).iter().map(|t| t.1.len()).sum();
            assert_eq!(28 + total, b.len(), "tags cover the file");
        }
        let names: Vec<[u8; 4]> = tags(&f.dat).into_iter().map(|t| t.0).collect();
        assert_eq!(names, [*b"PPTH", *b"PVBR", *b"PQTZ", *b"PCOB", *b"PCOB"]);
        let ext: Vec<[u8; 4]> = tags(&f.ext).into_iter().map(|t| t.0).collect();
        assert_eq!(ext, [*b"PPTH", *b"PCOB", *b"PCOB", *b"PCO2", *b"PCO2"]);
        // The grid reads back.
        let back = read_beats(&f.dat);
        assert_eq!(back.len(), beats.len());
        assert_eq!((back[3].number, back[3].bpm_x100, back[3].ms), (beats[3].number, beats[3].bpm_x100, beats[3].ms));
        // No grid: still an (empty) PQTZ, or rekordbox rejects the DAT.
        let n = build("/Contents/A/B/x.mp3", &Base::default(), &[], &[], None, 0);
        let names: Vec<[u8; 4]> = tags(&n.dat).into_iter().map(|t| t.0).collect();
        assert_eq!(names, [*b"PPTH", *b"PVBR", *b"PQTZ", *b"PCOB", *b"PCOB"]);
        assert_eq!(tags(&n.dat)[2].1.len(), 24);
        // With waveforms the EXT carries the colour tags rekordbox needs.
        let waves = Waves { preview: vec![5; 400], tiny: vec![3; 100], detail: (0..3000).map(|i| (i % 32) as u8 | 0x60).collect() };
        let g = build("/Contents/A/B/x.mp3", &Base::default(), &beats, &cues, Some(&waves), 0);
        let ext: Vec<([u8; 4], Vec<u8>)> = tags(&g.ext);
        let names: Vec<[u8; 4]> = ext.iter().map(|t| t.0).collect();
        assert_eq!(names, [*b"PPTH", *b"PWV3", *b"PCOB", *b"PCOB", *b"PCO2", *b"PCO2", *b"PWV5", *b"PWV4"]);
        let (_, v5) = &ext[6];
        assert_eq!(&v5[12..24], &[0, 0, 0, 2, 0, 0, 0x0b, 0xb8, 0, 0x96, 3, 5]);
        assert_eq!(v5.len(), 24 + 2 * 3000);
        assert_eq!((u16::from_be_bytes([v5[24 + 2 * 31], v5[25 + 2 * 31]]) >> 2) & 31, 31, "PWV5 height = PWV3 height");
        let (_, v4) = &ext[7];
        assert_eq!(&v4[12..24], &[0, 0, 0, 6, 0, 0, 4, 0xb0, 0, 0, 0, 0]);
        assert_eq!(v4.len(), 24 + 6 * 1200);
        // Every PCO2 entry is 4-byte aligned and its len_tag adds up.
        for (cc, t) in tags(&f.ext) {
            if &cc == b"PCO2" {
                let n = u16::from_be_bytes([t[16], t[17]]) as usize;
                let mut p = 20;
                for _ in 0..n {
                    let len = u32::from_be_bytes(t[p + 8..p + 12].try_into().unwrap()) as usize;
                    assert_eq!(len % 4, 0);
                    p += len;
                }
                assert_eq!(p, t.len());
            }
        }
    }

    #[test]
    fn pssi_is_masked_like_rekordbox_exports() {
        // Start of a real PSSI tag (len_entries 12, mood 1), plain and as
        // rekordbox wrote it to a stick.
        let plain = hex("50535349000000200000014000000018000c000100000000000001db0001000000010001000100000000000000000000");
        let masked = hex("50535349000000200000014000000018000cd7ecfa06f1fab9faf405f5f6edf5fff5f501edd6edfa06f1fab9faf5def5");
        assert_eq!(mask_pssi(plain), masked);
        assert_eq!(mask_pssi(masked.clone()), masked, "masked tags are left alone");
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn pvbr_and_mp3_samples() {
        let t = pvbr(10_161_792);
        assert_eq!(t.len(), 1620);
        assert_eq!(&t[..16], &hex("50564252000000100000065400000000")[..]);
        assert_eq!(&t[1616..], &10_161_792u32.to_be_bytes());
        // Three MPEG-1 Layer III 128 kbps / 44.1 kHz frames (417 bytes each),
        // no Xing header: 3 x 1152 samples.
        let mut mp3 = vec![];
        for _ in 0..3 {
            mp3.extend([0xFF, 0xFB, 0x90, 0x00]);
            mp3.extend([0u8; 413]);
        }
        assert_eq!(mp3_samples(&mp3), Some(3 * 1152));
        assert_eq!(mp3_samples(b"fLaC not an mp3"), None);
    }

    #[test]
    fn pcob_headers_match_rekordbox() {
        let c = |ms| Cue { hot: 0, ms, loop_end_ms: None, comment: String::new(), color: 0 };
        let (a, b, h) = (c(1000), c(2000), Cue { hot: 1, ..c(500) });
        let tail = |t: &[u8]| u32::from_be_bytes(t[20..24].try_into().unwrap());
        assert_eq!(tail(&pcob(&[&a, &b], false)), 1, "memory list: count - 1");
        assert_eq!(tail(&pcob(&[], false)), 0xFFFF_FFFF, "empty memory list");
        let hot = pcob(&[&h], true);
        assert_eq!(tail(&hot), 0xFFFF_FFFF, "hot list");
        assert_eq!(&hot[24 + 24..24 + 28], &[0xFF; 4], "hot cues are not linked");
    }

    #[test]
    fn rebuild_keeps_rekordbox_tags_and_swaps_path_and_cues() {
        let mut src = vec![ppth("/Users/x/Music/a.mp3"), pqtz(&grid(120.0, 0.0, 5.0)), pwav(b"PWAV", &[1; 400])];
        src.push(pcob(&[], true));
        src.push(pcob(&[], false));
        let base = Base { dat: Some(file(&src)), ext: None, two_ex: None };
        let cue = Cue { hot: 1, ms: 500, loop_end_ms: None, comment: String::new(), color: 0 };
        let f = build("/Contents/a.mp3", &base, &[], &[cue], None, 0);
        let t = tags(&f.dat);
        let names: Vec<[u8; 4]> = t.iter().map(|t| t.0).collect();
        assert_eq!(names, [*b"PPTH", *b"PQTZ", *b"PWAV", *b"PCOB", *b"PCOB"]);
        assert_eq!(t[0].1, ppth("/Contents/a.mp3"));
        assert_eq!(u16::from_be_bytes([t[3].1[18], t[3].1[19]]), 1, "one hot cue");
    }

    #[test]
    fn anlz_dirs_look_like_rekordbox_ones() {
        let d = dir_for("/Contents/A/B/x.mp3");
        assert!(d.starts_with("/PIONEER/USBANLZ/P"));
        assert_eq!(d.len(), "/PIONEER/USBANLZ/P000/00000000".len());
        assert_eq!(d, dir_for("/Contents/A/B/x.mp3"));
        assert_ne!(d, dir_for("/Contents/A/B/y.mp3"));
    }
}

