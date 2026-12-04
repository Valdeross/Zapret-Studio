use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    if let Ok(out) = Command::new("where").arg("windres.exe").output() {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(line.trim());
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }

    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        let pkg_dir = PathBuf::from(local_app_data)
            .join("Microsoft")
            .join("WinGet")
            .join("Packages");
        if let Ok(entries) = std::fs::read_dir(pkg_dir) {
            for entry in entries.flatten() {
                let candidate = entry.path().join("mingw64").join("bin").join("windres.exe");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/zapret-studio.ico");
    println!("cargo:rerun-if-changed=assets/zapret-tray.ico");

    let rc_path = PathBuf::from("assets").join("app.rc");
    let ico_main = PathBuf::from("assets").join("zapret-studio.ico");
    if !rc_path.exists() || !ico_main.exists() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let obj_path = out_dir.join("app_icon.o");

    if let Some(windres) = find_windres() {
        let status = Command::new(&windres)
            .args([
                "-I",
                "assets",
                "-i",
                rc_path.to_str().unwrap(),
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status()
            .expect("Failed to execute windres.exe");
        assert!(status.success(), "windres.exe failed to compile app.rc");
        println!("cargo:rustc-link-arg={}", obj_path.display());
    } else {
        panic!("windres.exe not found on PATH or in WinGet WinLibs directory");
    }
}
