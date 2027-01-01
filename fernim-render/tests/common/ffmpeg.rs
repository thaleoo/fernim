//! Whether the tests that make a video can run here.

use std::process::Command;
use std::sync::OnceLock;

/// `true` if ffmpeg runs and has libx264; otherwise prints the skip line.
pub fn has_x264() -> bool {
    has("libx264")
}

/// `true` if ffmpeg runs and has this encoder; otherwise prints the skip line. ffmpeg is asked
/// once per test binary.
pub fn has(encoder: &str) -> bool {
    static ENCODERS: OnceLock<Option<String>> = OnceLock::new();
    let encoders = ENCODERS.get_or_init(|| {
        let encoders = Command::new("ffmpeg")
            .args(["-v", "error", "-encoders"])
            .output();
        let encoders = encoders.ok().filter(|o| o.status.success())?;
        Some(String::from_utf8_lossy(&encoders.stdout).into_owned())
    });
    let Some(encoders) = encoders else {
        println!("skipping: ffmpeg not found");
        return false;
    };
    let has_it = encoders.split_whitespace().any(|word| word == encoder);
    if !has_it {
        println!("skipping: ffmpeg has no {encoder}");
    }
    has_it
}
