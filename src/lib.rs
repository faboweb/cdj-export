//! Write USB exports that Pioneer CDJ / XDJ players and rekordbox read,
//! without rekordbox.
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
