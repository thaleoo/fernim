//! Renders one fixed 320×180 frame that exercises the renderer's quality
//! features: a filled and stroked circle, thin lines of width 1, 3 and 6,
//! overlapping half-transparent circles and a small rotated square.
//!
//! ```text
//! cargo run -p fernim-render --example quality_showcase -- [--msaa N] [--transparent] <out.png>
//! ```
//!
//! `--msaa` sets the samples per pixel (1, 2, 4 or 8; default 4).
//! `--transparent` renders over a fully transparent background instead of the
//! scene's.

use fernim_core::prelude::*;
use fernim_core::timeline::Timeline;
use fernim_render::{GpuContext, RenderError, RenderOptions, render_png};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: quality_showcase [--msaa N] [--transparent] <out.png>";

fn showcase() -> Timeline {
    let mut sc = Scene::new(SceneConfig {
        width: 320,
        height: 180,
        ..SceneConfig::default()
    });

    let mut circle = Circle::new(1.4).fill(BLUE, 0.9).stroke(WHITE, 6.0).build();
    circle.root_mut().shift(Vec3::new(-4.6, 1.4, 0.0));
    sc.add(circle);

    for (w, y) in [(1.0, 3.2), (3.0, 2.6), (6.0, 2.0)] {
        sc.add(Line::new(Vec3::new(-1.8, y, 0.0), Vec3::new(6.2, y, 0.0)).stroke(WHITE, w));
    }

    for (color, x) in [(RED, -0.6), (GREEN, 0.6), (YELLOW, 1.8)] {
        let mut c = Circle::new(1.1).fill(color, 0.5).build();
        c.stroke.width = 0.0;
        c.root_mut().shift(Vec3::new(x, -1.2, 0.0));
        sc.add(c);
    }

    let mut sq = Square::new(1.2)
        .fill(PURPLE, 1.0)
        .stroke(WHITE, 3.0)
        .build();
    sq.root_mut().rotate_about(PI / 7.0, ORIGIN);
    sq.root_mut().shift(Vec3::new(4.6, -1.4, 0.0));
    sc.add(sq);

    sc.finish()
}

fn parse() -> Result<(PathBuf, bool, Option<u32>), String> {
    let mut out = None;
    let mut transparent = false;
    let mut msaa = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--msaa" => {
                let v = args.next().ok_or("--msaa needs a value")?;
                msaa = Some(v.parse().map_err(|_| format!("invalid --msaa value {v}"))?);
            }
            "--transparent" => transparent = true,
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            _ if out.is_some() => return Err("more than one output path".into()),
            _ => out = Some(PathBuf::from(a)),
        }
    }
    out.map(|o| (o, transparent, msaa))
        .ok_or_else(|| "missing output path".into())
}

fn run(out: &Path, transparent: bool, msaa: Option<u32>) -> Result<(), RenderError> {
    let tl = showcase();
    let gpu = GpuContext::new()?;
    let mut opts = RenderOptions::from(tl.config());
    if transparent {
        opts.background = Some(Color(0.0, 0.0, 0.0, 0.0));
    }
    if let Some(n) = msaa {
        opts.msaa = n;
    }
    render_png(&tl, 0.0, &gpu, opts, out)?;
    println!("wrote {} ({})", out.display(), gpu.adapter_name());
    Ok(())
}

fn main() -> ExitCode {
    let (out, transparent, msaa) = match parse() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&out, transparent, msaa) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
