//! What a file says of its video, with `ffprobe`.

use crate::error::VideoError;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// What is known of a video before any of its frames.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Info {
    /// Its size as it is seen: turned as the file says, and with square pixels.
    pub width: u32,
    pub height: u32,
    /// Frames per second. If not all of them last the same, the mean.
    pub fps: f64,
    /// In seconds.
    pub duration: f64,
    pub has_sound: bool,
    /// The decoder that it needs, if it is not the usual one.
    pub decoder: Option<&'static str>,
    /// Whether nothing says how its colors were encoded, and it is as large as those of high
    /// definition, which players then take for BT.709.
    pub is_hd_untold: bool,
}

impl Info {
    /// How many frames it has, at least one.
    pub fn count(&self) -> u64 {
        ((self.duration * self.fps).round() as u64).max(1)
    }
}

/// `path` with its protocol, so that no name is taken for an option or an address.
pub(crate) fn input(path: &Path) -> OsString {
    let mut input = OsString::from("file:");
    input.push(path);
    input
}

/// What `ffprobe` prints of `path` with these arguments.
fn ask(path: &Path, args: &[&str]) -> Result<String, VideoError> {
    let output = Command::new("ffprobe")
        .args(["-loglevel", "error", "-of", "default=noprint_wrappers=1"])
        .args(args)
        .arg(input(path))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => VideoError::FfmpegNotFound,
            _ => VideoError::Io {
                path: path.into(),
                source: e,
            },
        })?;
    let said = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        return Err(unreadable(path, said.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn unreadable(path: &Path, message: impl Into<String>) -> VideoError {
    VideoError::Unreadable {
        path: path.into(),
        message: message.into(),
    }
}

pub(crate) fn probe(path: &Path) -> Result<Info, VideoError> {
    // a clearer reason than that of ffprobe
    std::fs::File::open(path).map_err(|source| VideoError::Io {
        path: path.into(),
        source,
    })?;
    let fields = "stream=codec_name,width,height,sample_aspect_ratio,avg_frame_rate,r_frame_rate,\
                  duration,color_space:stream_tags=alpha_mode,rotate:stream_side_data=rotation:\
                  format=duration";
    let text = ask(path, &["-select_streams", "v:0", "-show_entries", fields])?;
    let mut info = read(&text).map_err(|message| unreadable(path, message))?;
    if !(info.duration.is_finite() && info.duration > 0.0) {
        // as those that a browser records: its last frame tells
        let packets = ["-select_streams", "v:0", "-show_entries", "packet=pts_time"];
        let last = numbers(&ask(path, &packets)?, "pts_time").fold(0.0, f64::max);
        info.duration = last + 1.0 / info.fps;
    }
    let sound = ["-select_streams", "a:0", "-show_entries", "stream=index"];
    info.has_sound = ask(path, &sound)?.contains("index=");
    Ok(info)
}

/// What the lines `name=value` with this name have.
fn values<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let all = text.lines().filter_map(|line| line.trim().split_once('='));
    all.filter(move |(own, _)| *own == name)
        .map(|(_, value)| value)
}

/// Those of them that are a number, or a ratio such as `30000/1001` or `4:3`.
fn numbers<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = f64> + 'a {
    values(text, name).filter_map(|value| match value.split_once(['/', ':']) {
        Some((a, b)) => Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?),
        None => value.parse().ok(),
    })
}

fn read(text: &str) -> Result<Info, String> {
    let positive = |name| numbers(text, name).find(|x| x.is_finite() && *x > 0.0);
    let (Some(width), Some(height)) = (positive("width"), positive("height")) else {
        return Err("it has none".into());
    };
    let fps = ["avg_frame_rate", "r_frame_rate"].map(positive);
    let fps = fps.into_iter().flatten().next().unwrap_or(25.0).min(240.0);
    let width = (width * positive("sample_aspect_ratio").unwrap_or(1.0)).round();
    let turned = ["rotation", "TAG:rotate"].map(|name| numbers(text, name).next());
    let turned = turned.into_iter().flatten().next().unwrap_or(0.0);
    let is_on_its_side = (turned.abs() % 180.0 - 90.0).abs() < 45.0;
    let (width, height) = match is_on_its_side {
        true => (height, width),
        false => (width, height),
    };
    // the usual decoder leaves out what is transparent
    let has_alpha = values(text, "TAG:alpha_mode").any(|mode| mode == "1");
    let decoder = match values(text, "codec_name").next() {
        Some("vp9") if has_alpha => Some("libvpx-vp9"),
        Some("vp8") if has_alpha => Some("libvpx"),
        _ => None,
    };
    let space = values(text, "color_space").next().unwrap_or("unknown");
    Ok(Info {
        width: width as u32,
        height: height as u32,
        fps,
        // that of the stream goes first, if it has its own
        duration: positive("duration").unwrap_or(0.0),
        has_sound: false,
        decoder,
        is_hd_untold: space == "unknown" && width.min(height) >= 720.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ffprobe_says_is_understood() {
        let text = "codec_name=h264\nwidth=1920\nheight=1080\nsample_aspect_ratio=1:1\n\
                    color_space=unknown\nr_frame_rate=30/1\navg_frame_rate=30000/1001\n\
                    duration=N/A\nrotation=-90\nduration=12.5\n";
        let info = read(text).unwrap();
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!((info.fps, info.duration), (30000.0 / 1001.0, 12.5));
        assert!(info.decoder.is_none() && info.is_hd_untold);
        assert_eq!(info.count(), 375);

        let text = "codec_name=vp9\nwidth=720\nheight=576\nsample_aspect_ratio=16:15\n\
                    color_space=bt709\nr_frame_rate=25/1\navg_frame_rate=0/0\nduration=N/A\n\
                    TAG:alpha_mode=1\nTAG:rotate=180\n";
        let info = read(text).unwrap();
        assert_eq!((info.width, info.height, info.fps), (768, 576, 25.0));
        assert_eq!((info.decoder, info.duration), (Some("libvpx-vp9"), 0.0));
        assert!(!info.is_hd_untold);

        assert_eq!(read("duration=3.0\n"), Err("it has none".into()));
    }
}
