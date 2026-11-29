use std::path::PathBuf;
use std::process::Command;

fn find_in_path(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("assets");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out_dir.join("app_manifest.o");

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("OHMYLS_MINGW_BIN") {
        candidates.push(PathBuf::from(dir).join("windres.exe"));
    }
    if let Some(found) = find_in_path("windres.exe") {
        candidates.push(found);
    }
    if let Some(found) = find_in_path("windres") {
        candidates.push(found);
    }
    candidates.push(PathBuf::from(r"D:\environment\w64devkit\bin\windres.exe"));

    let windres = candidates.into_iter().find(|p| p.is_file());

    match windres {
        Some(exe) => {
            let status = Command::new(&exe)
                .arg("-I")
                .arg(&assets)
                .arg("-i")
                .arg(assets.join("app.rc"))
                .arg("-o")
                .arg(&obj)
                .arg("-O")
                .arg("coff")
                .status();
            match status {
                Ok(s) if s.success() => {
                    println!("cargo:rustc-link-arg={}", obj.display());
                }
                _ => {
                    println!(
                        "cargo:warning=windres 运行失败（{}），exe 将不带 DPI 清单，界面可能发虚",
                        exe.display()
                    );
                }
            }
        }
        None => {
            println!(
                "cargo:warning=找不到 windres，exe 将不带 DPI 清单。安装 MinGW-w64，或设置 OHMYLS_MINGW_BIN 指向含 windres.exe 的目录。"
            );
        }
    }

    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/OhMyLockScreen.manifest");
}
