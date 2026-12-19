use anyhow::{Context, Result};
use clap::Parser;
use feedpak::Package;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Offline guitar and bass practice")]
struct Args {
    song: Option<PathBuf>,
    #[arg(long, requires = "song")]
    inspect: bool,
}
fn main() -> Result<()> {
    let args = Args::parse();
    let package = Package::open(args.song.as_deref().context("supply a package path")?)?;
    let song = &package.song;
    let m = &song.metadata;
    println!(
        "{} — {}  {:.3} s",
        m.title,
        m.artist,
        m.duration.as_secs_f64()
    );
    if let Some(album) = &m.album {
        println!("Album: {album}")
    }
    if let Some(year) = m.year {
        println!("Year: {year}")
    }
    for a in &song.arrangements {
        println!(
            "{} ({}, {:?})  {}  {:?}  capo {}  {} cents  {} notes ({} chords)",
            a.name,
            a.id,
            a.instrument,
            a.tuning.labels(a.instrument).join(" "),
            a.tuning.offsets,
            a.tuning.capo,
            a.tuning.cents,
            a.count(),
            a.chords.len()
        );
    }
    for s in &song.stems {
        println!(
            "Stem {}  {}  {}  enabled={}",
            s.id, s.path, s.codec, s.enabled
        )
    }
    Ok(())
}
