use std::collections::HashMap;

use crate::ConnectionEntry;

/// Lists active TCP and UDP IPv4 endpoints mapped to their owning process names.
pub fn list_connections(process_names: &HashMap<u32, String>) -> Vec<ConnectionEntry> {
    #[cfg(windows)]
    {
        let mut entries = Vec::new();
        entries.extend(query_tcp_v4(process_names));
        entries.extend(query_udp_v4(process_names));
        entries.sort_by(|a, b| {
            a.protocol
                .label()
                .cmp(b.protocol.label())
                .then_with(|| a.local_port.cmp(&b.local_port))
                .then_with(|| a.pid.cmp(&b.pid))
        });
        entries
    }

    #[cfg(not(windows))]
    {
        let _ = process_names;
        Vec::new()
    }
}

#[cfg(windows)]
fn query_tcp_v4(process_names: &HashMap<u32, String>) -> Vec<ConnectionEntry> {
    use std::ffi::c_void;
    use std::net::Ipv4Addr;
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut size: u32 = 0;
    let mut buffer: Vec<u8>;

    unsafe {
        let first = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if first != ERROR_INSUFFICIENT_BUFFER.0 && first != 0 {
            return Vec::new();
        }
        if size == 0 {
            return Vec::new();
        }
        buffer = vec![0u8; size as usize];
        let status = GetExtendedTcpTable(
            Some(buffer.as_mut_ptr() as *mut c_void),
            &mut size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if status != 0 {
            return Vec::new();
        }

        let table = &*(buffer.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
        let count = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), count);

        rows.iter()
            .map(|row| {
                let local_ip = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
                let remote_ip = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
                let local_port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                let remote_port = u16::from_be((row.dwRemotePort & 0xFFFF) as u16);
                let pid = row.dwOwningPid;
                let process_name = process_names
                    .get(&pid)
                    .cloned()
                    .unwrap_or_else(|| format!("PID {pid}"));

                ConnectionEntry {
                    protocol: crate::ConnectionProto::Tcp,
                    local_addr: local_ip.to_string(),
                    local_port,
                    remote_addr: remote_ip.to_string(),
                    remote_port,
                    state: tcp_state_label(row.dwState).to_string(),
                    pid,
                    process_name,
                }
            })
            .collect()
    }
}

#[cfg(windows)]
fn query_udp_v4(process_names: &HashMap<u32, String>) -> Vec<ConnectionEntry> {
    use std::ffi::c_void;
    use std::net::Ipv4Addr;
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedUdpTable, MIB_UDPTABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
    };
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut size: u32 = 0;
    let mut buffer: Vec<u8>;

    unsafe {
        let first = GetExtendedUdpTable(
            None,
            &mut size,
            false,
            AF_INET.0 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if first != ERROR_INSUFFICIENT_BUFFER.0 && first != 0 {
            return Vec::new();
        }
        if size == 0 {
            return Vec::new();
        }
        buffer = vec![0u8; size as usize];
        let status = GetExtendedUdpTable(
            Some(buffer.as_mut_ptr() as *mut c_void),
            &mut size,
            false,
            AF_INET.0 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if status != 0 {
            return Vec::new();
        }

        let table = &*(buffer.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
        let count = table.dwNumEntries as usize;
        let rows = std::slice::from_raw_parts(table.table.as_ptr(), count);

        rows.iter()
            .map(|row| {
                let local_ip = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
                let local_port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
                let pid = row.dwOwningPid;
                let process_name = process_names
                    .get(&pid)
                    .cloned()
                    .unwrap_or_else(|| format!("PID {pid}"));

                ConnectionEntry {
                    protocol: crate::ConnectionProto::Udp,
                    local_addr: local_ip.to_string(),
                    local_port,
                    remote_addr: "*".to_string(),
                    remote_port: 0,
                    state: "UDP".to_string(),
                    pid,
                    process_name,
                }
            })
            .collect()
    }
}

#[cfg(windows)]
fn tcp_state_label(state: u32) -> &'static str {
    match state {
        1 => "CLOSED",
        2 => "LISTEN",
        3 => "SYN_SENT",
        4 => "SYN_RCVD",
        5 => "ESTABLISHED",
        6 => "FIN_WAIT1",
        7 => "FIN_WAIT2",
        8 => "CLOSE_WAIT",
        9 => "CLOSING",
        10 => "LAST_ACK",
        11 => "TIME_WAIT",
        12 => "DELETE_TCB",
        _ => "UNKNOWN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_connections_runs_without_panicking() {
        let map = HashMap::new();
        let connections = list_connections(&map);
        // Any active Windows system normally has at least one listening socket.
        #[cfg(windows)]
        assert!(!connections.is_empty());
        #[cfg(not(windows))]
        let _ = connections;
    }
}
