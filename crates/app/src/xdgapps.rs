//! The freedesktop default applications behind Linux's Show in folder (unix.rs
//! `show_in_folder`, #2673): which program the person chose to open folders with
//! (`inode/directory` in the `mimeapps.list` files, read in the order of the MIME Applications
//! Associations specification), the program a `.desktop` file runs, and which program answers a
//! D-Bus name when it isn't running yet (its `dbus-1/services` file). Plain file reading:
//! portable, so its tests run on every system against made-up folders.

use std::path::{Path, PathBuf};

use crate::xdgicons::ini_value;

/// The `mimeapps.list` files to read, most important first, as the specification orders them:
/// for each folder (`$XDG_CONFIG_HOME`, each of `$XDG_CONFIG_DIRS`, then each data folder's
/// `applications`), the current desktops' own `<desktop>-mimeapps.list` (`XDG_CURRENT_DESKTOP`,
/// lower case, in its order) before the shared `mimeapps.list`.
pub fn mimeapps_lists(
    config_home: Option<&Path>,
    config_dirs: &[PathBuf],
    data: &[PathBuf],
    desktops: &str,
) -> Vec<PathBuf> {
    let desktops: Vec<String> = desktops
        .split(':')
        .map(|d| d.trim().to_lowercase())
        .filter(|d| !d.is_empty())
        .collect();
    let folders = config_home
        .map(Path::to_path_buf)
        .into_iter()
        .chain(config_dirs.iter().cloned())
        .chain(data.iter().map(|d| d.join("applications")));
    let mut lists = Vec::new();
    for folder in folders {
        for d in &desktops {
            lists.push(folder.join(format!("{d}-mimeapps.list")));
        }
        lists.push(folder.join("mimeapps.list"));
    }
    lists
}

/// `$XDG_CONFIG_DIRS` (else `/etc/xdg`), its absolute folders only.
pub fn config_dirs(value: Option<&str>) -> Vec<PathBuf> {
    let dirs: Vec<PathBuf> = value
        .unwrap_or("")
        .split(':')
        .filter(|d| d.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        vec![PathBuf::from("/etc/xdg")]
    } else {
        dirs
    }
}

/// The `.desktop` files a `mimeapps.list` names as `mime`'s default (`[Default Applications]`),
/// in its order.
pub fn defaults_in(text: &str, mime: &str) -> Vec<String> {
    ini_value(text, "Default Applications", mime)
        .map(|v| {
            v.split(';')
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The default application for `mime`: the first `.desktop` file named in a `[Default
/// Applications]` group, list by list (`texts`, most important first), that `installed` says is
/// there (the specification skips one that isn't). None when no list chooses one.
pub fn default_for(
    texts: impl IntoIterator<Item = String>,
    mime: &str,
    installed: impl Fn(&str) -> bool,
) -> Option<String> {
    texts
        .into_iter()
        .flat_map(|t| defaults_in(&t, mime))
        .find(|d| installed(d))
}

/// The file of the desktop file id `id` under the data folders' `applications`: as named, or
/// with the dashes of its id standing for subfolders (`kde4-dolphin.desktop` is
/// `kde4/dolphin.desktop`), the first data folder that has it.
pub fn desktop_file(data: &[PathBuf], id: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = id.split('-').collect();
    data.iter()
        .map(|d| d.join("applications"))
        .find_map(|apps| {
            // Every way of reading the dashes, the plain name first.
            (0..parts.len()).find_map(|folders| {
                let mut p = apps.clone();
                for f in &parts[..folders] {
                    p.push(f);
                }
                p.push(parts[folders..].join("-"));
                p.is_file().then_some(p)
            })
        })
}

/// A `.desktop` file that is there to be used: one that isn't `Hidden=true` (a deleted entry).
pub fn usable_entry(text: &str) -> bool {
    ini_value(text, "Desktop Entry", "Hidden").as_deref() != Some("true")
}

/// The `Exec=` line of the D-Bus service file that starts the program owning `name` when it
/// isn't running (D-Bus activation): the first `dbus-1/services/*.service` file, data folder by
/// data folder, whose `[D-BUS Service]` `Name=` is `name`.
pub fn service_exec(data: &[PathBuf], name: &str) -> Option<String> {
    data.iter()
        .map(|d| d.join("dbus-1").join("services"))
        .find_map(|dir| {
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .ok()?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|e| e == "service"))
                .collect();
            // The folder's order is the file system's: the same answer every time.
            files.sort();
            files.into_iter().find_map(|f| {
                let text = std::fs::read_to_string(f).ok()?;
                (ini_value(&text, "D-BUS Service", "Name").as_deref() == Some(name))
                    .then(|| ini_value(&text, "D-BUS Service", "Exec"))
                    .flatten()
            })
        })
}

/// What a command line runs, to compare two of them: its program's file name in lower case
/// (`/usr/bin/Thunar --daemon` → `thunar`; `thunar` is a link to `Thunar`). A Flatpak's
/// launcher stands for the program it runs in its sandbox: `--command=`'s, else the last part
/// of its application id (`flatpak run org.gnome.Nautilus` → `nautilus`). None for an empty
/// line.
pub fn program_key(exec: &str) -> Option<String> {
    let words = crate::defaultbrowser::shell_words(exec);
    let program = crate::defaultbrowser::exec_program(exec)?;
    let base = |p: &str| {
        Path::new(p)
            .file_name()
            .map(|b| b.to_string_lossy().to_lowercase())
    };
    if base(&program).as_deref() != Some("flatpak") {
        return base(&program);
    }
    if let Some(c) = words.iter().find_map(|w| w.strip_prefix("--command=")) {
        return base(c);
    }
    // The application id: the first word after `run` that isn't an option or a field code.
    let id = words
        .iter()
        .skip_while(|w| *w != "run")
        .skip(1)
        .find(|w| !w.starts_with('-') && !w.starts_with('@') && !w.starts_with('%'))?;
    id.rsplit('.').next().map(str::to_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mdm-xdgapps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// The specification's order: the person's own config folder, the system's, then the data
    /// folders; in each the desktop's own list before the shared one.
    #[test]
    fn the_lists_come_in_the_specifications_order() {
        let lists = mimeapps_lists(
            Some(Path::new("/h/.config")),
            &config_dirs(None),
            &[
                PathBuf::from("/h/.local/share"),
                PathBuf::from("/usr/share"),
            ],
            "ubuntu:GNOME",
        );
        let want = [
            "/h/.config/ubuntu-mimeapps.list",
            "/h/.config/gnome-mimeapps.list",
            "/h/.config/mimeapps.list",
            "/etc/xdg/ubuntu-mimeapps.list",
            "/etc/xdg/gnome-mimeapps.list",
            "/etc/xdg/mimeapps.list",
            "/h/.local/share/applications/ubuntu-mimeapps.list",
            "/h/.local/share/applications/gnome-mimeapps.list",
            "/h/.local/share/applications/mimeapps.list",
            "/usr/share/applications/ubuntu-mimeapps.list",
            "/usr/share/applications/gnome-mimeapps.list",
            "/usr/share/applications/mimeapps.list",
        ]
        .map(PathBuf::from);
        assert_eq!(lists, want);
        // No desktop named: only the shared lists; XDG_CONFIG_DIRS's own folders, relative ones
        // left out.
        let lists = mimeapps_lists(None, &config_dirs(Some("/a:rel:/b")), &[], "");
        assert_eq!(
            lists,
            ["/a/mimeapps.list", "/b/mimeapps.list"].map(PathBuf::from)
        );
    }

    /// The first list that names an installed default wins; a default that isn't installed is
    /// skipped, as are other groups and types.
    #[test]
    fn the_default_is_the_first_installed_one_named() {
        let mine = "[Added Associations]\ninode/directory=nemo.desktop;\n\
                    [Default Applications]\ntext/plain=gedit.desktop\n\
                    inode/directory=gone.desktop;org.kde.dolphin.desktop;\n";
        let kde = "[Default Applications]\ninode/directory=org.kde.dolphin.desktop\n";
        let gnome = "[Default Applications]\ninode/directory=org.gnome.Nautilus.desktop\n";
        let installed = |d: &str| d != "gone.desktop";
        let pick = |texts: &[&str]| {
            default_for(
                texts.iter().map(|t| t.to_string()),
                "inode/directory",
                installed,
            )
        };
        assert_eq!(
            pick(&[mine, gnome]).as_deref(),
            Some("org.kde.dolphin.desktop")
        );
        assert_eq!(
            pick(&[gnome, kde]).as_deref(),
            Some("org.gnome.Nautilus.desktop")
        );
        // Only an added association, no default: nothing chosen.
        let added = "[Added Associations]\ninode/directory=nemo.desktop;\n";
        assert_eq!(pick(&[added]), None);
        assert_eq!(
            pick(&["[Default Applications]\ninode/directory=gone.desktop\n"]),
            None
        );
        assert_eq!(
            defaults_in(
                " [Default Applications] \n inode/directory = a.desktop ; b.desktop;\n",
                "inode/directory"
            ),
            ["a.desktop", "b.desktop"]
        );
    }

    /// Real files: the person's list first, a desktop's own list before the shared one, and the
    /// ids looked up under `applications` (a dash may stand for a subfolder).
    #[test]
    fn the_default_from_lists_on_disk() {
        let root = scratch("lists");
        let (home, share) = (root.join("home"), root.join("usr-share"));
        let data = [home.join(".local/share"), share.clone()];
        write(
            &share,
            "applications/org.kde.dolphin.desktop",
            "[Desktop Entry]\nExec=dolphin %u\n",
        );
        write(
            &share,
            "applications/kde4/kate.desktop",
            "[Desktop Entry]\nExec=kate\n",
        );
        write(
            &share,
            "applications/nemo.desktop",
            "[Desktop Entry]\nExec=nemo %U\n",
        );
        write(
            &home,
            ".local/share/applications/nemo.desktop",
            "[Desktop Entry]\nHidden=true\n",
        );
        write(
            &share,
            "applications/kde-mimeapps.list",
            "[Default Applications]\ninode/directory=org.kde.dolphin.desktop\n",
        );
        write(
            &home,
            ".config/mimeapps.list",
            "[Default Applications]\ninode/directory=nemo.desktop;kde4-kate.desktop\n",
        );
        let lists = mimeapps_lists(Some(&home.join(".config")), &[], &data, "KDE");
        let texts = lists.iter().filter_map(|l| std::fs::read_to_string(l).ok());
        let installed = |d: &str| {
            desktop_file(&data, d)
                .and_then(|f| std::fs::read_to_string(f).ok())
                .is_some_and(|t| usable_entry(&t))
        };
        // Nemo is hidden by the person's own entry: the next one in their list.
        assert_eq!(
            default_for(texts, "inode/directory", installed).as_deref(),
            Some("kde4-kate.desktop")
        );
        assert_eq!(
            desktop_file(&data, "kde4-kate.desktop"),
            Some(share.join("applications/kde4/kate.desktop"))
        );
        // Without the person's list: KDE's own.
        let _ = std::fs::remove_file(home.join(".config/mimeapps.list"));
        let texts = lists.iter().filter_map(|l| std::fs::read_to_string(l).ok());
        assert_eq!(
            default_for(texts, "inode/directory", installed).as_deref(),
            Some("org.kde.dolphin.desktop")
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The service file naming the D-Bus name, wherever it is among the data folders.
    #[test]
    fn the_program_a_dbus_name_starts() {
        let root = scratch("services");
        let data = [root.join("a"), root.join("b")];
        write(
            &data[0],
            "dbus-1/services/org.gnome.Other.service",
            "[D-BUS Service]\nName=org.gnome.Other\nExec=/usr/bin/other\n",
        );
        write(
            &data[1],
            "dbus-1/services/org.kde.dolphin.FileManager1.service",
            "[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=/usr/bin/dolphin --daemon\n",
        );
        assert_eq!(
            service_exec(&data, "org.freedesktop.FileManager1").as_deref(),
            Some("/usr/bin/dolphin --daemon")
        );
        assert_eq!(service_exec(&data, "org.example.None"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn programs_compare_by_name() {
        assert_eq!(
            program_key("/usr/bin/Thunar --daemon").as_deref(),
            Some("thunar")
        );
        assert_eq!(program_key("thunar %F").as_deref(), Some("thunar"));
        assert_eq!(
            program_key("/usr/bin/nautilus --gapplication-service").as_deref(),
            Some("nautilus")
        );
        assert_eq!(
            program_key("env GDK_BACKEND=x11 nemo %U").as_deref(),
            Some("nemo")
        );
        assert_eq!(
            program_key("/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=nautilus org.gnome.Nautilus @@u %U @@")
                .as_deref(),
            Some("nautilus")
        );
        assert_eq!(
            program_key("flatpak run org.kde.dolphin %u").as_deref(),
            Some("dolphin")
        );
        assert_eq!(program_key(""), None);
    }
}
