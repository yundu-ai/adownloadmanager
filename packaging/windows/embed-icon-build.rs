// Shared Windows build-script body: embeds the ADM icon into the package binary.
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
        let icon = manifest_dir
            .ancestors()
            .map(|dir| dir.join("packaging").join("icons").join("adm.ico"))
            .find(|path| path.is_file())
            .expect("packaging/icons/adm.ico not found");
        println!("cargo:rerun-if-changed={}", icon.display());

        let rc_path = out_dir.join("adm-icon.rc");
        let resource = out_dir.join("adm-icon.res");
        let icon_literal = icon.display().to_string().replace('\\', "/");
        fs::write(&rc_path, format!("IDI_ICON1 ICON \"{icon_literal}\"\n"))
            .expect("write generated icon resource script");

        let status = Command::new(find_rc().expect("Windows SDK rc.exe not found"))
            .args(["/nologo", "/fo"])
            .arg(&resource)
            .arg(&rc_path)
            .status()
            .expect("failed to launch rc.exe");
        assert!(
            status.success(),
            "rc.exe failed to compile ADM icon resource"
        );

        let package = env::var("CARGO_PKG_NAME").expect("package name");
        println!("cargo:rustc-link-arg-bin={package}={}", resource.display());
    }
}

fn find_rc() -> Option<PathBuf> {
    if let Some(rc) = env::var_os("RC") {
        let path = PathBuf::from(rc);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => return None,
    };
    let program_files = env::var_os("ProgramFiles(x86)").or_else(|| env::var_os("ProgramFiles"))?;
    let bin = PathBuf::from(program_files)
        .join("Windows Kits")
        .join("10")
        .join("bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(bin)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    versions.sort();
    versions
        .into_iter()
        .rev()
        .map(|version| version.join(arch).join("rc.exe"))
        .find(|candidate| candidate.is_file())
}
