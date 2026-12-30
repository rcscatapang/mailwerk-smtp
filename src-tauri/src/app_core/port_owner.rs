//! Finds the app that listens on a port, to name it in an error.

use tokio::task::spawn_blocking;

/// Returns `None` when the system cannot tell, such as when another user owns
/// the process.
pub async fn find(port: u16) -> Option<String> {
    spawn_blocking(move || system::owner(port))
        .await
        .ok()
        .flatten()
}

#[cfg(not(windows))]
mod system {
    use std::process::Command;

    pub fn owner(port: u16) -> Option<String> {
        // The full path, because an app opened from Finder has a short PATH.
        let output = Command::new("/usr/sbin/lsof")
            .args(["-nP", "-sTCP:LISTEN", "+c", "0", "-Fc"])
            .arg(format!("-iTCP:{port}"))
            .output()
            .ok()?;
        let fields = String::from_utf8_lossy(&output.stdout);
        let name = fields.lines().find_map(|field| field.strip_prefix('c'))?;
        Some(name.replace("\\x20", " "))
    }
}

#[cfg(windows)]
mod system {
    use std::{net::Ipv4Addr, path::Path};

    use windows::{
        core::{Owned, PWSTR},
        Win32::{
            Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR},
            NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER},
            System::Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    };

    const IPV4: u32 = 2;
    const IPV6: u32 = 23;

    /// The number of 32-bit fields in a row of each table.
    const IPV4_ROW: usize = 6;
    const IPV6_ROW: usize = 14;

    /// The longest path that Windows allows.
    const MAX_PATH: usize = 32_768;

    pub fn owner(port: u16) -> Option<String> {
        app_name(listener(port)?)
    }

    /// The process that listens on `port`, on loopback or on every address.
    fn listener(port: u16) -> Option<u32> {
        let loopback = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
        for row in listeners(IPV4).as_chunks::<IPV4_ROW>().0 {
            let [_, address, row_port, _, _, process] = *row;
            if [0, loopback].contains(&address) && host_order(row_port) == port {
                return Some(process);
            }
        }
        // An app that listens on every IPv6 address can get IPv4 too.
        for row in listeners(IPV6).as_chunks::<IPV6_ROW>().0 {
            if row[..4] == [0; 4] && host_order(row[5]) == port {
                return Some(row[13]);
            }
        }
        None
    }

    /// The table has the port in network byte order, in the first two bytes.
    fn host_order(port: u32) -> u16 {
        u16::from_be(port as u16)
    }

    /// The rows of the table of open ports, one after the other. Empty when
    /// Windows does not return it.
    fn listeners(family: u32) -> Vec<u32> {
        let row_length = if family == IPV4 { IPV4_ROW } else { IPV6_ROW };
        let mut size = 0;
        loop {
            let mut table = vec![0_u32; (size as usize).div_ceil(4)];
            // SAFETY: `table` has room for the `size` bytes that the call may
            // write.
            let result = unsafe {
                GetExtendedTcpTable(
                    Some(table.as_mut_ptr().cast()),
                    &mut size,
                    false,
                    family,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if result == ERROR_INSUFFICIENT_BUFFER.0 {
                // `size` now has the size of the table, which can still grow.
                continue;
            }
            if result != NO_ERROR.0 {
                eprintln!("could not list the open ports: error {result}");
                return Vec::new();
            }
            if table.is_empty() {
                return table;
            }
            let count = table.remove(0) as usize;
            table.truncate(count * row_length);
            return table;
        }
    }

    /// The file name of the process, without ".exe".
    fn app_name(process: u32) -> Option<String> {
        let mut path = vec![0_u16; MAX_PATH];
        let mut length = path.len() as u32;
        // SAFETY: `Owned` closes the handle, and `path` has room for `length`
        // characters.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
            let handle = Owned::new(handle);
            let text = PWSTR(path.as_mut_ptr());
            QueryFullProcessImageNameW(*handle, PROCESS_NAME_WIN32, text, &mut length).ok()?;
        }
        let path = String::from_utf16_lossy(&path[..length as usize]);
        Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned())
    }
}
