use std::{
    io::{Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
};
fn host(command: &str) -> Child {
    let mut p = Command::new(env!("CARGO_BIN_EXE_pi-terminal-host"));
    unsafe {
        p.pre_exec(|| {
            if libc::setsid() < 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    p.args(["sh", "-c", command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}
fn packet(p: &mut Child) -> (u8, String) {
    let out = p.stdout.as_mut().unwrap();
    let mut hdr = [0; 5];
    out.read_exact(&mut hdr).unwrap();
    let mut data = vec![0; u32::from_be_bytes(hdr[1..].try_into().unwrap()) as usize];
    out.read_exact(&mut data).unwrap();
    (hdr[0], String::from_utf8(data).unwrap())
}
#[test]
fn headless_output_and_final_screen() {
    let mut p = host(
        r#"test -t 1 && test -t 2 && ! test -t 0 && ! read answer || exit 2
 printf 'first\n'; i=0; while [ $i -lt 50 ];do echo line; i=$((i+1)); done
 printf 'old\r\033[31mnew\033[0m\n' >&2; exit 7"#,
    );
    let mut log = String::new();
    loop {
        let (kind, data) = packet(&mut p);
        if kind == b'F' {
            assert!(data.contains("first"));
            assert!(data.contains("\x1b["));
            assert!(data.contains("new"));
            assert!(!data.contains("old"));
            break;
        }
        log.push_str(&data);
    }
    assert!(log.ends_with("old\nnew\n"));
    assert!(!log.contains('\x1b'));
    assert_eq!(p.wait().unwrap().code(), Some(7));
}
#[test]
fn live_resize_and_owner_disconnect() {
    let mut p = host("echo ready; exec sleep 30");
    assert_eq!(packet(&mut p), (b'D', "ready\n".into()));
    p.stdin
        .as_mut()
        .unwrap()
        .write_all(&[0, 80, 0, 24])
        .unwrap();
    assert_eq!(packet(&mut p), (b'F', "ready".into()));
    drop(p.stdin.take());
    assert!(!p.wait().unwrap().success());
}
