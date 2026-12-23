//! Put a folder of audio files on a USB stick as one playlist that CDJs and
//! rekordbox can browse and play:
//!
//!   cargo run --release --example folder_to_stick -- ~/Music/Friday /Volumes/MYSTICK
//!
//! Copies the files to `/Contents/<playlist>/`, writes each track's analysis
//! (waveforms on macOS, an empty grid) and `PIONEER/rekordbox/export.pdb`.
//! It replaces any export already on the stick: try it on a spare one.
//! For beat grids, analyse the tracks first (e.g. with the `beatgrid` crate)
//! and pass `anlz::grid(bpm, first_downbeat, duration)` to `anlz::build`.

use cdj_export::{anlz, pdb, wave};
use std::path::{Path, PathBuf};

fn main() -> Result<(), String> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [folder, stick] = &args[..] else {
        return Err("usage: folder_to_stick <music folder> <stick root>".into());
    };
    let playlist = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Playlist")
        .to_string();
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| pdb::file_type(&p.to_string_lossy()) != 0)
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no audio files in {}", folder.display()));
    }

    let today = "2026-01-01".to_string();
    let mut export = pdb::Export::default();
    export.artists.push((1, String::new()));
    for (n, src) in files.iter().enumerate() {
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        let dest = format!("/Contents/{}/{}", safe(&playlist), safe(&name));
        println!("{:>3}/{}  {name}", n + 1, files.len());
        let target = stick.join(dest.trim_start_matches('/'));
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::copy(src, &target).map_err(|e| format!("copy {name}: {e}"))?;

        let waves = wave::compute(src);
        let samples = if pdb::file_type(&name) == 1 {
            std::fs::read(src)
                .ok()
                .and_then(|d| anlz::mp3_samples(&d))
                .unwrap_or(0)
        } else {
            0
        };
        let analysis = anlz::build(
            &dest,
            &anlz::Base::default(),
            &[],
            &[],
            waves.as_ref(),
            samples,
        );
        let dir = stick.join(anlz::dir_for(&dest).trim_start_matches('/'));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("ANLZ0000.DAT"), &analysis.dat).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("ANLZ0000.EXT"), &analysis.ext).map_err(|e| e.to_string())?;

        // Length from the 150-per-second detail waveform, when there is one.
        let duration = waves
            .as_ref()
            .map(|w| w.detail.len() as f64 / 150.0)
            .unwrap_or(0.0);
        let size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        export.tracks.push(pdb::Track {
            id: n as u32 + 1,
            title: Path::new(&name)
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .to_string(),
            artist_id: 1,
            duration_sec: duration.round().min(65535.0) as u16,
            bitrate: if duration > 0.0 {
                (size as f64 * 8.0 / duration / 1000.0).round() as u32
            } else {
                0
            },
            sample_rate: 44100,
            sample_depth: 16,
            file_size: size.min(u32::MAX as u64) as u32,
            file_type: pdb::file_type(&name),
            date_added: today.clone(),
            file_path: dest.clone(),
            file_name: name,
            analyze_path: format!("{}/ANLZ0000.DAT", anlz::dir_for(&dest)),
            analyze_date: today.clone(),
            ..Default::default()
        });
    }
    export.nodes.push(pdb::Node {
        id: 1,
        parent_id: 0,
        sort_order: 0,
        is_folder: false,
        name: playlist.clone(),
    });
    export.entries.push((1, (1..=files.len() as u32).collect()));

    let pdb_path = stick.join("PIONEER/rekordbox/export.pdb");
    std::fs::create_dir_all(pdb_path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&pdb_path, pdb::write(&export)?).map_err(|e| e.to_string())?;
    println!(
        "Wrote playlist \"{playlist}\" with {} tracks to {}",
        files.len(),
        stick.display()
    );
    Ok(())
}

/// A FAT32-safe file or folder name.
fn safe(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    t.trim_end_matches(['.', ' ']).chars().take(120).collect()
}
