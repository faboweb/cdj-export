//! Writes `PIONEER/rekordbox/export.pdb`, the DeviceSQL database every
//! Pioneer player reads from a USB stick. Layout per Deep Symmetry's
//! crate-digger spec (rekordbox_pdb.ksy), checked against a real Rekordbox
//! export: 4 KiB pages, little-endian; page 0 lists the 20 tables; each
//! table is an index page, its data pages, then one empty page Rekordbox
//! calls the "empty candidate". Rows sit in a heap from 0x28 up; their
//! offsets sit in groups of 16 at the end of the page, growing down.

const PAGE: usize = 4096;
const HEAP: usize = 0x28;
/// Readers take the row count from one byte (num_rows_small), so a page
/// never holds more than 255 rows.
const MAX_ROWS: usize = 255;

pub const TRACKS: u32 = 0;
pub const GENRES: u32 = 1;
pub const ARTISTS: u32 = 2;
pub const ALBUMS: u32 = 3;
pub const LABELS: u32 = 4;
pub const KEYS: u32 = 5;
pub const COLORS: u32 = 6;
pub const PLAYLIST_TREE: u32 = 7;
pub const PLAYLIST_ENTRIES: u32 = 8;
pub const HISTORY_PLAYLISTS: u32 = 11;
pub const HISTORY_ENTRIES: u32 = 12;
pub const ARTWORK: u32 = 13;
pub const COLUMNS: u32 = 16;
const NUM_TABLES: u32 = 20;

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub id: u32,
    pub title: String,
    pub artist_id: u32,
    pub album_id: u32,
    pub genre_id: u32,
    pub label_id: u32,
    pub key_id: u32,
    /// Row of the artwork table, 0 = none.
    pub artwork_id: u32,
    /// 1–8 (pink … purple), 0 = none.
    pub color_id: u8,
    /// 0–5 stars.
    pub rating: u8,
    pub bpm_x100: u32,
    pub duration_sec: u16,
    pub bitrate: u32,
    pub sample_rate: u32,
    pub sample_depth: u16,
    pub file_size: u32,
    /// 1 mp3, 4 m4a, 5 flac, 11 wav, 12 aiff.
    pub file_type: u16,
    pub year: u16,
    pub play_count: u16,
    pub comment: String,
    /// "YYYY-MM-DD"
    pub date_added: String,
    pub release_date: String,
    /// "/Contents/…" on the stick.
    pub file_path: String,
    pub file_name: String,
    /// "/PIONEER/USBANLZ/P…/…/ANLZ0000.DAT"
    pub analyze_path: String,
    pub analyze_date: String,
}

#[derive(Debug, Clone)]
pub struct Album {
    pub id: u32,
    pub name: String,
    pub artist_id: u32,
}

/// A playlist or folder in the tree.
#[derive(Debug, Clone)]
pub struct Node {
    pub id: u32,
    /// 0 = top level.
    pub parent_id: u32,
    pub sort_order: u32,
    pub is_folder: bool,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct Export {
    pub tracks: Vec<Track>,
    pub artists: Vec<(u32, String)>,
    pub albums: Vec<Album>,
    pub genres: Vec<(u32, String)>,
    pub labels: Vec<(u32, String)>,
    pub keys: Vec<(u32, String)>,
    /// (id, "/PIONEER/Artwork/…/a1.jpg")
    pub artwork: Vec<(u32, String)>,
    pub nodes: Vec<Node>,
    /// (playlist id, track ids in order)
    pub entries: Vec<(u32, Vec<u32>)>,
}

/// A DeviceSQL string: short ASCII, long ASCII, or long UTF-16LE.
/// The format code a track row carries, from the file extension
/// (0 for formats players don't know).
pub fn file_type(path: &str) -> u16 {
    match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("mp3") => 1,
        Some("m4a") | Some("mp4") | Some("aac") => 4,
        Some("flac") => 5,
        Some("wav") => 11,
        Some("aif") | Some("aiff") => 12,
        _ => 0,
    }
}

pub fn dstr(s: &str) -> Vec<u8> {
    if s.is_ascii() && s.len() <= 126 {
        let mut v = vec![(((s.len() + 1) << 1) | 1) as u8];
        v.extend(s.as_bytes());
        return v;
    }
    let (kind, payload): (u8, Vec<u8>) = if s.is_ascii() {
        (0x40, s.as_bytes().to_vec())
    } else {
        (0x90, s.encode_utf16().flat_map(u16::to_le_bytes).collect())
    };
    let mut v = vec![kind];
    v.extend(((payload.len() + 4) as u16).to_le_bytes());
    v.push(0);
    v.extend(payload);
    v
}

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}
fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn align4(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(4) {
        v.push(0);
    }
}

/// Rows of these tables carry their position in the page (0x20 per row).
fn has_index_shift(table: u32) -> bool {
    matches!(table, TRACKS | ARTISTS | ALBUMS)
}

fn track_row(t: &Track) -> Vec<u8> {
    let mut r = vec![0u8; 0x5E + 21 * 2];
    put16(&mut r, 0x00, 0x24);
    put32(&mut r, 0x04, 0x000C_0700);
    put32(&mut r, 0x08, t.sample_rate);
    put32(&mut r, 0x10, t.file_size);
    // Unknowns, as Rekordbox writes them.
    put16(&mut r, 0x18, 0xFA80);
    put16(&mut r, 0x1A, 0x05E7);
    put32(&mut r, 0x1C, t.artwork_id);
    put32(&mut r, 0x20, t.key_id);
    put32(&mut r, 0x28, t.label_id);
    put32(&mut r, 0x30, t.bitrate);
    put32(&mut r, 0x38, t.bpm_x100);
    put32(&mut r, 0x3C, t.genre_id);
    put32(&mut r, 0x40, t.album_id);
    put32(&mut r, 0x44, t.artist_id);
    put32(&mut r, 0x48, t.id);
    put16(&mut r, 0x4E, t.play_count);
    put16(&mut r, 0x50, t.year);
    put16(&mut r, 0x52, t.sample_depth);
    put16(&mut r, 0x54, t.duration_sec);
    put16(&mut r, 0x56, 0x29);
    r[0x58] = t.color_id;
    r[0x59] = t.rating;
    put16(&mut r, 0x5A, t.file_type);
    put16(&mut r, 0x5C, 0x03);
    let strings: [&str; 21] = [
        "",               // 0 isrc
        "",               // 1 lyricist
        "3",              // 2 unknown (Rekordbox writes "3")
        "3",              // 3 unknown
        "",               // 4
        "",               // 5 message
        "",               // 6 kuvo public
        "ON",             // 7 autoload hot cues
        "",               // 8
        "",               // 9
        &t.date_added,    // 10
        &t.release_date,  // 11
        "",               // 12 mix name
        "",               // 13
        &t.analyze_path,  // 14
        &t.analyze_date,  // 15
        &t.comment,       // 16
        &t.title,         // 17
        "",               // 18
        &t.file_name,     // 19
        &t.file_path,     // 20
    ];
    for (i, s) in strings.iter().enumerate() {
        let ofs = r.len() as u16;
        put16(&mut r, 0x5E + i * 2, ofs);
        r.extend(dstr(s));
    }
    r
}

fn id_name_row(id: u32, name: &str) -> Vec<u8> {
    let mut r = id.to_le_bytes().to_vec();
    r.extend(dstr(name));
    r
}

fn artist_row(id: u32, name: &str) -> Vec<u8> {
    let mut r = vec![0u8; 10];
    put16(&mut r, 0, 0x60);
    put32(&mut r, 4, id);
    r[8] = 0x03;
    r[9] = 10; // name follows
    r.extend(dstr(name));
    r
}

fn album_row(a: &Album) -> Vec<u8> {
    let mut r = vec![0u8; 22];
    put16(&mut r, 0, 0x80);
    put32(&mut r, 8, a.artist_id);
    put32(&mut r, 12, a.id);
    r[20] = 0x03;
    r[21] = 22;
    r.extend(dstr(&a.name));
    r
}

fn key_row(id: u32, name: &str) -> Vec<u8> {
    let mut r = id.to_le_bytes().to_vec();
    r.extend(id.to_le_bytes());
    r.extend(dstr(name));
    r
}

fn color_row(id: u8, name: &str) -> Vec<u8> {
    let mut r = vec![0, 0, 0, 0, id];
    r.extend((id as u16).to_le_bytes());
    r.push(0);
    r.extend(dstr(name));
    r
}

fn node_row(n: &Node) -> Vec<u8> {
    let mut r = vec![0u8; 20];
    put32(&mut r, 0, n.parent_id);
    put32(&mut r, 8, n.sort_order);
    put32(&mut r, 12, n.id);
    put32(&mut r, 16, n.is_folder as u32);
    r.extend(dstr(&n.name));
    r
}

fn entry_row(index: u32, track: u32, playlist: u32) -> Vec<u8> {
    let mut r = index.to_le_bytes().to_vec();
    r.extend(track.to_le_bytes());
    r.extend(playlist.to_le_bytes());
    r
}

/// The browse columns players offer; the same in every export.
const COLUMN_NAMES: [(u16, u16, &str); 27] = [
    (1, 0x80, "GENRE"), (2, 0x81, "ARTIST"), (3, 0x82, "ALBUM"), (4, 0x83, "TRACK"),
    (5, 0x85, "BPM"), (6, 0x86, "RATING"), (7, 0x87, "YEAR"), (8, 0x88, "REMIXER"),
    (9, 0x89, "LABEL"), (10, 0x8A, "ORIGINAL ARTIST"), (11, 0x8B, "KEY"), (12, 0x8D, "CUE"),
    (13, 0x8E, "COLOR"), (14, 0x92, "TIME"), (15, 0x93, "BITRATE"), (16, 0x94, "FILE NAME"),
    (17, 0x84, "PLAYLIST"), (18, 0x98, "HOT CUE BANK"), (19, 0x95, "HISTORY"), (20, 0x91, "SEARCH"),
    (21, 0x96, "COMMENTS"), (22, 0x8C, "DATE ADDED"), (23, 0x97, "DJ PLAY COUNT"), (24, 0x90, "FOLDER"),
    (25, 0xA1, "DEFAULT"), (26, 0xA2, "ALPHABET"), (27, 0xAA, "MATCHING"),
];

fn column_row(id: u16, number: u16, name: &str) -> Vec<u8> {
    // Column names are UTF-16 wrapped in U+FFFA … U+FFFB.
    let payload: Vec<u8> = std::iter::once(0xFFFAu16)
        .chain(name.encode_utf16())
        .chain(std::iter::once(0xFFFB))
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut r = id.to_le_bytes().to_vec();
    r.extend(number.to_le_bytes());
    r.push(0x90);
    r.extend(((payload.len() + 4) as u16).to_le_bytes());
    r.push(0);
    r.extend(payload);
    r
}

/// Tables 17 and 18: menu layout constants, the same in every export.
const TABLE17: [[u16; 4]; 22] = [
    [1, 1, 0x163, 0], [5, 6, 0x105, 0], [6, 7, 0x163, 0], [7, 8, 0x163, 0], [8, 9, 0x163, 0],
    [9, 10, 0x163, 0], [10, 11, 0x163, 0], [13, 15, 0x163, 0], [14, 19, 0x104, 0], [15, 20, 0x106, 0],
    [16, 21, 0x163, 0], [18, 23, 0x163, 0], [2, 2, 2, 1], [3, 3, 3, 2], [4, 4, 1, 3], [11, 12, 0x63, 4],
    [17, 5, 0x63, 5], [19, 22, 0x63, 6], [20, 18, 0x63, 7], [27, 26, 0x263, 8], [24, 17, 0x63, 9],
    [22, 27, 0x63, 10],
];
const TABLE18: [[u16; 4]; 17] = [
    [1, 6, 1, 0], [0x15, 7, 1, 0], [0x0E, 8, 1, 0], [8, 9, 1, 0], [9, 10, 1, 0], [10, 11, 1, 0],
    [0x0F, 0x0D, 1, 0], [0x0D, 0x0F, 1, 0], [0x17, 0x10, 1, 0], [0x16, 0x11, 1, 0], [0x19, 0, 0x100, 0],
    [0x1A, 1, 0x200, 0], [2, 2, 0x300, 0], [3, 3, 0x400, 0], [5, 4, 0x500, 0], [6, 5, 0x600, 0],
    [0x0B, 0x0C, 0x700, 0],
];

fn quad_row(q: &[u16; 4]) -> Vec<u8> {
    q.iter().flat_map(|v| v.to_le_bytes()).collect()
}

const COLOR_NAMES: [&str; 8] = ["Pink", "Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple"];

/// Size of the row index for `n` rows: full groups of 16 take 0x24 bytes,
/// the last one only what it uses.
fn index_size(n: usize) -> usize {
    (n / 16) * 0x24 + if !n.is_multiple_of(16) { 4 + 2 * (n % 16) } else { 0 }
}

/// One page's rows: (heap bytes, row offsets).
type Page = (Vec<u8>, Vec<u16>);

/// Rows packed into pages.
fn pack(table: u32, rows: &[Vec<u8>]) -> Result<Vec<Page>, String> {
    let mut pages: Vec<Page> = vec![];
    let mut heap: Vec<u8> = vec![];
    let mut offs: Vec<u16> = vec![];
    for row in rows {
        let mut row = row.clone();
        align4(&mut row);
        if offs.len() >= MAX_ROWS || HEAP + heap.len() + row.len() + index_size(offs.len() + 1) > PAGE {
            if offs.is_empty() {
                return Err(format!("a row of table {} is too large for a page ({} bytes)", table, row.len()));
            }
            pages.push((std::mem::take(&mut heap), std::mem::take(&mut offs)));
            if HEAP + row.len() + index_size(1) > PAGE {
                return Err(format!("a row of table {} is too large for a page ({} bytes)", table, row.len()));
            }
        }
        if has_index_shift(table) {
            put16(&mut row, 2, (offs.len() as u16) * 0x20);
        }
        offs.push(heap.len() as u16);
        heap.extend(row);
    }
    if !offs.is_empty() {
        pages.push((heap, offs));
    }
    Ok(pages)
}

fn data_page(index: u32, table: u32, next: u32, heap: &[u8], offs: &[u16]) -> Vec<u8> {
    let mut p = vec![0u8; PAGE];
    let n = offs.len();
    put32(&mut p, 0x04, index);
    put32(&mut p, 0x08, table);
    put32(&mut p, 0x0C, next);
    put32(&mut p, 0x10, 1);
    // 13 bits: row offsets allocated; 11 bits: rows present.
    let packed = (n as u32 & 0x1FFF) | ((n as u32) << 13);
    p[0x18] = packed as u8;
    p[0x19] = (packed >> 8) as u8;
    p[0x1A] = (packed >> 16) as u8;
    p[0x1B] = 0x24; // data page
    put16(&mut p, 0x1C, (PAGE - HEAP - heap.len() - index_size(n)) as u16);
    put16(&mut p, 0x1E, heap.len() as u16);
    put16(&mut p, 0x20, n as u16);
    p[HEAP..HEAP + heap.len()].copy_from_slice(heap);
    for (g, chunk) in offs.chunks(16).enumerate() {
        let base = PAGE - g * 0x24;
        let present: u16 = if chunk.len() == 16 { 0xFFFF } else { (1u16 << chunk.len()) - 1 };
        put16(&mut p, base - 4, present);
        put16(&mut p, base - 2, present);
        for (i, o) in chunk.iter().enumerate() {
            put16(&mut p, base - 6 - 2 * i, *o);
        }
    }
    p
}

fn index_page(index: u32, table: u32, next: u32, first_data: Option<u32>) -> Vec<u8> {
    let mut p = vec![0u8; PAGE];
    put32(&mut p, 0x04, index);
    put32(&mut p, 0x08, table);
    put32(&mut p, 0x0C, next);
    put32(&mut p, 0x10, 1);
    p[0x1B] = 0x64; // index page
    put16(&mut p, 0x20, 0x1FFF);
    put16(&mut p, 0x22, 0x1FFF);
    put16(&mut p, 0x24, 0x03EC);
    put32(&mut p, 0x28, index);
    put32(&mut p, 0x2C, first_data.unwrap_or(0x03FF_FFFF));
    put32(&mut p, 0x30, 0x03FF_FFFF);
    put16(&mut p, 0x38, 0); // no index entries
    put16(&mut p, 0x3A, 0x1FFF);
    for i in 0..0x3EC {
        put32(&mut p, 0x3C + i * 4, 0x1FFF_FFF8);
    }
    p
}

fn rows_for(e: &Export, table: u32) -> Vec<Vec<u8>> {
    match table {
        TRACKS => e.tracks.iter().map(track_row).collect(),
        GENRES => e.genres.iter().map(|(i, n)| id_name_row(*i, n)).collect(),
        ARTISTS => e.artists.iter().map(|(i, n)| artist_row(*i, n)).collect(),
        ALBUMS => e.albums.iter().map(album_row).collect(),
        LABELS => e.labels.iter().map(|(i, n)| id_name_row(*i, n)).collect(),
        KEYS => e.keys.iter().map(|(i, n)| key_row(*i, n)).collect(),
        ARTWORK => e.artwork.iter().map(|(i, n)| id_name_row(*i, n)).collect(),
        COLORS => COLOR_NAMES.iter().enumerate().map(|(i, n)| color_row(i as u8 + 1, n)).collect(),
        PLAYLIST_TREE => e.nodes.iter().map(node_row).collect(),
        PLAYLIST_ENTRIES => e
            .entries
            .iter()
            .flat_map(|(pl, ts)| ts.iter().enumerate().map(move |(i, t)| entry_row(i as u32 + 1, *t, *pl)))
            .collect(),
        COLUMNS => COLUMN_NAMES.iter().map(|(i, n, s)| column_row(*i, *n, s)).collect(),
        17 => TABLE17.iter().map(quad_row).collect(),
        18 => TABLE18.iter().map(quad_row).collect(),
        _ => vec![],
    }
}

/// The whole file.
pub fn write(e: &Export) -> Result<Vec<u8>, String> {
    write_rows(|table| rows_for(e, table))
}

fn write_rows(rows: impl Fn(u32) -> Vec<Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut pages: Vec<Vec<u8>> = vec![vec![0u8; PAGE]];
    let mut pointers = vec![];
    for table in 0..NUM_TABLES {
        let packed = pack(table, &rows(table))?;
        let index = pages.len() as u32;
        let first_data = (!packed.is_empty()).then_some(index + 1);
        let candidate = index + 1 + packed.len() as u32;
        pages.push(index_page(index, table, first_data.unwrap_or(candidate), first_data));
        for (i, (heap, offs)) in packed.iter().enumerate() {
            let me = index + 1 + i as u32;
            let next = if i + 1 < packed.len() { me + 1 } else { candidate };
            pages.push(data_page(me, table, next, heap, offs));
        }
        let last = candidate - 1;
        pages.push(vec![0u8; PAGE]); // the empty candidate
        pointers.push((table, candidate, index, last));
    }
    let total = pages.len() as u32;
    let h = &mut pages[0];
    put32(h, 0x04, PAGE as u32);
    put32(h, 0x08, NUM_TABLES);
    put32(h, 0x0C, total); // next unused page
    put32(h, 0x10, 5);
    put32(h, 0x14, 1); // sequence
    for (i, (t, cand, first, last)) in pointers.iter().enumerate() {
        let o = 0x1C + i * 16;
        put32(h, o, *t);
        put32(h, o + 4, *cand);
        put32(h, o + 8, *first);
        put32(h, o + 12, *last);
    }
    Ok(pages.concat())
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// A DeviceSQL string at `pos`.
fn string_at(b: &[u8], pos: usize) -> Option<String> {
    let kind = *b.get(pos)?;
    if kind & 1 == 1 {
        let len = (kind >> 1) as usize;
        return Some(String::from_utf8_lossy(b.get(pos + 1..pos + len)?).into());
    }
    let len = u16_at(b, pos + 1)?;
    let body = b.get(pos + 4..pos + len.max(4))?;
    Some(match kind {
        0x90 => String::from_utf16_lossy(&body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => String::from_utf8_lossy(body).into(),
    })
}

/// Absolute offsets of the present rows of one table, following its page
/// chain as players do. Deleted rows (clear bits) are skipped.
fn table_rows(b: &[u8], table: u32) -> Result<Vec<usize>, String> {
    let n = u32_at(b, 8).ok_or("not an export.pdb")? as usize;
    let Some(i) = (0..n).find(|i| u32_at(b, 0x1C + i * 16) == Some(table)) else { return Ok(vec![]) };
    let first = u32_at(b, 0x1C + i * 16 + 8).ok_or("truncated header")?;
    let last = u32_at(b, 0x1C + i * 16 + 12).ok_or("truncated header")?;
    let mut out = vec![];
    let (mut page, mut seen) = (first, 0usize);
    loop {
        let base = page as usize * PAGE;
        if base + PAGE > b.len() || seen > b.len() / PAGE {
            return Err(format!("table {table}: broken page chain"));
        }
        seen += 1;
        if b[base + 0x1B] & 0x40 == 0 {
            let packed = b[base + 0x18] as usize | (b[base + 0x19] as usize) << 8 | (b[base + 0x1A] as usize) << 16;
            let small = packed & 0x1FFF;
            let large = u16_at(b, base + 0x22).unwrap_or(0);
            // Row offsets allocated: num_rows_large when it is in use.
            let nrows = if large > small && large != 0x1FFF { large } else { small };
            for g in 0..nrows.div_ceil(16) {
                let gb = base + PAGE - g * 0x24;
                let present = u16_at(b, gb - 4).unwrap_or(0);
                for i in 0..16.min(nrows - g * 16) {
                    if present >> i & 1 == 1 {
                        out.push(base + HEAP + u16_at(b, gb - 6 - 2 * i).unwrap_or(0));
                    }
                }
            }
        }
        if page == last {
            break;
        }
        page = u32_at(b, base + 0x0C).ok_or("truncated page")?;
    }
    Ok(out)
}

/// Read an `export.pdb`, one rekordbox made or one [`write`] made: tracks,
/// the names they refer to, artwork paths, the playlist tree and entries.
/// Fields this crate doesn't model (remixer, composer, history, …) are
/// left out, so `write(&read(b)?)` keeps what players browse by.
pub fn read(b: &[u8]) -> Result<Export, String> {
    if b.len() < PAGE || !b.len().is_multiple_of(PAGE) || u32_at(b, 4) != Some(PAGE as u32) {
        return Err("not an export.pdb".into());
    }
    let s = |pos: usize| string_at(b, pos).unwrap_or_default();
    let u32f = |pos: usize| u32_at(b, pos).unwrap_or(0);
    let u16f = |pos: usize| u16_at(b, pos).unwrap_or(0) as u16;
    let id_name = |t: u32| -> Result<Vec<(u32, String)>, String> { Ok(table_rows(b, t)?.into_iter().map(|r| (u32f(r), s(r + 4))).collect()) };
    let mut e = Export { genres: id_name(GENRES)?, labels: id_name(LABELS)?, artwork: id_name(ARTWORK)?, ..Default::default() };
    for r in table_rows(b, TRACKS)? {
        let ts = |i: usize| s(r + u16_at(b, r + 0x5E + i * 2).unwrap_or(0));
        e.tracks.push(Track {
            id: u32f(r + 0x48),
            title: ts(17),
            artist_id: u32f(r + 0x44),
            album_id: u32f(r + 0x40),
            genre_id: u32f(r + 0x3C),
            label_id: u32f(r + 0x28),
            key_id: u32f(r + 0x20),
            artwork_id: u32f(r + 0x1C),
            color_id: b.get(r + 0x58).copied().unwrap_or(0),
            rating: b.get(r + 0x59).copied().unwrap_or(0),
            bpm_x100: u32f(r + 0x38),
            duration_sec: u16f(r + 0x54),
            bitrate: u32f(r + 0x30),
            sample_rate: u32f(r + 0x08),
            sample_depth: u16f(r + 0x52),
            file_size: u32f(r + 0x10),
            file_type: u16f(r + 0x5A),
            year: u16f(r + 0x50),
            play_count: u16f(r + 0x4E),
            comment: ts(16),
            date_added: ts(10),
            release_date: ts(11),
            file_path: ts(20),
            file_name: ts(19),
            analyze_path: ts(14),
            analyze_date: ts(15),
        });
    }
    for r in table_rows(b, ARTISTS)? {
        // Subtype 0x64 keeps the name offset in a u16 at 0x0A, 0x60 in a byte at 0x09.
        let ofs = if u16f(r) == 0x64 { u16_at(b, r + 0x0A).unwrap_or(0) } else { b.get(r + 9).copied().unwrap_or(0) as usize };
        e.artists.push((u32f(r + 4), s(r + ofs)));
    }
    for r in table_rows(b, ALBUMS)? {
        let ofs = if u16f(r) == 0x84 { u16_at(b, r + 0x16).unwrap_or(0) } else { b.get(r + 21).copied().unwrap_or(0) as usize };
        e.albums.push(Album { id: u32f(r + 12), name: s(r + ofs), artist_id: u32f(r + 8) });
    }
    e.keys = table_rows(b, KEYS)?.into_iter().map(|r| (u32f(r), s(r + 8))).collect();
    for r in table_rows(b, PLAYLIST_TREE)? {
        e.nodes.push(Node { parent_id: u32f(r), sort_order: u32f(r + 8), id: u32f(r + 12), is_folder: u32f(r + 16) != 0, name: s(r + 20) });
    }
    let mut entries: std::collections::BTreeMap<u32, Vec<(u32, u32)>> = Default::default();
    for r in table_rows(b, PLAYLIST_ENTRIES)? {
        entries.entry(u32f(r + 8)).or_default().push((u32f(r), u32f(r + 4)));
    }
    e.entries = entries
        .into_iter()
        .map(|(pl, mut v)| {
            v.sort_unstable();
            (pl, v.into_iter().map(|(_, t)| t).collect())
        })
        .collect();
    Ok(e)
}

/// A history playlist a player wrote on the stick: the tracks played in
/// one session, in play order.
#[derive(Debug, Clone)]
pub struct History {
    pub id: u32,
    /// As the player named it ("HISTORY 001", …).
    pub name: String,
    pub track_ids: Vec<u32>,
}

/// The play history CDJs and XDJs record on the stick (the history playlist
/// and entry tables rekordbox imports from), oldest playlist first. Empty
/// when nothing was played since the export was written.
pub fn read_history(b: &[u8]) -> Result<Vec<History>, String> {
    if b.len() < PAGE || !b.len().is_multiple_of(PAGE) || u32_at(b, 4) != Some(PAGE as u32) {
        return Err("not an export.pdb".into());
    }
    let u32f = |pos: usize| u32_at(b, pos).unwrap_or(0);
    let mut out: Vec<History> = table_rows(b, HISTORY_PLAYLISTS)?
        .into_iter()
        .map(|r| History { id: u32f(r), name: string_at(b, r + 4).unwrap_or_default(), track_ids: vec![] })
        .collect();
    out.sort_by_key(|h| h.id);
    // Rows: track id, playlist id, position.
    let mut entries: std::collections::BTreeMap<u32, Vec<(u32, u32)>> = Default::default();
    for r in table_rows(b, HISTORY_ENTRIES)? {
        entries.entry(u32f(r + 4)).or_default().push((u32f(r + 8), u32f(r)));
    }
    for h in &mut out {
        if let Some(mut v) = entries.remove(&h.id) {
            v.sort_unstable();
            h.track_ids = v.into_iter().map(|(_, t)| t).collect();
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod read {
    //! A minimal reader (the way players walk the file), for tests.
    use super::PAGE;
    use std::collections::HashMap;

    fn u16_at(b: &[u8], o: usize) -> usize {
        u16::from_le_bytes([b[o], b[o + 1]]) as usize
    }
    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
    }

    pub fn string(b: &[u8], pos: usize) -> String {
        let kind = b[pos];
        if kind == 0x40 || kind == 0x90 {
            let len = u16_at(b, pos + 1);
            let body = &b[pos + 4..pos + len];
            return if kind == 0x90 {
                String::from_utf16_lossy(&body.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else {
                String::from_utf8_lossy(body).into()
            };
        }
        let len = (kind >> 1) as usize - 1;
        String::from_utf8_lossy(&b[pos + 1..pos + 1 + len]).into()
    }

    /// Absolute offsets of every row of a table.
    pub fn rows(b: &[u8], table: u32) -> Vec<usize> {
        let n = u32_at(b, 8) as usize;
        let mut tables = HashMap::new();
        for i in 0..n {
            let o = 0x1C + i * 16;
            tables.insert(u32_at(b, o), (u32_at(b, o + 8), u32_at(b, o + 12)));
        }
        let (first, last) = tables[&table];
        let mut out = vec![];
        let mut page = first;
        loop {
            let base = page as usize * PAGE;
            assert_eq!(u32_at(b, base + 4), page, "page index");
            assert_eq!(u32_at(b, base + 8), table, "page type");
            if b[base + 0x1B] & 0x40 == 0 {
                let packed = b[base + 0x18] as usize | (b[base + 0x19] as usize) << 8 | (b[base + 0x1A] as usize) << 16;
                let nrows = packed >> 13;
                for g in 0..nrows.div_ceil(16) {
                    let gb = base + PAGE - g * 0x24;
                    let present = u16_at(b, gb - 4);
                    for i in 0..16.min(nrows - g * 16) {
                        assert!(present >> i & 1 == 1);
                        out.push(base + 0x28 + u16_at(b, gb - 6 - 2 * i));
                    }
                }
            }
            if page == last {
                break;
            }
            page = u32_at(b, base + 0x0C);
        }
        out
    }

    pub fn track_string(b: &[u8], row: usize, i: usize) -> String {
        string(b, row + u16_at(b, row + 0x5E + i * 2))
    }

    pub fn u32_field(b: &[u8], o: usize) -> u32 {
        u32_at(b, o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(n: u32) -> Export {
        let mut e = Export {
            artists: vec![(1, "Ätzend Artist".into()), (2, "B".into())],
            albums: vec![Album { id: 1, name: "LP".into(), artist_id: 1 }],
            genres: vec![(1, "House".into())],
            labels: vec![(1, "Label".into())],
            keys: vec![(1, "8A".into())],
            nodes: vec![
                Node { id: 1, parent_id: 0, sort_order: 0, is_folder: true, name: "Selecta".into() },
                Node { id: 2, parent_id: 1, sort_order: 0, is_folder: false, name: "Warm up".into() },
            ],
            ..Default::default()
        };
        for i in 1..=n {
            e.tracks.push(Track {
                id: i,
                title: format!("Track {i} — long title {}", "x".repeat(60)),
                artist_id: 1 + i % 2,
                album_id: 1,
                key_id: 1,
                bpm_x100: 12400,
                duration_sec: 300,
                file_type: 1,
                file_path: format!("/Contents/A/LP/{i}.mp3"),
                file_name: format!("{i}.mp3"),
                analyze_path: format!("/PIONEER/USBANLZ/P000/{i:08X}/ANLZ0000.DAT"),
                date_added: "2026-12-22".into(),
                ..Default::default()
            });
        }
        e.entries.push((2, (1..=n).rev().collect()));
        e
    }

    #[test]
    fn strings_encode_like_rekordbox() {
        assert_eq!(dstr(""), [0x03]);
        assert_eq!(dstr("Pink"), [0x0B, b'P', b'i', b'n', b'k']);
        let long = dstr(&"a".repeat(200));
        assert_eq!((long[0], u16::from_le_bytes([long[1], long[2]])), (0x40, 204));
        let u = dstr("é");
        assert_eq!(u, [0x90, 6, 0, 0, 0xE9, 0]);
        assert_eq!(read::string(&u, 0), "é");
    }

    #[test]
    fn constant_tables_match_a_real_export() {
        // Bytes of the first color and column rows of a Rekordbox export.
        assert_eq!(color_row(1, "Pink"), [0, 0, 0, 0, 1, 1, 0, 0, 0x0B, b'P', b'i', b'n', b'k']);
        let c = column_row(1, 0x80, "GENRE");
        assert_eq!(&c[..8], &[1, 0, 0x80, 0, 0x90, 0x12, 0, 0]);
        assert_eq!(&c[8..10], &[0xFA, 0xFF]);
        assert_eq!(c.len(), 22);
    }

    #[test]
    fn writes_a_file_that_reads_back() {
        let e = sample(500); // several track pages
        let b = write(&e).unwrap();
        assert_eq!(b.len() % PAGE, 0);
        assert_eq!(read::u32_field(&b, 0x0C) as usize, b.len() / PAGE);
        let tracks = read::rows(&b, TRACKS);
        assert_eq!(tracks.len(), 500);
        let first = tracks[0];
        assert_eq!(read::u32_field(&b, first + 0x48), 1);
        assert_eq!(read::track_string(&b, first, 20), "/Contents/A/LP/1.mp3");
        assert!(read::track_string(&b, first, 17).starts_with("Track 1 — long"));
        assert_eq!(read::track_string(&b, first, 7), "ON");
        // Index shift counts rows within each page.
        let second = tracks[1];
        assert_eq!(u16::from_le_bytes([b[second + 2], b[second + 3]]), 0x20);
        let entries = read::rows(&b, PLAYLIST_ENTRIES);
        assert_eq!(entries.len(), 500);
        // Small rows: the page fills up by count, not size.
        for p in 1..b.len() / PAGE {
            let o = p * PAGE;
            if b[o + 0x1B] == 0x24 {
                let n = (b[o + 0x18] as usize | (b[o + 0x19] as usize) << 8 | (b[o + 0x1A] as usize) << 16) >> 13;
                assert!(n <= MAX_ROWS && b[o + 0x18] as usize == n, "page {p}: {n} rows");
            }
        }
        assert_eq!(read::u32_field(&b, entries[0]), 1);
        assert_eq!(read::u32_field(&b, entries[0] + 4), 500, "reversed order kept");
        let artists = read::rows(&b, ARTISTS);
        assert_eq!(read::string(&b, artists[0] + 10), "Ätzend Artist");
        let nodes = read::rows(&b, PLAYLIST_TREE);
        assert_eq!(read::string(&b, nodes[1] + 20), "Warm up");
        assert_eq!(read::rows(&b, COLORS).len(), 8);
        assert_eq!(read::rows(&b, COLUMNS).len(), 27);
        assert_eq!(read::rows(&b, 17).len(), 22);
        assert_eq!(read::rows(&b, 19).len(), 0, "empty history");
    }

    #[test]
    fn reads_back_what_it_writes() {
        let mut e = sample(300);
        e.artwork.push((7, "/PIONEER/Artwork/00001/a7.jpg".into()));
        e.tracks[2].artwork_id = 7;
        e.tracks[2].comment = "Ünïcode comment".into();
        let r = super::read(&write(&e).unwrap()).unwrap();
        assert_eq!(r.tracks.len(), 300);
        let t = &r.tracks[2];
        assert_eq!((t.id, t.artwork_id, t.bpm_x100, t.duration_sec, t.file_type), (3, 7, 12400, 300, 1));
        assert_eq!((t.file_path.as_str(), t.analyze_path.as_str(), t.comment.as_str()), ("/Contents/A/LP/3.mp3", "/PIONEER/USBANLZ/P000/00000003/ANLZ0000.DAT", "Ünïcode comment"));
        assert_eq!(r.artists, e.artists);
        assert_eq!(r.albums.len(), 1);
        assert_eq!((r.albums[0].name.as_str(), r.albums[0].artist_id), ("LP", 1));
        assert_eq!((r.genres.clone(), r.keys.clone(), r.artwork.clone()), (e.genres.clone(), e.keys.clone(), e.artwork.clone()));
        assert_eq!(r.nodes.len(), 2);
        assert!(r.nodes[0].is_folder && r.nodes[1].name == "Warm up" && r.nodes[1].parent_id == 1);
        assert_eq!(r.entries, e.entries, "playlist order kept");
        // And again: a read export writes the same bytes.
        assert_eq!(write(&r).unwrap(), write(&super::read(&write(&r).unwrap()).unwrap()).unwrap());
        assert!(super::read(&[0u8; 100]).is_err());
    }

    #[test]
    fn reads_the_history_players_record() {
        let e = sample(5);
        let b = super::write_rows(|t| match t {
            super::HISTORY_PLAYLISTS => [(2u32, "HISTORY 002"), (1, "HISTORY 001")]
                .iter()
                .map(|(id, n)| {
                    let mut r = id.to_le_bytes().to_vec();
                    r.extend(dstr(n));
                    r
                })
                .collect(),
            // track, playlist, position: out of order on purpose.
            super::HISTORY_ENTRIES => [(4u32, 1u32, 2u32), (2, 1, 1), (5, 2, 1), (3, 1, 3)]
                .iter()
                .map(|(t, p, i)| [t.to_le_bytes(), p.to_le_bytes(), i.to_le_bytes()].concat())
                .collect(),
            t => super::rows_for(&e, t),
        })
        .unwrap();
        let h = super::read_history(&b).unwrap();
        assert_eq!(h.iter().map(|h| (h.id, h.name.as_str(), h.track_ids.clone())).collect::<Vec<_>>(), vec![
            (1, "HISTORY 001", vec![2, 4, 3]),
            (2, "HISTORY 002", vec![5]),
        ]);
        assert!(super::read_history(&write(&e).unwrap()).unwrap().is_empty());
    }

    #[test]
    fn free_and_used_sizes_add_up() {
        let b = write(&sample(40)).unwrap();
        for p in 1..b.len() / PAGE {
            let o = p * PAGE;
            if b[o + 0x1B] == 0x24 {
                let free = u16::from_le_bytes([b[o + 0x1C], b[o + 0x1D]]) as usize;
                let used = u16::from_le_bytes([b[o + 0x1E], b[o + 0x1F]]) as usize;
                let n = (b[o + 0x18] as usize | (b[o + 0x19] as usize) << 8 | (b[o + 0x1A] as usize) << 16) >> 13;
                assert_eq!(free + used + index_size(n) + HEAP, PAGE, "page {p}");
            }
        }
    }
}
