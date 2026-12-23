<h1 align="center">cdj-export</h1>

<p align="center">
  <b>Write Pioneer CDJ / rekordbox USB sticks without rekordbox.</b><br>
  The <code>export.pdb</code> library, beat grids, cues and colour waveforms, in pure Rust with no dependencies.
</p>

<p align="center">
  <a href="https://github.com/faboweb/cdj-export/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/faboweb/cdj-export/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://crates.io/crates/cdj-export"><img alt="crates.io" src="https://img.shields.io/crates/v/cdj-export.svg"></a>
  <a href="https://docs.rs/cdj-export"><img alt="docs.rs" src="https://img.shields.io/docsrs/cdj-export"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-blue.svg"></a>
  <img alt="dependencies: 0" src="https://img.shields.io/badge/dependencies-0-brightgreen.svg">
  <img alt="tested on rekordbox 7" src="https://img.shields.io/badge/tested%20on-rekordbox%207-ff4d6d.svg">
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/faboweb/cdj-export/main/docs/waveform.svg" alt="The colour waveform cdj-export wrote for a track, as rekordbox shows it" width="100%">
</p>

Your library lives in Traktor, Serato, Engine, a folder or your own app, and
the club has CDJs. cdj-export writes the stick directly, so the round trip
through rekordbox isn't needed:

- 🎚️ **Playlists the players can browse:** tracks, artists, albums, keys, colours, ratings and the playlist tree.
- 📐 **Beat grids** from a BPM and first downbeat, so sync and quantize work.
- 🎯 **Hot cues and memory cues** with colours, comments and loops.
- 🌈 **Waveforms:** the preview, the scrolling detail and the colour waveforms, computed from the audio.
- ♻️ **Keeps rekordbox's analysis** where a track has some, and only swaps in your cues and the stick path.

Pair it with [**beatgrid**](https://github.com/faboweb/beatgrid) to get
grids for tracks nobody has analysed yet.

## Try it

```sh
git clone https://github.com/faboweb/cdj-export && cd cdj-export
cargo run --release --example folder_to_stick -- ~/Music/Friday /Volumes/MYSTICK
```

That copies the folder onto the stick as one playlist, with waveforms, and
writes the library. The example replaces the stick's existing export, so
use a spare stick (the library can also read and amend one, see below).

## What it writes

| File | Contents |
|---|---|
| `PIONEER/rekordbox/export.pdb` | Tracks, artists, albums, keys, colours, playlist tree and entries, browse columns |
| `PIONEER/USBANLZ/…/ANLZ0000.DAT` | Path, VBR index (`PVBR`), beat grid (`PQTZ`), preview waveforms (`PWAV`, `PWV2`), cues (`PCOB`) |
| `PIONEER/USBANLZ/…/ANLZ0000.EXT` | Path, scrolling waveform (`PWV3`), colour waveforms (`PWV5`, `PWV4`), cues (`PCOB`, `PCO2` with comments and loops) |

For tracks rekordbox already analysed, `anlz::build` keeps rekordbox's own
files (grid, waveforms, phrases) and only swaps in the stick path and the
cues. Everything else is built from scratch from a BPM and first downbeat
(`anlz::grid`), cues, and waveforms (`wave::compute`).

## Use it as a library

```rust
use cdj_export::{anlz, pdb, wave};
use std::path::Path;

let stick_path = "/Contents/Artist/Album/track.mp3";
let audio = Path::new("/music/track.mp3");

// Analysis files for one track.
let beats = anlz::grid(124.0, 0.48, 360.0); // BPM, first downbeat (s), duration (s)
let waves = wave::compute(audio);
let samples = std::fs::read(audio).ok().and_then(|d| anlz::mp3_samples(&d)).unwrap_or(0);
let files = anlz::build(stick_path, &anlz::Base::default(), &beats, &[], waves.as_ref(), samples);
let dir = anlz::dir_for(stick_path); // write files.dat / files.ext into <stick><dir>/

// The library: fill pdb::Export with tracks and playlists, then
let bytes = pdb::write(&export)?;    // -> <stick>/PIONEER/rekordbox/export.pdb
```

To add to a stick instead of replacing it, read its library first, keep
what you want and write it back:

```rust
let old = pdb::read(&std::fs::read("/Volumes/STICK/PIONEER/rekordbox/export.pdb")?)?;
// old.tracks, old.nodes (playlist tree), old.entries (playlist -> track ids), ...
```

`pdb::read` reads exports written by rekordbox as well as by this crate.

The caller copies the audio to `/Contents/…` and points each track's
`analyze_path` at its `ANLZ0000.DAT`.

## Format notes

These were found by testing against rekordbox 7 on macOS. A wrong detail
makes rekordbox reject the whole analysis file: the track then shows no
preview, grid or cues.

- **`PVBR` is required in the DAT.** It is 400 zero entries plus one final
  u32: for MP3 the sample count (Xing/Info frame count, +1 for files
  encoded with LAME 3.99, × samples per frame); for other formats 0.
- **`PQTZ` is required in the DAT**, even with no beats. A track without a
  grid gets an empty one.
- **`PWV4` is required in the EXT.** rekordbox draws the list preview from
  it and shows nothing without it. Its 6 bytes per column are undocumented;
  `anlz` fills them from linear fits to real exports. `PWV5` packs
  3-bit R, G, B and the `PWV3` height into a u16.
- **`PCOB` header.** The u32 after the entry count is `0xFFFFFFFF` for hot
  cues and empty memory lists, and *count − 1* for a non-empty memory
  list. Hot-cue entries link to `0xFFFF` / `0xFFFF`.
- **`PSSI` (phrases) is XOR-masked** in USB exports: byte `i ≥ 18` is
  XORed with `(mask[(i − 18) % 19] + len_entries) & 0xFF`.
- **rekordbox follows the analyze path stored in `export.pdb`**, so the
  `USBANLZ` folder name need not match its own hash.

## Status and limits

Waveforms are computed on macOS (audio decoded with the system's
`afconvert`). Everything else is plain Rust and runs anywhere.

- Tested on rekordbox 7 (macOS): playlists browse, tracks load with grid,
  cues and waveforms, for both rekordbox-analysed and from-scratch tracks.
  **Not yet tested on CDJ hardware.**
- Writes no `ANLZ0000.2EX` (3-band waveforms for CDJ-3000-class players)
  and no `exportLibrary.db` (OneLibrary). rekordbox converts the stick to
  OneLibrary itself when it opens it.
- FLAC files that rekordbox never analysed get no `PVB2` seek index.

## FAQ

### How do I export Traktor, Serato or Engine DJ playlists to a CDJ USB stick without rekordbox?

Read your playlists and cue points from the other app (for Traktor, its
`collection.nml`), copy the audio to the stick, then build the analysis
files with `anlz::build` and the library with `pdb::write`. The
[`folder_to_stick`](examples/folder_to_stick.rs) example is a complete,
short version of this for a plain folder.

### Will tracks that rekordbox has never analysed play on CDJs?

Yes. cdj-export builds the analysis files from scratch: a beat grid from a
BPM and first downbeat, the waveforms from the audio, and your cues. Use
[beatgrid](https://github.com/faboweb/beatgrid) to detect the BPM and
downbeat when you don't have them.

### Why does rekordbox show no waveform, grid or cues for my exported track?

rekordbox drops a whole analysis file if one required tag is missing. The
[format notes](#format-notes) list the ones it insists on: `PVBR` and
`PQTZ` in the DAT, `PWV4` in the EXT. cdj-export always writes them.

### Does it write the newer `exportLibrary.db` (OneLibrary)?

No, it writes the `export.pdb` that every CDJ and XDJ reads. rekordbox 7
converts the stick to OneLibrary itself when it opens it.

### Can I use it in a closed-source or commercial app?

Yes. It is MIT-licensed, with no dependencies.

## Related projects

| Project | Language | Licence | What it does |
|---|---|---|---|
| **cdj-export** | Rust | MIT | Writes `export.pdb` and ANLZ files, from scratch or from rekordbox's |
| [crate-digger](https://github.com/Deep-Symmetry/crate-digger) | Java | EPL-2.0 (or MPL/LGPL) | Reads `export.pdb` and ANLZ files; the reference for the formats |
| [rekordbox-pdb-rs](https://github.com/fragmede/rekordbox-pdb-rs) | Rust | MIT | Reads and writes `export.pdb` (no analysis files) |
| [rbox](https://github.com/dylanljones/rbox) | Rust, Python/JS bindings | GPL-3.0 | Reads and edits rekordbox's local and export data |
| [rbxport](https://github.com/chrisle/rbxport) | Rust | see repo | A music library app with USB export and Pro DJ Link |

## Credits

The layouts follow Deep Symmetry's reverse-engineering work
([crate-digger](https://github.com/Deep-Symmetry/crate-digger) and the
[DJ Link analysis](https://djl-analysis.deepsymmetry.org/)), checked byte
for byte against exports rekordbox made.

Pioneer DJ, CDJ and rekordbox are trademarks of AlphaTheta Corporation. This
project is not affiliated with or endorsed by them.

## License

MIT
