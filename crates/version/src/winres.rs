//! A Windows program's icon and version info, embedded by its build script (feature `winres`,
//! build-dependencies only): the app and its helper programs (the command line's launcher, the
//! browser connection, the MCP server) all show MDM's icon in Explorer, the taskbar and Task
//! Manager, and the same version numbers in their Properties.

use crate::Version;

/// Embeds `icon` (a path from the calling crate's folder) and the version info, with
/// `description` as the name Task Manager and Explorer's Details give the program. Only for a
/// Windows program; a missing resource compiler warns and never breaks the build (the app's
/// window still sets its icon itself).
pub fn embed(icon: &str, description: &str) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed={icon}");
    let mut res = winresource::WindowsResource::new();
    // The four numbers Windows compares (`0.5.65535.1` for 0.6.0-pre.1, `0.6.0.0` for 0.6.0: a
    // release is never older than its pre-releases); the texts say the version itself.
    let v = Version::current();
    let [a, b, c, d] = v.win4().map(u64::from);
    let packed = (a << 48) | (b << 32) | (c << 16) | d;
    res.set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed)
        .set("FileVersion", &v.display())
        .set("ProductVersion", &v.display());
    res.set_icon(icon)
        .set("ProductName", "Mister Download Manager")
        .set("FileDescription", description)
        .set("CompanyName", "Ahmed Nefzaoui")
        .set(
            "LegalCopyright",
            "Copyright (C) 2026 Ahmed Nefzaoui. GPL-3.0-or-later.",
        );
    if let Err(e) = res.compile() {
        println!("cargo:warning=exe icon not embedded: {e}");
    }
}
