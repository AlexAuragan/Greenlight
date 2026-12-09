use super::*;
use std::{
    fs::File,
    io::Read,
    os::fd::{AsRawFd, FromRawFd},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::Instant,
};

fn pty() -> (File, File) {
    let (mut master, mut slave) = (-1, -1);
    assert_eq!(
        unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
            )
        },
        0
    );
    for fd in [master, slave] {
        assert_eq!(
            unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) },
            0
        );
    }
    unsafe { (File::from_raw_fd(master), File::from_raw_fd(slave)) }
}
struct Output(mpsc::Sender<Vec<u8>>);
impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.send(bytes.to_vec()).unwrap();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn prompt(output: &mpsc::Receiver<Vec<u8>>) -> String {
    let mut text = String::new();
    while !text.ends_with("> ") {
        text.push_str(
            &String::from_utf8(output.recv_timeout(Duration::from_secs(5)).unwrap()).unwrap(),
        );
    }
    text
}

#[test]
fn terminal_serializes_children_cancels_partial_input_and_rejects_unavailable_choices() {
    let (mut keyboard, input) = pty();
    let second_input = input.try_clone().unwrap();
    let (writer, output) = mpsc::channel();
    let (queued_writer, queued_output) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    let first = std::thread::spawn(move || {
        decide(
            input.as_raw_fd(),
            &mut Output(writer),
            "child first",
            "command: cat source.txt\u{1b}[2J",
            ApprovalMode::Tool,
            || {
                if stop.load(Ordering::SeqCst) {
                    bail!("cancelled without decision");
                }
                Ok(())
            },
        )
    });
    let first_text = prompt(&output);
    assert!(first_text.contains("child first"));
    assert!(first_text.contains("\\u{1b}[2J"));
    assert!(!first_text.contains('\u{1b}'));
    keyboard.write_all(b"y").unwrap(); // Partial input belongs only to the first child.
    let queued_cancel = Arc::new(AtomicBool::new(false));
    let queued_stop = queued_cancel.clone();
    let queued_fd = second_input.try_clone().unwrap();
    let queued = std::thread::spawn(move || {
        decide(
            queued_fd.as_raw_fd(),
            &mut Output(queued_writer),
            "cancelled waiter",
            "[y/n]",
            ApprovalMode::Human,
            || {
                if queued_stop.load(Ordering::SeqCst) {
                    bail!("cancelled while queued");
                }
                Ok(())
            },
        )
    });
    assert!(queued_output
        .recv_timeout(Duration::from_millis(100))
        .is_err());
    queued_cancel.store(true, Ordering::SeqCst);
    assert!(queued
        .join()
        .unwrap()
        .unwrap_err()
        .to_string()
        .contains("queued"));
    cancel.store(true, Ordering::SeqCst);
    assert!(first
        .join()
        .unwrap()
        .unwrap_err()
        .to_string()
        .contains("without decision"));
    let (writer, output) = mpsc::channel();
    let second = std::thread::spawn(move || {
        decide(
            second_input.as_raw_fd(),
            &mut Output(writer),
            "child second",
            "[y/n]",
            ApprovalMode::Human,
            || Ok(()),
        )
    });
    assert!(prompt(&output).contains("child second"));
    keyboard.write_all(b"\n").unwrap();
    assert!(prompt(&output).contains("Invalid decision")); // Cancelled 'y' was flushed.
    keyboard.write_all(b"p\ny\n").unwrap();
    assert!(prompt(&output).contains("Invalid decision")); // Invalid grants cannot smuggle a later answer.
    keyboard.write_all(b"n\n").unwrap();
    assert_eq!(second.join().unwrap().unwrap(), "n");
}

#[test]
fn terminal_disconnect_never_records_a_denial() {
    let (keyboard, input) = pty();
    let (writer, output) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        decide(
            input.as_raw_fd(),
            &mut Output(writer),
            "child",
            "[y/n]",
            ApprovalMode::Human,
            || Ok(()),
        )
    });
    prompt(&output);
    drop(keyboard);
    assert!(worker
        .join()
        .unwrap()
        .unwrap_err()
        .to_string()
        .contains("closed"));
}

/// Run only this test in an actual terminal subprocess, with scripted human input.
/// The test body (including the real Engine) is unchanged in the child process.
pub(crate) fn run_pty_process(name: &str) -> Option<String> {
    const MARKER: &str = "GREENLIGHT_TERMINAL_ACCEPTANCE";
    if std::env::var(MARKER).as_deref() == Ok(name) {
        return None;
    }
    let (mut terminal, input) = pty();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(MARKER, name)
        .stdin(input.try_clone().unwrap())
        .stdout(input.try_clone().unwrap())
        .stderr(input)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut transcript = String::new();
    let mut answered = 0;
    loop {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("Terminal acceptance timed out: {transcript}");
        }
        let mut poll = libc::pollfd {
            fd: terminal.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut poll, 1, 50) } > 0 && poll.revents & libc::POLLIN != 0 {
            let mut buffer = [0; 8192];
            match terminal.read(&mut buffer) {
                Ok(count) => transcript.push_str(&String::from_utf8_lossy(&buffer[..count])),
                Err(error) if error.raw_os_error() == Some(libc::EIO) => {}
                Err(error) => panic!("Terminal read: {error}"),
            }
            let prompts = transcript.matches("\r\n> ").count();
            if prompts > answered {
                assert_eq!(prompts, answered + 1, "Overlapping decisions: {transcript}");
                terminal.write_all(b"y\n").unwrap();
                answered = prompts;
            }
        }
        if let Some(status) = child.try_wait().unwrap() {
            // Every prompt is printed before the child's final assertions/exit.
            assert!(status.success(), "Terminal subprocess failed: {transcript}");
            return Some(transcript);
        }
    }
}

pub(crate) fn run_noninteractive_process(name: &str) -> bool {
    const MARKER: &str = "GREENLIGHT_NONINTERACTIVE_ACCEPTANCE";
    if std::env::var(MARKER).as_deref() == Ok(name) {
        return false;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(MARKER, name)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "Noninteractive test failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    true
}
