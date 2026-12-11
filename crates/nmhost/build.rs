// MDM's icon and version info in the program (Explorer, the taskbar, Task Manager, its Properties),
// as the app's (mdm-version's winres): the app's icon, from its folder.
const ICON: &str = "../app/assets/icons/app/mdm.ico";

fn main() {
    #[cfg(windows)]
    mdm_version::winres::embed(ICON, "Mister Download Manager browser connection");
    #[cfg(not(windows))]
    let _ = ICON;
}
