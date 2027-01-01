//! The program that `--watch` runs: its sources, its builds and the processes of its windows.

use crate::cli::WatchError;
use crate::watch::{Build, Sources, Stamp, Window, World};
use fernim_player::link::{self, Message, Order, State};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// How long a process has to end by itself when it is told to.
const END_TIME: Duration = Duration::from_secs(3);

/// The files in what cargo writes next to a program, `motion.d`: lines like
/// `/target/motion: /src/a.rs /src/b.rs`, with `\ ` for each space in a path.
fn sources(d_file: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in d_file.lines() {
        let Some((_, list)) = line.split_once(": ") else {
            continue;
        };
        let mut path = String::new();
        for part in list.split(' ') {
            path.push_str(part);
            if path.ends_with('\\') {
                // it was a space of the path
                path.pop();
                path.push(' ');
            } else if !path.is_empty() {
                paths.push(PathBuf::from(std::mem::take(&mut path)));
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

/// The target directory where `exe` is: one with that name, or with the mark that cargo
/// leaves in it if it has another.
fn target_dir(exe: &Path) -> Option<&Path> {
    let has_name = |dir: &Path| dir.ends_with("target");
    let is_target = |dir: &Path| has_name(dir) || dir.join("CACHEDIR.TAG").is_file();
    let nearest = exe.ancestors().skip(1).find(|dir| is_target(dir))?;
    // with `--target`, the directory of that target has the mark too
    let outer = nearest.parent().filter(|dir| is_target(dir));
    Some(outer.filter(|_| !has_name(nearest)).unwrap_or(nearest))
}

/// The `cargo build` that makes `exe` again, a binary or an example of the package in
/// `manifest_dir`.
fn build_command(
    exe: &Path,
    manifest_dir: &Path,
    features: Option<&str>,
) -> Result<Command, WatchError> {
    let dir = target_dir(exe).ok_or(WatchError::NotCargoRun)?;
    let place: Vec<&OsStr> = exe.strip_prefix(dir).into_iter().flatten().collect();
    let (target, profile, kind, name) = match place[..] {
        [_, dir, _] if dir == "deps" => return Err(WatchError::NotCargoRun),
        [profile, dir, name] if dir == "examples" => (None, profile, "--example", name),
        [target, profile, dir, name] if dir == "examples" => {
            (Some(target), profile, "--example", name)
        }
        [profile, name] => (None, profile, "--bin", name),
        [target, profile, name] => (Some(target), profile, "--bin", name),
        _ => return Err(WatchError::NotCargoRun),
    };
    // the one that ran this program, which may not be the first in PATH
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    command.arg("build");
    command.arg("--manifest-path");
    command.arg(manifest_dir.join("Cargo.toml"));
    // it may be that of `cargo run --target-dir`
    command.arg("--target-dir").arg(dir);
    match profile.to_str() {
        Some("debug") => {}
        Some("release") => drop(command.arg("--release")),
        _ => drop(command.arg("--profile").arg(profile)),
    }
    if let Some(target) = target {
        command.arg("--target").arg(target);
    }
    command.arg(kind).arg(name);
    if let Some(features) = features {
        command.arg("--features").arg(features);
    }
    Ok(command)
}

/// The program that runs now, and how to build it and open its windows.
pub(crate) struct Program {
    exe: PathBuf,
    args: Vec<OsString>,
    build: Command,
    /// The list of sources that cargo leaves.
    list: PathBuf,
    /// What was last read in it.
    sources: Vec<PathBuf>,
}

impl Program {
    pub(crate) fn this(features: Option<&str>) -> Result<Program, WatchError> {
        let exe = std::env::current_exe().map_err(|_| WatchError::NotCargoRun)?;
        let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").ok_or(WatchError::NotCargoRun)?;
        let mut build = build_command(&exe, Path::new(&manifest_dir), features)?;
        build.stdin(Stdio::null());
        let list = exe.with_extension("d");
        if let Err(source) = std::fs::read(&list) {
            return Err(WatchError::Io { path: list, source });
        }
        Ok(Program {
            exe,
            args: std::env::args_os().skip(1).collect(),
            build,
            list,
            sources: Vec::new(),
        })
    }
}

/// The `.rs` files where the modules of `sources` are, or can be.
fn modules_near(sources: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = sources
        .iter()
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .flat_map(|path| [path.with_file_name(""), path.with_extension("")])
        .collect();
    dirs.sort();
    dirs.dedup();
    let entries = dirs.iter().flat_map(std::fs::read_dir).flatten();
    entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .collect()
}

impl World for Program {
    type Build = CargoBuild;
    type Window = WindowProcess;

    fn sources(&mut self, has_failed: bool) -> Sources {
        let at = SystemTime::now();
        // cargo may be writing it
        if let Ok(text) = std::fs::read_to_string(&self.list) {
            self.sources = sources(&text);
            // what a build script writes changes with each build
            let target = target_dir(&self.exe);
            self.sources
                .retain(|s| target.is_none_or(|t| !s.starts_with(t)));
        }
        let mut paths = self.sources.clone();
        if has_failed {
            // cargo only writes the list if all goes well, and the error may be in a module
            // that is new
            paths.extend(modules_near(&self.sources));
        }
        let stamps = paths.into_iter().map(|path| {
            let stamp = Stamp::of(&path);
            (path, stamp)
        });
        Sources {
            stamps: stamps.collect(),
            at,
        }
    }

    fn program(&self) -> Option<Stamp> {
        Stamp::of(&self.exe)
    }

    fn build(&mut self) -> io::Result<CargoBuild> {
        CargoBuild::start(&mut self.build)
    }

    fn open(&mut self, state: Option<State>) -> io::Result<WindowProcess> {
        WindowProcess::start(Command::new(&self.exe).args(&self.args), state)
    }
}

/// Takes the process out of the group of this one, where Ctrl-C goes, to one of its own.
fn apart(command: &mut Command) -> &mut Command {
    command.process_group(0)
}

/// Waits until `child` ends, which was told to. Kills it if it takes too long.
fn wait(child: &mut Child) {
    let start = Instant::now();
    while let Ok(None) = child.try_wait() {
        if start.elapsed() > END_TIME {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A `cargo build`, with the compilers that it runs.
pub(crate) struct CargoBuild {
    cargo: Child,
    guard: Child,
}

/// Ends its own group when its input closes. Cargo is in that group: killing cargo alone would
/// leave the compilers running, and so would a kill of this process.
///
/// `$$` is the shell itself, so it never has the number of a process that is gone and that
/// another one may have now. If it did not lead a group, there would be none to signal.
const GUARD: &str = "read -r _; kill -s TERM -- \"-$$\"";

impl CargoBuild {
    fn start(command: &mut Command) -> io::Result<CargoBuild> {
        let mut guard = apart(Command::new("sh").args(["-c", GUARD]))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let group = guard.id().cast_signed();
        match command.process_group(group).spawn() {
            Ok(cargo) => Ok(CargoBuild { cargo, guard }),
            Err(e) => {
                let _ = guard.kill();
                let _ = guard.wait();
                Err(e)
            }
        }
    }
}

impl Build for CargoBuild {
    fn ended(&mut self) -> Option<bool> {
        match self.cargo.try_wait() {
            Ok(status) => status.map(|s| s.success()),
            Err(_) => Some(false),
        }
    }
}

impl Drop for CargoBuild {
    fn drop(&mut self) {
        let is_running = self.ended().is_none();
        if is_running {
            drop(self.guard.stdin.take());
        } else {
            let _ = self.guard.kill();
        }
        wait(&mut self.guard);
        wait(&mut self.cargo);
    }
}

/// A process with a window.
pub(crate) struct WindowProcess {
    child: Child,
    orders: Option<ChildStdin>,
    /// Where it answers.
    path: PathBuf,
    answers: File,
    /// The start of a line that is not whole yet.
    line: String,
}

/// An empty file with a name that no other has.
fn new_file() -> io::Result<(PathBuf, File)> {
    for n in 0.. {
        let name = format!("{}{}-{n}", link::FILE_PREFIX, std::process::id());
        let path = std::env::temp_dir().join(name);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path);
        match file {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            file => return Ok((path, file?)),
        }
    }
    unreachable!("there are fewer files than numbers")
}

impl WindowProcess {
    fn start(command: &mut Command, state: Option<State>) -> io::Result<WindowProcess> {
        let (path, mut answers) = new_file()?;
        let child = state
            .map_or(Ok(()), |state| writeln!(answers, "{}", Message::At(state)))
            .and_then(|()| {
                command.env(link::VARIABLE, &path).stdin(Stdio::piped());
                apart(command).spawn()
            });
        match child {
            Ok(mut child) => Ok(WindowProcess {
                orders: child.stdin.take(),
                child,
                path,
                answers,
                line: String::new(),
            }),
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                Err(e)
            }
        }
    }
}

impl Window for WindowProcess {
    fn ended(&mut self) -> Option<bool> {
        match self.child.try_wait() {
            Ok(status) => status.map(|s| s.success()),
            Err(_) => Some(false),
        }
    }

    fn heard(&mut self) -> Vec<Message> {
        let _ = self.answers.read_to_string(&mut self.line);
        let whole = self.line.rfind('\n').map_or(0, |end| end + 1);
        let lines: String = self.line.drain(..whole).collect();
        lines.lines().filter_map(|line| line.parse().ok()).collect()
    }

    fn order(&mut self, order: Order) {
        if let Some(orders) = &mut self.orders {
            // it fails if the window has closed, which is seen in the next step
            let _ = writeln!(orders, "{order}");
        }
    }
}

impl Drop for WindowProcess {
    fn drop(&mut self) {
        // the end of its input tells it to close
        self.orders = None;
        wait(&mut self.child);
        // the window removes it too, unless it failed
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_come_from_the_file_of_cargo() {
        let text = "/t/release/examples/motion: /p/motion.rs /p/with\\ two\\ spaces/lib.rs\n\
                    \n\
                    /t/release/motion.d: /p/motion.rs /p/z.rs\n\
                    /p/z.rs:\n";
        let paths = ["/p/motion.rs", "/p/with two spaces/lib.rs", "/p/z.rs"];
        assert_eq!(sources(text), paths.map(PathBuf::from));
        let spaces_in_the_program = "/a\\ b/target/debug/app: /a\\ b/main.rs";
        assert_eq!(
            sources(spaces_in_the_program),
            [PathBuf::from("/a b/main.rs")]
        );
        assert!(sources("").is_empty());
    }

    fn command(exe: &str, features: Option<&str>) -> Result<String, WatchError> {
        let command = build_command(Path::new(exe), Path::new("/p"), features)?;
        let args: Vec<_> = command.get_args().map(|a| a.to_str().unwrap()).collect();
        Ok(args.join(" "))
    }

    #[test]
    fn it_builds_what_was_run() {
        for (exe, args) in [
            (
                "target/release/examples/motion",
                "--release --example motion",
            ),
            ("target/debug/examples/motion", "--example motion"),
            ("target/debug/app", "--bin app"),
            ("target/release/v1.2", "--release --bin v1.2"),
            (
                "target/x86_64-unknown-linux-gnu/release/app",
                "--release --target x86_64-unknown-linux-gnu --bin app",
            ),
            (
                "target/x86_64-unknown-linux-gnu/debug/examples/a",
                "--target x86_64-unknown-linux-gnu --example a",
            ),
            ("target/fast/app", "--profile fast --bin app"),
            ("/home/target/scenes/target/debug/app", "--bin app"),
        ] {
            let dir = &exe[..exe.rfind("target/").unwrap() + "target".len()];
            let start = "build --manifest-path /p/Cargo.toml --target-dir";
            let expected = format!("{start} {dir} {args}");
            assert_eq!(command(exe, None).unwrap(), expected, "{exe}");
        }
        let with_features = command("target/debug/app", Some("text,svg")).unwrap();
        assert!(with_features.ends_with("--bin app --features text,svg"));
    }

    /// Cargo leaves its mark in the target directory and in that of each `--target`.
    #[test]
    fn a_target_with_its_own_mark_is_still_a_target() {
        let name = format!("fernim-program-{}", std::process::id());
        let project = std::env::temp_dir().join(name);
        let triple = "x86_64-unknown-linux-gnu";
        let mut results = Vec::new();
        // the last one is in a project that is itself in a directory called `target`
        for dir in ["target", "other", "target/target"] {
            let dir = project.join(dir);
            for marked in [dir.clone(), dir.join(triple)] {
                std::fs::create_dir_all(&marked).unwrap();
                std::fs::write(marked.join("CACHEDIR.TAG"), "").unwrap();
            }
            for (exe, args) in [
                (dir.join("debug/app"), "--bin app".to_owned()),
                (
                    dir.join(triple).join("debug/app"),
                    format!("--target {triple} --bin app"),
                ),
            ] {
                let expected = format!("--target-dir {} {args}", dir.display());
                results.push((command(exe.to_str().unwrap(), None).unwrap(), expected));
            }
        }
        std::fs::remove_dir_all(&project).unwrap();
        for (command, expected) in results {
            assert!(command.ends_with(&expected), "{command}, not {expected}");
        }
    }

    #[test]
    fn a_program_that_cargo_did_not_run_cannot_be_built() {
        for exe in [
            "/usr/bin/app",
            "app",
            "target/app",
            "target/debug/deps/app-0123",
            "target/a/b/c/d/app",
        ] {
            let error = command(exe, None).unwrap_err();
            assert!(matches!(error, WatchError::NotCargoRun), "{exe}");
            assert!(error.to_string().contains("`cargo run`"), "{error}");
        }
    }

    /// Not a test of its own: the window of the next one.
    #[test]
    fn window() {
        let Some(path) = std::env::var_os(link::VARIABLE) else {
            return;
        };
        let link = link::Link::connect(Path::new(&path)).unwrap();
        let mut answers = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(answers, "{}", Message::At(link.start().unwrap())).unwrap();
        // the link ends the process when its input ends
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_window_gets_the_state_of_the_one_before() {
        let state = State {
            time: 12.35,
            is_paused: true,
            repeats: true,
            slide: Some(3),
            has_aside: true,
        };
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["program::tests::window", "--exact"])
            .stdout(Stdio::null());
        let mut window = WindowProcess::start(&mut command, Some(state)).unwrap();
        let start = Instant::now();
        let heard = loop {
            let heard = window.heard();
            if !heard.is_empty() {
                break heard;
            }
            assert_eq!(window.ended(), None);
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(heard, [Message::At(state)]);
        assert!(window.path.exists());
        // this alone closes it, and it leaves nothing behind
        window.orders = None;
        while window.ended().is_none() {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(window.ended(), Some(true));
        assert!(!window.path.exists());
    }
}
