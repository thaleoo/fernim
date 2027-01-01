//! Files to samples, with `ffmpeg`.

use crate::error::AudioError;
use fernim_core::sound::SAMPLE_RATE;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::SystemTime;

pub(crate) type Samples = Vec<[f32; 2]>;

/// The seconds of a file that are read, from the first one.
pub(crate) type Part = (f64, f64);

/// What was read: which file, as it was then, and which part of it.
#[derive(PartialEq)]
struct Which {
    path: PathBuf,
    changed: Option<SystemTime>,
    bytes: u64,
    part: Option<Part>,
}

/// The samples of a file, or of a part of it. While something has them, they are not read again.
pub(crate) fn samples(path: &Path, part: Option<Part>) -> Result<Arc<Samples>, AudioError> {
    static KNOWN: Mutex<Vec<(Which, Weak<Samples>)>> = Mutex::new(Vec::new());
    let which = std::fs::metadata(path).ok().map(|file| Which {
        path: std::path::absolute(path).unwrap_or_else(|_| path.into()),
        changed: file.modified().ok(),
        bytes: file.len(),
        part,
    });
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let found = known().iter().find_map(|(one, samples)| {
        let is_it = Some(one) == which.as_ref();
        is_it.then(|| samples.upgrade()).flatten()
    });
    if let Some(samples) = found {
        return Ok(samples);
    }
    let samples = Arc::new(decode(path, part)?);
    let mut known = known();
    known.retain(|(_, samples)| samples.strong_count() > 0);
    known.extend(which.map(|which| (which, Arc::downgrade(&samples))));
    Ok(samples)
}

fn decode(path: &Path, part: Option<Part>) -> Result<Samples, AudioError> {
    // a clearer reason than that of ffmpeg
    let failed = |source| AudioError::Io {
        path: path.into(),
        source,
    };
    std::fs::File::open(path).map_err(failed)?;
    // with its protocol, so that no name is taken for an option or an address
    let mut input = OsString::from("file:");
    input.push(path);
    let mut command = Command::new("ffmpeg");
    command.args(["-nostdin", "-loglevel", "error"]);
    if let Some((from, lasting)) = part {
        command.args(["-ss", &format!("{from:.6}"), "-t", &format!("{lasting:.6}")]);
    }
    command.arg("-i").arg(input).args(["-map", "0:a:0"]);
    if part.is_some() {
        // with silence before it if it starts after the picture that goes with it
        command.args(["-af", "aresample=async=1:first_pts=0"]);
    }
    let output = command
        .args(["-f", "f32le", "-ac", "2", "-ar"])
        .arg(SAMPLE_RATE.to_string())
        .arg("pipe:1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => AudioError::FfmpegNotFound,
            _ => failed(e),
        })?;
    // there may be nothing in that part
    if !output.status.success() || part.is_none() && output.stdout.is_empty() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let message = match message.is_empty() || message.contains("matches no streams") {
            true => "it has none".to_string(),
            false => message,
        };
        return Err(AudioError::Unreadable {
            path: path.into(),
            message,
        });
    }
    let number = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let pairs = output.stdout.chunks_exact(8);
    Ok(pairs.map(|b| [number(&b[..4]), number(&b[4..])]).collect())
}
