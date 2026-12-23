# cdj-export

Write USB sticks that Pioneer CDJ / XDJ players and rekordbox read, without
rekordbox: the `export.pdb` library and the per-track `ANLZ` analysis files
(beat grid, hot and memory cues, waveforms).

Pure Rust, no dependencies. Waveforms are computed from the audio on macOS
(decoded with the system's `afconvert`).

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

## Example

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

- Tested on rekordbox 7 (macOS): playlists browse, tracks load with grid,
  cues and waveforms, for both rekordbox-analysed and from-scratch tracks.
  **Not yet tested on CDJ hardware.**
- Writes no `ANLZ0000.2EX` (3-band waveforms for CDJ-3000-class players)
  and no `exportLibrary.db` (OneLibrary). rekordbox converts the stick to
  OneLibrary itself when it opens it.
- FLAC files that rekordbox never analysed get no `PVB2` seek index.

## Credits

The layouts follow Deep Symmetry's reverse-engineering work
([crate-digger](https://github.com/Deep-Symmetry/crate-digger) and the
[DJ Link analysis](https://djl-analysis.deepsymmetry.org/)), checked byte
for byte against exports rekordbox made.

Pioneer DJ, CDJ and rekordbox are trademarks of AlphaTheta Corporation. This
project is not affiliated with or endorsed by them.

## License

MIT
