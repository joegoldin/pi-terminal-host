fn main() {
    println!("cargo:rerun-if-changed=src/terminal.c");
    println!("cargo:rerun-if-env-changed=GHOSTTY_INCLUDE");
    let mut cc = cc::Build::new();
    if let Some(path) = std::env::var_os("GHOSTTY_INCLUDE") {
        cc.include(path);
    }
    cc.file("src/terminal.c").compile("terminal");
    println!("cargo:rustc-link-lib=ghostty-vt");
}
