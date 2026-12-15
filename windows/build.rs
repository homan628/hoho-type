use std::{env, fs, io, path::PathBuf, process::Command};

#[path = "resources/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources/icon.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Keep generated files out of the checkout. All paths in the resource
    // file are relative to OUT_DIR, including when it contains spaces.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("hoho.ico"), icon::draw()).expect("write hoho type icon");
    fs::write(out.join("hoho.rc"), "LANGUAGE 0, 0\n1 ICON \"hoho.ico\"\n")
        .expect("write hoho type resource");

    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let (key, default, output) = if msvc {
        ("RC", "rc.exe", "hoho.res")
    } else {
        ("WINDRES", "x86_64-w64-mingw32-windres", "hoho-icon.o")
    };
    println!("cargo:rerun-if-env-changed={key}");
    let compiler = env::var_os(key);
    let run = |bin: &std::ffi::OsStr| {
        let mut cmd = Command::new(bin);
        cmd.current_dir(&out);
        if msvc {
            cmd.args(["/nologo", "/fo", output, "hoho.rc"]);
        } else {
            cmd.args(["-i", "hoho.rc", "-O", "coff", "-o", output]);
        }
        cmd.status()
    };
    let status = run(compiler.as_deref().unwrap_or(default.as_ref())).or_else(|error| {
        if !msvc && compiler.is_none() && error.kind() == io::ErrorKind::NotFound {
            run("windres".as_ref())
        } else {
            Err(error)
        }
    });
    let hint = format!(
        "Install {default} (Windows SDK for MSVC, MinGW for GNU) or set {key} to its path."
    );
    let status =
        status.unwrap_or_else(|error| panic!("Cannot compile hoho type icon: {error}. {hint}"));
    assert!(
        status.success(),
        "hoho type icon compilation failed ({status}). {hint}"
    );
    println!("cargo:rustc-link-arg-cdylib={}", out.join(output).display());
}
