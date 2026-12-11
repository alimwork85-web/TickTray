// Embeds the icon, VERSIONINFO and the manifest (PerMonitorV2 DPI, Common Controls v6) into TickTray.exe.
// Uses rc.exe from the Windows SDK, so no build dependency is needed.
use std::{env, fs, path::PathBuf, process::Command};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="AliAlhumedi.TickTray" version="1.0.0.0"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

fn find_rc() -> PathBuf {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits)
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    versions.sort();
    versions
        .into_iter()
        .rev()
        .map(|v| v.join("x64").join("rc.exe"))
        .find(|p| p.exists())
        .expect("rc.exe not found: install the Windows 10/11 SDK")
}

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ver = env::var("CARGO_PKG_VERSION").unwrap();
    let mut parts: Vec<u16> = ver.split('.').map(|p| p.parse().unwrap()).collect();
    parts.resize(4, 0);
    let commas = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let dotted = parts.iter().map(u16::to_string).collect::<Vec<_>>().join(".");

    let manifest = out.join("TickTray.manifest");
    fs::write(&manifest, MANIFEST).unwrap();
    let icon = root.join("TickTray.ico");
    let esc = |p: &PathBuf| p.display().to_string().replace('\\', "\\\\");

    // The .rc is written as UTF-8; code_page(65001) keeps the © sign intact.
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {commas}
PRODUCTVERSION {commas}
FILEFLAGSMASK 0x3f
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Ali Alhumedi"
      VALUE "FileDescription", "TickTray - system tray countdown timer"
      VALUE "FileVersion", "{dotted}"
      VALUE "InternalName", "TickTray"
      VALUE "LegalCopyright", "© 2026 Ali Alhumedi"
      VALUE "OriginalFilename", "TickTray.exe"
      VALUE "ProductName", "TickTray"
      VALUE "ProductVersion", "{dotted}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = esc(&icon),
        manifest = esc(&manifest),
    );
    let rc_path = out.join("TickTray.rc");
    let res_path = out.join("TickTray.res");
    fs::write(&rc_path, rc).unwrap();

    let status = Command::new(find_rc())
        .args(["/nologo", "/fo"])
        .arg(&res_path)
        .arg(&rc_path)
        .status()
        .expect("failed to run rc.exe");
    assert!(status.success(), "rc.exe failed");

    println!("cargo:rustc-link-arg-bins={}", res_path.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=TickTray.ico");
}
