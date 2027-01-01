//! The text of a file: one object or step in each line, so that a change of one is a change
//! of one line.

use super::SceneFile;
use serde::Serialize;
use serde_json::ser::Formatter;
use std::fmt;
use std::io::{self, Write};

/// JSON in one line, with spaces.
struct Line;

impl Formatter for Line {
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

fn line(v: &impl Serialize) -> Result<String, fmt::Error> {
    let mut out = Vec::new();
    let mut s = serde_json::Serializer::with_formatter(&mut out, Line);
    v.serialize(&mut s).map_err(|_| fmt::Error)?;
    String::from_utf8(out).map_err(|_| fmt::Error)
}

fn lines(f: &mut fmt::Formatter<'_>, name: &str, all: &[impl Serialize]) -> fmt::Result {
    write!(f, ",\n  \"{name}\": [")?;
    for (i, one) in all.iter().enumerate() {
        let sep = if i == 0 { "" } else { "," };
        write!(f, "{sep}\n    {}", line(one)?)?;
    }
    f.write_str(if all.is_empty() { "]" } else { "\n  ]" })
}

impl fmt::Display for SceneFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{\n  \"fernim\": {}", self.fernim)?;
        if let Some(settings) = &self.settings {
            write!(f, ",\n  \"settings\": {}", line(settings)?)?;
        }
        lines(f, "objects", &self.objects)?;
        if !self.steps.is_empty() {
            lines(f, "steps", &self.steps)?;
        }
        f.write_str("\n}\n")
    }
}
