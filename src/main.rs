use libc::{c_void, winsize};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::ExitStatusExt,
    },
    process::{Command, Stdio},
    ptr,
};

type Handle = *mut c_void;
unsafe extern "C" {
    fn new_terminal(cols: u16, rows: u16) -> Handle;
    fn frame(t: Handle, buf: *mut u8, cap: usize) -> usize;
    fn ghostty_terminal_free(t: Handle);
    fn ghostty_terminal_vt_write(t: Handle, data: *const u8, len: usize);
    fn ghostty_terminal_resize(t: Handle, cols: u16, rows: u16, w: u32, h: u32) -> i32;
}
struct Terminal(Handle);
impl Drop for Terminal {
    fn drop(&mut self) {
        unsafe { ghostty_terminal_free(self.0) }
    }
}

// Never pass child escape sequences through to the agent transcript.
#[derive(Default)]
struct Text {
    bytes: Vec<u8>,
    cr: bool,
}
impl vte::Perform for Text {
    fn print(&mut self, c: char) {
        if self.cr {
            self.bytes.push(b'\n');
            self.cr = false;
        }
        if !c.is_control() {
            self.bytes
                .extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }
    fn execute(&mut self, b: u8) {
        match b {
            b'\r' => self.cr = true,
            b'\n' | b'\t' => {
                self.cr = false;
                self.bytes.push(b)
            }
            _ => {}
        }
    }
}
fn packet(kind: u8, data: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(&[kind])?;
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(data)?;
    out.flush()
}
impl Terminal {
    fn send(&self) -> io::Result<()> {
        let mut buf = vec![0; 16384];
        loop {
            let n = unsafe { frame(self.0, buf.as_mut_ptr(), buf.len()) };
            if n <= buf.len() {
                return packet(b'F', &buf[..n]);
            }
            if n > 16 * 1024 * 1024 {
                return Err(io::Error::other("terminal frame too large"));
            }
            buf.resize(n, 0);
        }
    }
}
fn run() -> io::Result<i32> {
    let mut args = env::args_os().skip(1);
    let shell = args
        .next()
        .ok_or_else(|| io::Error::other("expected program"))?;
    let mut size = winsize {
        ws_col: 120,
        ws_row: 32,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let t = Terminal(unsafe { new_terminal(size.ws_col, size.ws_row) });
    if t.0.is_null() {
        return Err(io::Error::other("terminal initialization failed"));
    }
    let (mut master, mut slave) = (-1, -1);
    if unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    let mut reader = unsafe { File::from_raw_fd(master) };
    let writer = unsafe { File::from_raw_fd(slave) };
    // Pi spawns us detached. No controlling terminal: even /dev/tty cannot prompt.
    if unsafe { libc::getsid(0) != libc::getpid() } {
        return Err(io::Error::other("requires a dedicated session"));
    }
    if unsafe { libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut child = Command::new(shell)
        .args(args)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("PAGER", "cat")
        .env("GIT_TERMINAL_PROMPT", "0")
        .spawn()?;
    // Stay alive to drain the PTY and report the child's signal on group cancellation.
    unsafe {
        libc::signal(libc::SIGTERM, libc::SIG_IGN);
    }
    let mut parser = vte::Parser::new();
    let mut text = Text::default();
    let mut buf = [0; 32768];
    let mut control = Vec::new();
    let mut dirty = true;
    let mut eof = false;
    let mut count = 0usize;
    loop {
        let mut fds = [
            libc::pollfd {
                fd: if eof { -1 } else { reader.as_raw_fd() },
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: 0,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let rc = unsafe { libc::poll(fds.as_mut_ptr(), 2, 100) };
        if rc < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if fds[0].revents != 0 {
            let n = match reader.read(&mut buf) {
                Err(e) if e.raw_os_error() == Some(libc::EIO) => 0,
                result => result?,
            };
            eof = n == 0;
            count += n;
            if count > 20 * 1024 * 1024 {
                return Err(io::Error::other("PTY output exceeded 20 MiB cap"));
            }
            if n > 0 {
                unsafe { ghostty_terminal_vt_write(t.0, buf.as_ptr(), n) };
                dirty = true;
                parser.advance(&mut text, &buf[..n]);
                if !text.bytes.is_empty() {
                    packet(b'D', &text.bytes)?;
                    text.bytes.clear();
                }
            }
        }
        if fds[1].revents != 0 {
            let n = io::stdin().read(&mut buf)?;
            if n == 0 {
                return Err(io::Error::other("owner disconnected"));
            }
            control.extend_from_slice(&buf[..n]);
            while control.len() >= 4 {
                let cols = u16::from_be_bytes([control[0], control[1]]).clamp(2, 512);
                let rows = u16::from_be_bytes([control[2], control[3]]).clamp(2, 256);
                control.drain(..4);
                if (cols, rows) != (size.ws_col, size.ws_row) {
                    size.ws_col = cols;
                    size.ws_row = rows;
                    if unsafe { ghostty_terminal_resize(t.0, cols, rows, 8, 16) } != 0 {
                        return Err(io::Error::other("resize failed"));
                    }
                    unsafe {
                        libc::ioctl(master, libc::TIOCSWINSZ, &size);
                        libc::kill(-libc::getpid(), libc::SIGWINCH);
                    }
                    dirty = true;
                }
                if dirty {
                    t.send()?;
                    dirty = false;
                } else {
                    packet(b'N', &[])?;
                }
            }
        }
        if eof && let Some(status) = child.try_wait()? {
            if dirty {
                t.send()?;
            }
            if let Some(sig) = status.signal() {
                unsafe {
                    libc::signal(sig, libc::SIG_DFL);
                    libc::raise(sig);
                }
            }
            return Ok(status.code().unwrap_or(1));
        }
    }
}
fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("pi-terminal-host: {e}");
            if unsafe { libc::getpid() == libc::getsid(0) } {
                unsafe {
                    libc::kill(0, libc::SIGKILL);
                }
            }
            std::process::exit(1);
        }
    }
}
