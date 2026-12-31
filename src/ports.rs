//! Listening TCP/UDP ports and running process enumeration + termination helpers
//! using direct Win32 FFI (`iphlpapi.dll`, `kernel32.dll`, `psapi.dll`) with zero extra crates.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, MAX_PATH};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const AF_INET: u32 = 2;
const TCP_TABLE_OWNER_PID_LISTENER: u32 = 3;
const UDP_TABLE_OWNER_PID: u32 = 1;
const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const INVALID_HANDLE_VALUE: isize = -1;

#[repr(C)]
#[derive(Clone, Copy)]
struct MibTcpRowOwnerPid {
    state: u32,
    local_addr: u32,
    local_port: u32,
    remote_addr: u32,
    remote_port: u32,
    owning_pid: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MibUdpRowOwnerPid {
    local_addr: u32,
    local_port: u32,
    owning_pid: u32,
}

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    th32_process_id: u32,
    th32_default_heap_id: usize,
    th32_module_id: u32,
    cnt_threads: u32,
    th32_parent_process_id: u32,
    pc_pri_class_base: i32,
    dw_flags: u32,
    sz_exe_file: [u16; MAX_PATH as usize],
}

#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetExtendedTcpTable(
        p_tcp_table: *mut c_void,
        pdw_size: *mut u32,
        b_order: i32,
        ul_af: u32,
        table_class: u32,
        reserved: u32,
    ) -> u32;

    fn GetExtendedUdpTable(
        p_udp_table: *mut c_void,
        pdw_size: *mut u32,
        b_order: i32,
        ul_af: u32,
        table_class: u32,
        reserved: u32,
    ) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> HANDLE;
    fn Process32FirstW(h_snapshot: HANDLE, lppe: *mut ProcessEntry32W) -> i32;
    fn Process32NextW(h_snapshot: HANDLE, lppe: *mut ProcessEntry32W) -> i32;
    fn K32GetProcessMemoryInfo(
        process: HANDLE,
        ppsmemcounters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> i32;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    TcpPort,
    UdpPort,
    Process,
}

#[derive(Debug, Clone)]
pub struct PortProcessEntry {
    pub kind: EntryKind,
    pub pid: u32,
    pub name: String,
    pub port: Option<u16>,
    pub addr: Option<String>,
    pub memory_bytes: u64,
    pub exe_path: Option<PathBuf>,
}

impl PortProcessEntry {
    pub fn memory_label(&self) -> String {
        format_bytes(self.memory_bytes)
    }

    pub fn display_key(&self) -> String {
        match (self.kind, self.port) {
            (EntryKind::TcpPort, Some(p)) => format!(":{p} TCP"),
            (EntryKind::UdpPort, Some(p)) => format!(":{p} UDP"),
            _ => format!("PID {}", self.pid),
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.0} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn net_port_to_host(raw: u32) -> u16 {
    u16::from_be((raw & 0xFFFF) as u16)
}

fn format_ipv4(raw: u32) -> String {
    let b = raw.to_ne_bytes();
    format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3])
}

fn utf16_cstr(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn query_process_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 || pid == 4 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok && len > 0 {
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
        } else {
            None
        }
    }
}

fn query_process_memory(pid: u32) -> u64 {
    if pid == 0 || pid == 4 {
        return 0;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        let ok = K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) != 0;
        let _ = CloseHandle(handle);
        if ok {
            pmc.working_set_size as u64
        } else {
            0
        }
    }
}

/// Enumerates all running processes (name + memory usage).
pub fn list_processes() -> Vec<PortProcessEntry> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.0 as isize == INVALID_HANDLE_VALUE || snap.0.is_null() {
            return out;
        }

        let mut pe: ProcessEntry32W = std::mem::zeroed();
        pe.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let pid = pe.th32_process_id;
                if pid > 4 {
                    let name = utf16_cstr(&pe.sz_exe_file);
                    let memory_bytes = query_process_memory(pid);
                    out.push(PortProcessEntry {
                        kind: EntryKind::Process,
                        pid,
                        name,
                        port: None,
                        addr: None,
                        memory_bytes,
                        exe_path: None,
                    });
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }

    out.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes));
    out
}

/// Enumerates listening TCP and UDP ports joined with process names and memory usage.
pub fn list_ports_and_processes() -> (Vec<PortProcessEntry>, Vec<PortProcessEntry>) {
    let procs = list_processes();
    let mut by_pid: HashMap<u32, (String, u64)> = HashMap::with_capacity(procs.len());
    for p in &procs {
        by_pid.insert(p.pid, (p.name.clone(), p.memory_bytes));
    }

    let mut ports = Vec::new();
    let mut seen = std::collections::HashSet::new();

    // TCP Listeners
    unsafe {
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            1,
            AF_INET,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize + 64];
            if GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                1,
                AF_INET,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            ) == 0
                && buf.len() >= 4
            {
                let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                let row_size = std::mem::size_of::<MibTcpRowOwnerPid>();
                let base = buf.as_ptr().add(4) as *const MibTcpRowOwnerPid;
                for i in 0..count {
                    if 4 + (i + 1) * row_size > buf.len() {
                        break;
                    }
                    let row = *base.add(i);
                    let port = net_port_to_host(row.local_port);
                    let pid = row.owning_pid;
                    if seen.insert((EntryKind::TcpPort as u8, port, pid)) {
                        let (name, mem) = by_pid
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| (format!("PID {pid}"), 0));
                        ports.push(PortProcessEntry {
                            kind: EntryKind::TcpPort,
                            pid,
                            name,
                            port: Some(port),
                            addr: Some(format_ipv4(row.local_addr)),
                            memory_bytes: mem,
                            exe_path: None,
                        });
                    }
                }
            }
        }
    }

    // UDP Sockets
    unsafe {
        let mut size = 0u32;
        let _ = GetExtendedUdpTable(
            std::ptr::null_mut(),
            &mut size,
            1,
            AF_INET,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize + 64];
            if GetExtendedUdpTable(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                1,
                AF_INET,
                UDP_TABLE_OWNER_PID,
                0,
            ) == 0
                && buf.len() >= 4
            {
                let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                let row_size = std::mem::size_of::<MibUdpRowOwnerPid>();
                let base = buf.as_ptr().add(4) as *const MibUdpRowOwnerPid;
                for i in 0..count {
                    if 4 + (i + 1) * row_size > buf.len() {
                        break;
                    }
                    let row = *base.add(i);
                    let port = net_port_to_host(row.local_port);
                    let pid = row.owning_pid;
                    if port > 0 && seen.insert((EntryKind::UdpPort as u8, port, pid)) {
                        let (name, mem) = by_pid
                            .get(&pid)
                            .cloned()
                            .unwrap_or_else(|| (format!("PID {pid}"), 0));
                        ports.push(PortProcessEntry {
                            kind: EntryKind::UdpPort,
                            pid,
                            name,
                            port: Some(port),
                            addr: Some(format_ipv4(row.local_addr)),
                            memory_bytes: mem,
                            exe_path: None,
                        });
                    }
                }
            }
        }
    }

    ports.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.name.cmp(&b.name)));
    (ports, procs)
}

/// Terminates a process by PID. If `as_admin` is true, invokes elevated `taskkill /F /PID <pid>`.
pub fn kill_process(pid: u32, as_admin: bool) -> bool {
    if pid <= 4 {
        return false;
    }
    if as_admin {
        let args = format!("/F /PID {pid}");
        let args_w: Vec<u16> = OsStr::new(&args).encode_wide().chain(Some(0)).collect();
        let res = unsafe {
            ShellExecuteW(
                None,
                w!("runas"),
                w!("taskkill.exe"),
                PCWSTR(args_w.as_ptr()),
                None,
                SW_SHOWNORMAL,
            )
        };
        return (res.0 as isize) > 32;
    }

    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) else {
            return false;
        };
        let ok = TerminateProcess(handle, 1).is_ok();
        let _ = CloseHandle(handle);
        ok
    }
}

/// Kills all processes matching an executable filename (case-insensitive).
pub fn kill_processes_by_name(exe_name: &str, as_admin: bool) -> usize {
    let target = exe_name.to_ascii_lowercase();
    let mut killed = 0;
    for p in list_processes() {
        if p.name.to_ascii_lowercase() == target && kill_process(p.pid, as_admin) {
            killed += 1;
        }
    }
    killed
}
