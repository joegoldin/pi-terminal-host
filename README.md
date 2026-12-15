# pi-terminal-host

One host per Pi background job. Build with `pkgs.callPackage ./pi-terminal-host { }`
and set `programs.pi.coding-agent.custom.terminalHost` to the resulting package.
The host needs libghostty-vt and its matching C headers. Nix runs the PTY tests.

Launch `pi-terminal-host PROGRAM ARG...` in a new session, with pipes for stdin,
stdout and stderr. The job gets a PTY for both outputs, `/dev/null` for input,
and no controlling terminal. Commands that require interaction are unsupported.
Closing the control pipe kills the session's process group. Send cancellation
signals to the whole group. The host returns the child's exit status.

Each four-byte request on stdin is a pair of big-endian u16s: columns, rows.
It resizes the terminal and asks for the latest screen including scrollback.
Stdout packets start with one ASCII byte and a big-endian u32 payload length:

- `D`: UTF-8 transcript fragment, including stderr, without terminal controls.
- `F`: Ghostty's styled screen. Render only text and SGR, never replay raw VT.
- `N`: no change since the last frame.

The host streams `D` even without a viewer, and sends any outstanding frame
before exit. Its own diagnostics go to stderr. Raw PTY output is limited to
20 MiB per job and frames to 16 MiB. No socket, daemon or persistent state.
