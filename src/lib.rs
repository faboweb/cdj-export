//! Write USB exports that Pioneer CDJ / XDJ players and rekordbox read,
//! without rekordbox: put playlists from Traktor, Serato, Engine DJ, a music
//! folder or your own app onto a CDJ USB stick, with beat grids, hot cues,
//! memory cues and waveforms, including tracks rekordbox never analysed.
//!
//! See `examples/folder_to_stick.rs` for a complete export of a folder.
//!
//! * [`pdb`] builds `PIONEER/rekordbox/export.pdb`, the DeviceSQL library
//!   (tracks, artists, albums, keys, colours, playlists).
//! * [`anlz`] builds the per-track analysis files `ANLZ0000.DAT` / `.EXT`
//!   (beat grid, cues, waveforms), from scratch or by re-pathing files
//!   rekordbox made.
//! * [`wave`] computes the waveforms from audio (macOS: decodes with
//!   `afconvert`; elsewhere [`wave::compute`] returns `None`).
//!
//! Copying the audio into `/Contents` and deciding which tracks and
//! playlists go on the stick is up to the caller.

pub mod anlz;
pub mod pdb;
pub mod wave;
