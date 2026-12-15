{
  rustPlatform,
  libghostty-vt,
  lib,
}:
rustPlatform.buildRustPackage {
  pname = "pi-terminal-host";
  version = "0.1.0";
  src = lib.cleanSourceWith {
    src = ./.;
    filter =
      path: _:
      builtins.elem (baseNameOf path) [
        "src"
        "tests"
        "main.rs"
        "terminal.c"
        "host.rs"
        "Cargo.toml"
        "Cargo.lock"
        "build.rs"
      ];
  };
  cargoLock.lockFile = ./Cargo.lock;
  buildInputs = [ libghostty-vt ];
  GHOSTTY_INCLUDE = "${libghostty-vt.src}/include";
  meta.mainProgram = "pi-terminal-host";
}
