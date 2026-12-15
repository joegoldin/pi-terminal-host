# pi-terminal-host

I wrote `pi-terminal-host` to watch builds in [Pi](https://github.com/earendil-works/pi) while the agent works on something else. Some programs stop showing progress when they write to a pipe. Others redraw the same line hundreds of times. I want to see the progress bar move, and I want Pi to have a plain log it can search when the build fails.

Each background job gets a headless terminal. [Ghostty’s terminal library](https://github.com/ghostty-org/ghostty) keeps track of what’s on screen even when the viewer is closed. The `pi-terminal` extension in [pi-nix](https://github.com/joegoldin/pi-nix) asks for that screen when you open the job. You don’t need to run Ghostty as your terminal emulator.

## Watch a job in Pi

Add this repo to your flake inputs as source:

```nix
inputs.pi-terminal-host = {
  url = "github:joegoldin/pi-terminal-host";
  flake = false;
};
```

If your Home Manager configuration already imports the `pi-nix` coding agent module, enable the viewer in your profile:

```nix
{ inputs, pkgs, ... }:
{
  programs.pi.coding-agent.custom = {
    enable = true;
    terminalHost = pkgs.callPackage inputs.pi-terminal-host { };
  };
}
```

Rebuild your profile and start a new Pi session. Ask Pi to run a build in the background, then open `/jobs` and select it. Scroll up to pause the view. Press End to catch up or Esc to close the viewer. You can reopen the final screen until the session ends.

The job writes stdout and stderr to the same pseudoterminal (PTY). Its stdin reads from `/dev/null`, so you can’t answer prompts in the viewer. Use the command’s noninteractive mode. For an SSH command, the remote program only sees a terminal if SSH allocates one there too.

## Build and test the host

From the repository root, with a version of `<nixpkgs>` that includes `libghostty-vt`, run:

```fish
nix-build --no-out-link -E 'let pkgs = import <nixpkgs> {}; in pkgs.callPackage ./. {}'
```

[`default.nix`](default.nix) builds the Rust executable against `libghostty-vt` and its matching headers. The [PTY tests](tests/host.rs) check what the child sees, how a redraw differs from the transcript, and what happens when Pi closes the control pipe.

## How Pi reads the terminal

Pi starts [the host](src/main.rs) as `pi-terminal-host PROGRAM ARG...` in a new OS session, with pipes for stdin, stdout and stderr. The host uses stdin for control requests and stderr for its own diagnostics. It never forwards keystrokes to the job.

A request is four bytes: columns and rows as two big-endian unsigned 16-bit integers. Each request sets the terminal size and asks for the latest screen. Each stdout packet starts with a one-byte tag and a big-endian unsigned 32-bit payload length in bytes.

| Tag | Payload |
| --- | --- |
| `D` | A fragment of the UTF-8 transcript. Pi keeps this in `.pi/tasks/`, including text a progress bar overwrote. |
| `F` | The [formatted screen](src/terminal.c) and scrollback. Render only text and SGR styling. Don’t replay raw terminal controls. |
| `N` | Empty. The screen hasn’t changed since the last frame. |

Keep reading stdout even with the viewer closed. The host streams `D` packets throughout the job and sends a final `F` if the screen changed. It limits raw PTY output to 20 MiB per job and a single frame to 16 MiB.

To cancel a job, signal the whole process group. Closing the control pipe kills that group. On normal exit the host returns the child’s exit code.
