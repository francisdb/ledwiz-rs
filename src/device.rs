//! Finding boards, and opening them.

use std::ffi::CStr;
use std::io;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::{Error, LedWiz, Packet, Result, Transport};

/// An LED-Wiz that is plugged in, or a board that takes the same commands.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Device {
    /// Its unit number, from 1 to 15.
    pub unit: u8,
    /// What it calls itself.
    pub name: String,
    /// Who made it, as it says itself.
    pub maker: String,
    /// The USB vendor ID.
    pub vendor_id: u16,
    /// The USB product ID.
    pub product_id: u16,
    /// Where the system has it, such as `/dev/hidraw0`.
    pub path: String,
}

impl Device {
    fn from_hid(info: &DeviceInfo) -> Option<Self> {
        let name = info.product_string().unwrap_or_default().trim();
        let maker = info.manufacturer_string().unwrap_or_default().trim();
        let device = Self {
            unit: unit(info.vendor_id(), info.product_id(), maker)?,
            name: if name.is_empty() { "LED-Wiz" } else { name }.into(),
            maker: maker.to_owned(),
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            path: info.path().to_str().ok()?.to_owned(),
        };
        // Its keyboard is a device too, but takes no LED-Wiz commands.
        let takes_commands = info.usage_page() == 1 && matches!(info.usage(), 0 | 4);
        (!device.is_pinscape() || takes_commands).then_some(device)
    }

    /// Whether it is a Pinscape controller that presents itself as an
    /// LED-Wiz.
    pub fn is_pinscape(&self) -> bool {
        self.name.to_lowercase().contains("pinscape")
    }

    /// Opens the board and switches everything off, unless another program
    /// uses it: two programs that switch the same outputs undo each
    /// other's work.
    pub fn open(&self) -> Result<LedWiz> {
        let users = self.users();
        if !users.is_empty() {
            return Err(Error::InUse(users));
        }
        LedWiz::open_path(&self.path)
    }

    /// The other programs that have the board open, by name and process
    /// ID. Only Linux can tell, and only about programs of the same user;
    /// elsewhere this is empty.
    pub fn users(&self) -> Vec<String> {
        holders(&self.path)
    }
}

impl std::fmt::Display for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, unit {}", self.name, self.unit)
    }
}

/// The unit number, going by what USB says about a device.
fn unit(vendor: u16, product: u16, maker: &str) -> Option<u8> {
    let is_maker = match vendor {
        0xFAFA => true,
        0x20A0 => maker.to_lowercase().contains("zebsboards"),
        _ => false,
    };
    (is_maker && (0xF0..=0xFE).contains(&product))
        .then(|| u8::try_from(product - 0xEF).ok())
        .flatten()
}

fn hid() -> Result<HidApi> {
    HidApi::new().map_err(|e| Error::Hid(e.to_string()))
}

/// Every board that takes the commands of an LED-Wiz, by unit number.
///
/// That includes a Pinscape controller that presents itself as one: leave
/// it out with [`Device::is_pinscape`] where only an LED-Wiz will do. Sends
/// nothing to any device.
pub fn find() -> Result<Vec<Device>> {
    let mut found: Vec<Device> = hid()?.device_list().filter_map(Device::from_hid).collect();
    found.sort_by(|a, b| (a.unit, &a.path).cmp(&(b.unit, &b.path)));
    found.dedup_by(|a, b| a.path == b.path);
    Ok(found)
}

/// The USB connection to a board.
pub struct Usb(HidDevice);

impl LedWiz {
    /// Opens the board at a [path](Device::path) and switches everything
    /// off, also when another program uses it. Refuses what
    /// [`find`] would not list.
    pub fn open_path(path: &str) -> Result<Self> {
        let hid = hid()?;
        let name: &CStr = hid
            .device_list()
            .find(|info| Device::from_hid(info).is_some_and(|d| d.path == path))
            .map(DeviceInfo::path)
            .ok_or_else(|| Error::NotLedWiz(path.to_owned()))?;
        let device = hid.open_path(name).map_err(|e| Error::Open {
            path: path.to_owned(),
            reason: e.to_string(),
        })?;
        Self::new(Usb(device))
    }
}

impl Transport for Usb {
    fn write(&mut self, packet: &Packet) -> io::Result<()> {
        // The leading zero stands for "no report ID".
        let mut out = vec![0];
        out.extend(packet);
        match self.0.write(&out) {
            Ok(n) if n == out.len() => Ok(()),
            Ok(n) => Err(io::Error::other(format!(
                "only {n} of {} bytes were sent",
                out.len()
            ))),
            Err(e) => Err(io::Error::other(e.to_string())),
        }
    }
}

#[cfg(target_os = "linux")]
fn holders(path: &str) -> Vec<String> {
    let me = std::process::id().to_string();
    let entries = |dir: std::path::PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries("/proc".into())
        .filter(|p| {
            let pid = p.file_name().to_string_lossy().into_owned();
            pid != me && pid.bytes().all(|b| b.is_ascii_digit())
        })
        .filter(|p| {
            entries(p.path().join("fd"))
                .any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to.as_os_str() == path))
        })
        .map(|p| {
            let name = std::fs::read_to_string(p.path().join("comm")).unwrap_or_default();
            format!("{} ({})", name.trim(), p.file_name().to_string_lossy())
        })
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn holders(_: &str) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ids_give_the_unit() {
        assert_eq!(unit(0xFAFA, 0xF0, "GGG"), Some(1));
        assert_eq!(unit(0xFAFA, 0xF7, "mjrnet"), Some(8));
        assert_eq!(unit(0x20A0, 0xF1, "ZebsBoards"), Some(2));
        assert_eq!(unit(0x20A0, 0xF1, "Other"), None);
        assert_eq!(unit(0xFAFA, 0xFF, "GGG"), None);
    }

    #[test]
    fn a_pinscape_is_told_apart() {
        let device = |name: &str| Device {
            unit: 1,
            name: name.into(),
            maker: String::new(),
            vendor_id: 0xFAFA,
            product_id: 0xF0,
            path: String::new(),
        };
        assert!(device("Pinscape Controller").is_pinscape());
        assert!(!device("LED-Wiz").is_pinscape());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_program_with_the_file_open_is_found() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let path = file.path().to_str().unwrap().to_owned();
        assert!(holders(&path).is_empty());
        let open = std::fs::File::open(&path).unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .stdin(open)
            .spawn()
            .unwrap();
        let found = holders(&path);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(found, [format!("sleep ({})", child.id())]);
    }
}
