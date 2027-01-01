//! `--watch` with real processes: this same file runs again as the program that watches and
//! as its windows, and a script does as cargo. The windows do as if they had opened, but
//! never do.
#![cfg(all(unix, feature = "player"))]

use fernim::prelude::*;
use fernim::run_with_args;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// Where the files of a test are, for the processes that it starts.
const DIR: &str = "FERNIM_WATCH_TEST_DIR";

/// Far more than anything here takes.
const TIMEOUT: Duration = Duration::from_secs(60);

/// Not a test of its own: the program that [`Watch`] runs.
#[test]
fn program() {
    if std::env::var_os(DIR).is_none() {
        return;
    }
    if let Err(e) = run_with_args(scenes![scene], ["fernim", "-p", "--watch"]) {
        eprintln!("error: {e}: {:?}", std::error::Error::source(&e));
        std::process::exit(1);
    }
}

/// Does what the file `scene` says.
fn scene(_: &mut Scene) {
    let dir = PathBuf::from(std::env::var_os(DIR).unwrap());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let here = std::env::current_dir().unwrap();
    println!("scene {} in {}", args.join(" "), here.display());
    match &*std::fs::read_to_string(dir.join("scene")).unwrap() {
        "panic" => panic!("the scene is wrong"),
        "open" => {
            let answers = std::env::var_os("FERNIM_PREVIEW_LINK").unwrap();
            let answers = std::fs::OpenOptions::new().append(true).open(answers);
            answers.unwrap().write_all(b"opened\nshown\n").unwrap();
            println!("open");
            // until it is closed, by the user or by the other process
            while !dir.join("close").exists() {
                std::thread::sleep(Duration::from_millis(10));
            }
            std::process::exit(0);
        }
        other => panic!("unexpected {other}"),
    }
}

/// What all the processes write in stdout or in stderr, until the last one ends.
struct Lines {
    receiver: Receiver<String>,
    seen: Vec<String>,
}

impl Lines {
    fn of(output: impl Read + Send + 'static) -> Lines {
        let (send, receiver) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let _ = send.send(line);
            }
        });
        Lines {
            receiver,
            seen: Vec::new(),
        }
    }

    /// Waits for a line that starts like this.
    fn wait(&mut self, start: &str) -> String {
        loop {
            match self.receiver.recv_timeout(TIMEOUT) {
                Ok(line) => self.seen.push(line.clone()),
                Err(e) => panic!("no line `{start}`: {e}, after {:#?}", self.seen),
            }
            if let Some(line) = self.seen.last().filter(|l| l.starts_with(start)) {
                return line.clone();
            }
        }
    }

    /// All the lines, once every process that could write another has ended.
    fn all(&mut self) -> String {
        loop {
            match self.receiver.recv_timeout(TIMEOUT) {
                Ok(line) => self.seen.push(line),
                Err(RecvTimeoutError::Disconnected) => return self.seen.join("\n"),
                Err(RecvTimeoutError::Timeout) => panic!("some process is still there"),
            }
        }
    }
}

/// A directory that is removed with all that it has.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A program that watches, with a source and a cargo of its own. If the test fails, it is
/// killed, and with it all that it started.
struct Watch {
    child: Child,
    stdout: Lines,
    stderr: Lines,
    dir: Dir,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Reads what to do before it says that it runs, as the test may change it then.
const CARGO: &str = "#!/bin/sh
todo=$(cat \"$FERNIM_WATCH_TEST_DIR/build\")
echo \"cargo $*\"
eval \"$todo\"
";

impl Watch {
    fn start(test: &str, scene: &str) -> Watch {
        let name = format!("watch {test} {}", std::process::id());
        let dir = Dir(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        let programs = dir.0.join("target/debug");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::create_dir(dir.0.join("tmp")).unwrap();
        let program = programs.join("app");
        std::fs::hard_link(std::env::current_exe().unwrap(), &program).unwrap();
        let source = dir.0.join("main.rs").display().to_string();
        let list = format!("app: {}\n", source.replace(' ', "\\ "));
        std::fs::write(programs.join("app.d"), list).unwrap();
        std::fs::write(&source, "").unwrap();
        std::fs::write(dir.0.join("scene"), scene).unwrap();
        let cargo = dir.0.join("cargo");
        std::fs::write(&cargo, CARGO).unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut child = Command::new(program)
            .args(["program", "--exact", "--nocapture"])
            .current_dir(&dir.0)
            .env(DIR, &dir.0)
            .env("CARGO", &cargo)
            .env("CARGO_MANIFEST_DIR", "/scenes")
            .env("TMPDIR", dir.0.join("tmp"))
            // no window can open, whatever goes wrong
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap();
        Watch {
            stdout: Lines::of(child.stdout.take().unwrap()),
            stderr: Lines::of(child.stderr.take().unwrap()),
            child,
            dir,
        }
    }

    /// Changes the source, for a build that runs this script.
    fn save(&self, build: &str) {
        std::fs::write(self.dir.0.join("build"), build).unwrap();
        // the size is another one each time, whatever the clock of the files says
        let mut source = std::fs::OpenOptions::new()
            .append(true)
            .open(self.dir.0.join("main.rs"))
            .unwrap();
        source.write_all(b"//\n").unwrap();
    }

    /// Does as a user who closes the window.
    fn close_window(&self) {
        std::fs::write(self.dir.0.join("close"), "").unwrap();
    }

    /// Waits until this process and all those that it started have ended. Checks that they
    /// left no file.
    fn end(&mut self) -> ExitStatus {
        self.stdout.all();
        self.stderr.all();
        let left: Vec<_> = std::fs::read_dir(self.dir.0.join("tmp")).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
        self.child.wait().unwrap()
    }
}

/// A build that does not end, with a compiler that cargo has started.
const LONG_BUILD: &str = "sleep 100 &\necho building\nwait\n";

/// Sends a signal to `child`, or to the group that it leads, as Ctrl-C does. Its number is
/// its own, as nobody has waited for it.
fn signal(name: &str, child: &mut Child, whole_group: bool) {
    assert!(child.id() > 1);
    assert!(child.try_wait().unwrap().is_none(), "it has ended");
    let target = format!("{}{}", if whole_group { "-" } else { "" }, child.id());
    let status = Command::new("sh")
        .args(["-c", "kill -s \"$1\" -- \"$2\"", "sh", name, &target])
        .status();
    assert!(status.unwrap().success());
}

#[test]
fn nothing_is_left_if_it_is_killed() {
    for (name, whole_group) in [("KILL", false), ("TERM", false), ("INT", true)] {
        let mut watch = Watch::start(&format!("signal {name}"), "open");
        watch.stdout.wait("open");
        watch.save(LONG_BUILD);
        watch.stdout.wait("building");
        signal(name, &mut watch.child, whole_group);
        assert_eq!(watch.end().code(), None, "{name}");
    }
}

#[test]
fn closing_the_window_stops_the_build() {
    let mut watch = Watch::start("close", "open");
    watch.stdout.wait("open");
    watch.save(LONG_BUILD);
    watch.stdout.wait("building");
    watch.close_window();
    assert!(watch.end().success());
}

#[test]
fn a_scene_that_panics_can_be_fixed() {
    let no_window = "watch: no window is open";
    let mut watch = Watch::start("panic", "panic");
    let first = watch.stdout.wait("scene");
    let here = watch.dir.0.display().to_string();
    assert_eq!(
        first,
        format!("scene program --exact --nocapture in {here}")
    );
    watch.stderr.wait(no_window);
    watch.save("exit 1");
    let build = watch.stdout.wait("cargo");
    assert_eq!(
        build,
        format!(
            "cargo build --manifest-path /scenes/Cargo.toml --target-dir {here}/target --bin app"
        )
    );
    watch.stderr.wait(no_window);
    std::fs::write(watch.dir.0.join("scene"), "open").unwrap();
    watch.save("exit 0");
    // with the same command line and directory
    assert_eq!(watch.stdout.wait("scene"), first);
    watch.stdout.wait("open");
    watch.close_window();
    assert!(watch.end().success());

    let (stdout, stderr) = (watch.stdout.all(), watch.stderr.all());
    // the build that failed opened none
    assert_eq!(stdout.matches("scene program").count(), 2, "{stdout}");
    assert_eq!(stderr.matches("the scene is wrong").count(), 1, "{stderr}");
    // each window is another process of the same program
    let warnings = usize::from(cfg!(debug_assertions));
    assert_eq!(stderr.matches("--release").count(), warnings, "{stderr}");
}

/// The variable says which file a window writes in and removes.
#[test]
fn a_window_does_not_touch_the_files_of_others() {
    let name = format!("notes fernim-watch-{}", std::process::id());
    let dir = Dir(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join("scene"), "panic").unwrap();
    let notes = dir.0.join("notes.txt");
    std::fs::write(&notes, "mine").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["program", "--exact", "--nocapture"])
        .env(DIR, &dir.0)
        .env("FERNIM_PREVIEW_LINK", &notes)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("it is not a file of --watch"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "mine");
}
