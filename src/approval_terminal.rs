//! One foreground terminal decision at a time; no detached stdin reader survives cancellation.
use super::ApprovalMode;
use anyhow::{bail, Context, Result};
use std::{
    io::{self, IsTerminal, Write},
    sync::{Mutex, TryLockError},
    time::Duration,
};

static FOREGROUND: Mutex<()> = Mutex::new(());

pub(super) fn available() -> bool {
    cfg!(unix) && io::stdin().is_terminal() && io::stderr().is_terminal()
}

pub(super) fn ask(
    label: &str,
    prompt: &str,
    mode: ApprovalMode,
    live: impl Fn() -> Result<()>,
) -> Result<String> {
    if !available() {
        bail!("Live decisions require an interactive terminal or TUI; redirected/closed input is not a decision");
    }
    #[cfg(unix)]
    return decide(
        libc::STDIN_FILENO,
        &mut io::stderr(),
        label,
        prompt,
        mode,
        live,
    );
    #[cfg(not(unix))]
    bail!("CLI live decisions are unsupported on this platform; use the TUI")
}

pub(crate) fn visible(text: &str) -> String {
    text.chars().map(|c| {
        if (c.is_control() && c != '\n') || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}') {
            c.escape_default().to_string()
        } else { c.to_string() }
    }).collect()
}

#[cfg(unix)]
fn decide(
    fd: libc::c_int,
    output: &mut impl Write,
    label: &str,
    prompt: &str,
    mode: ApprovalMode,
    live: impl Fn() -> Result<()>,
) -> Result<String> {
    // Waiting children remain cancellable; none may compete for stdin.
    let _foreground = loop {
        live()?;
        match FOREGROUND.try_lock() {
            Ok(guard) => break guard,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::Poisoned(_)) => bail!("Terminal approval reader unavailable"),
        }
    };
    live()?;
    let mut attributes = std::mem::MaybeUninit::<libc::termios>::uninit();
    if unsafe { libc::tcgetattr(fd, attributes.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error()).context("Cannot inspect terminal input mode");
    }
    if unsafe { attributes.assume_init() }.c_lflag & libc::ICANON == 0 {
        bail!("CLI decisions require normal line input; leave raw terminal mode or use the TUI");
    }
    // Canonical input permits ordinary terminal editing. Never reuse typeahead
    // from a previous child, an invalid line, or a cancelled prompt.
    if unsafe { libc::tcflush(fd, libc::TCIFLUSH) } != 0 {
        return Err(io::Error::last_os_error()).context("Cannot clear terminal approval input");
    }
    struct InputBoundary(libc::c_int);
    impl Drop for InputBoundary {
        fn drop(&mut self) {
            unsafe {
                libc::tcflush(self.0, libc::TCIFLUSH);
            }
        }
    }
    let _boundary = InputBoundary(fd);
    let request = uuid::Uuid::new_v4();
    writeln!(
        output,
        "\n[Decision {request} · {}]\n{}",
        visible(label),
        visible(prompt)
    )?;
    writeln!(
        output,
        "Enter one displayed decision key, then Enter. Other children wait their turn."
    )?;
    write!(output, "> ")?;
    output.flush()?;
    let mut line = Vec::new();
    let mut overflow = false;
    loop {
        live()?;
        let mut poll = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut poll, 1, 50) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error).context("Terminal approval poll failed");
        }
        if ready == 0 {
            continue;
        }
        if poll.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 {
            bail!("Terminal closed; no approval decision was recorded");
        }
        let mut byte = 0u8;
        let count = unsafe { libc::read(fd, (&mut byte as *mut u8).cast(), 1) };
        live()?;
        if count <= 0 {
            bail!("Terminal input closed; no approval decision was recorded");
        }
        if byte == b'\n' {
            if !overflow {
                if let Some(answer) = std::str::from_utf8(&line)
                    .ok()
                    .and_then(|line| mode.normalize(line))
                {
                    live()?;
                    return Ok(answer);
                }
            }
            line.clear();
            overflow = false;
            unsafe {
                libc::tcflush(fd, libc::TCIFLUSH);
            }
            write!(
                output,
                "Invalid decision; enter one of the displayed keys, then Enter.\n> "
            )?;
            output.flush()?;
        } else if line.len() < 32 {
            line.push(byte);
        } else {
            overflow = true;
        }
    }
}

#[cfg(all(test, unix))]
#[path = "approval_terminal_tests.rs"]
pub(super) mod tests;
