//! What "About Nail" says of the machine and the parts the core is made of
//! (R9, ADR 0259): the operating system's name and version, and the
//! versions of the core's own interfaces.
//!
//! The operating system is read once per process from the system itself
//! (the Windows registry, `/etc/os-release`, macOS's `SystemVersion.plist`),
//! never from the network. Each reader is split into a pure function that
//! composes the text from the values, so the composition is tested on every
//! system.

use std::sync::OnceLock;

use nail_api::about::AboutComponent;

/// The first build number of Windows 11 (its registry still says
/// "Windows 10" in `ProductName`).
#[cfg(any(windows, test))]
const WINDOWS_11_BUILD: u32 = 22_000;

/// The component name of the Client API's protocol version.
pub(crate) const CLIENT_API_COMPONENT: &str = "Nail Client API";
/// The component name of the database schema's version.
pub(crate) const DATABASE_COMPONENT: &str = "Nail database";

/// The operating system the core runs on, e.g. `Windows 11 Pro 25H2
/// (10.0.26100.4652)`; `None` when the system does not say.
pub(crate) fn os_description() -> Option<String> {
    static OS: OnceLock<Option<String>> = OnceLock::new();
    OS.get_or_init(read_os).clone()
}

/// The core's own components: the Client API's protocol and the database
/// schema it writes.
pub(crate) fn components() -> Vec<AboutComponent> {
    vec![
        AboutComponent {
            name: CLIENT_API_COMPONENT.to_owned(),
            version: nail_api::PROTOCOL_VERSION.to_string(),
        },
        AboutComponent {
            name: DATABASE_COMPONENT.to_owned(),
            version: nail_store::SCHEMA_VERSION.to_string(),
        },
    ]
}

#[cfg(windows)]
fn read_os() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .ok()?;
    let text = |name: &str| key.get_string(name).ok();
    windows_name(&WindowsVersion {
        product: text("ProductName"),
        display_version: text("DisplayVersion"),
        major: key.get_u32("CurrentMajorVersionNumber").ok(),
        minor: key.get_u32("CurrentMinorVersionNumber").ok(),
        build: text("CurrentBuildNumber").and_then(|b| b.trim().parse().ok()),
        revision: key.get_u32("UBR").ok(),
    })
}

#[cfg(target_os = "linux")]
fn read_os() -> Option<String> {
    let text = std::fs::read_to_string("/etc/os-release")
        .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
        .ok();
    text.as_deref()
        .and_then(os_release_name)
        .or_else(|| Some("Linux".to_owned()))
}

#[cfg(target_os = "macos")]
fn read_os() -> Option<String> {
    let plist = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok();
    Some(macos_name(plist.as_deref()))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn read_os() -> Option<String> {
    Some(std::env::consts::OS.to_owned())
}

/// The values of `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
#[derive(Debug, Default)]
#[cfg(any(windows, test))]
struct WindowsVersion {
    product: Option<String>,
    display_version: Option<String>,
    major: Option<u32>,
    minor: Option<u32>,
    build: Option<u32>,
    revision: Option<u32>,
}

/// `Windows 11 Pro 25H2 (10.0.26100.4652)` from the registry's values.
#[cfg(any(windows, test))]
fn windows_name(v: &WindowsVersion) -> Option<String> {
    let product = v
        .product
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())?;
    // Windows 11 kept "Windows 10" in ProductName.
    let product = match v.build {
        Some(build) if build >= WINDOWS_11_BUILD => product.replacen("Windows 10", "Windows 11", 1),
        _ => product.to_owned(),
    };
    let mut out = product;
    if let Some(display) = v
        .display_version
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        out.push(' ');
        out.push_str(display);
    }
    if let Some(build) = v.build {
        let (major, minor) = (v.major.unwrap_or(10), v.minor.unwrap_or(0));
        let number = match v.revision {
            Some(revision) => format!("{major}.{minor}.{build}.{revision}"),
            None => format!("{major}.{minor}.{build}"),
        };
        out.push_str(" (");
        out.push_str(&number);
        out.push(')');
    }
    Some(out)
}

/// `PRETTY_NAME` of an `os-release` file (else `NAME` and `VERSION_ID`).
#[cfg(any(target_os = "linux", test))]
fn os_release_name(text: &str) -> Option<String> {
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']).to_owned())
        })
    };
    if let Some(pretty) = value("PRETTY_NAME").filter(|p| !p.is_empty()) {
        return Some(pretty);
    }
    let name = value("NAME").filter(|n| !n.is_empty())?;
    Some(match value("VERSION_ID").filter(|v| !v.is_empty()) {
        Some(version) => format!("{name} {version}"),
        None => name,
    })
}

/// `macOS 15.1` from `SystemVersion.plist` (`macOS` alone without it).
#[cfg(any(target_os = "macos", test))]
fn macos_name(plist: Option<&str>) -> String {
    let version = plist.and_then(|text| {
        let rest = &text[text.find("<key>ProductVersion</key>")?..];
        let start = rest.find("<string>")? + "<string>".len();
        let end = rest[start..].find("</string>")?;
        Some(rest[start..start + end].trim().to_owned())
    });
    match version.filter(|v| !v.is_empty()) {
        Some(version) => format!("macOS {version}"),
        None => "macOS".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(product: &str, display: Option<&str>, build: Option<u32>) -> WindowsVersion {
        WindowsVersion {
            product: Some(product.to_owned()),
            display_version: display.map(str::to_owned),
            major: Some(10),
            minor: Some(0),
            build,
            revision: Some(4652),
        }
    }

    #[test]
    fn windows_11_is_named_by_its_build() {
        assert_eq!(
            windows_name(&windows("Windows 10 Pro", Some("25H2"), Some(26_100))).as_deref(),
            Some("Windows 11 Pro 25H2 (10.0.26100.4652)")
        );
        assert_eq!(
            windows_name(&windows("Windows 10 Home", Some("22H2"), Some(19_045))).as_deref(),
            Some("Windows 10 Home 22H2 (10.0.19045.4652)")
        );
        // Older versions without DisplayVersion or UBR.
        let old = WindowsVersion {
            product: Some("Windows Server 2016 Standard".to_owned()),
            build: Some(14_393),
            ..WindowsVersion::default()
        };
        assert_eq!(
            windows_name(&old).as_deref(),
            Some("Windows Server 2016 Standard (10.0.14393)")
        );
        assert_eq!(windows_name(&WindowsVersion::default()), None);
        assert_eq!(
            windows_name(&windows("Windows 10 Pro", Some(" "), None)).as_deref(),
            Some("Windows 10 Pro")
        );
    }

    #[test]
    fn os_release_prefers_the_pretty_name() {
        let text = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n";
        assert_eq!(os_release_name(text).as_deref(), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(
            os_release_name("NAME=Fedora Linux\nVERSION_ID=41\n").as_deref(),
            Some("Fedora Linux 41")
        );
        assert_eq!(
            os_release_name("NAME='Arch Linux'\n").as_deref(),
            Some("Arch Linux")
        );
        assert_eq!(os_release_name("ID=x\n"), None);
    }

    #[test]
    fn macos_reads_the_product_version() {
        let plist = "<dict><key>ProductName</key><string>macOS</string>\
                     <key>ProductVersion</key><string>15.1</string></dict>";
        assert_eq!(macos_name(Some(plist)), "macOS 15.1");
        assert_eq!(macos_name(Some("<dict></dict>")), "macOS");
        assert_eq!(macos_name(None), "macOS");
    }

    #[test]
    fn the_components_name_the_api_and_the_schema() {
        let components = components();
        let names: Vec<_> = components.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, [CLIENT_API_COMPONENT, DATABASE_COMPONENT]);
        assert_eq!(
            components[1].version,
            nail_store::SCHEMA_VERSION.to_string()
        );
    }

    #[test]
    fn this_system_has_a_name() {
        let name = os_description().expect("every supported system names itself");
        assert_ne!(name.trim(), "");
    }
}
