//! Linux system data collection, read directly from /proc and /sys.
//! No external daemons or elevated privileges required.

use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::io;
use std::path::Path;
use std::str::SplitWhitespace;
use std::time::Instant;

fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn parse_number<T: std::str::FromStr>(s: &str) -> Option<T> {
    s.parse().ok()
}

fn next_num<T: std::str::FromStr>(it: &mut SplitWhitespace<'_>) -> Option<T> {
    parse_number(it.next()?)
}

// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub struct HostInfo {
    pub hostname: String,
    pub kernel: String,
    pub distro: String,
    pub cpu_model: String,
    pub clk_tck: f64,
}

impl HostInfo {
    pub fn uptime_string(&self) -> String {
        let secs = read("/proc/uptime")
            .and_then(|s| s.split_whitespace().next().and_then(parse_number::<f64>))
            .unwrap_or(0.0) as u64;
        let d = secs / 86400;
        let h = (secs % 86400) / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if d > 0 {
            format!("{}d {}h {}m", d, h, m)
        } else if h > 0 {
            format!("{}h {}m {}s", h, m, s)
        } else {
            format!("{}m {}s", m, s)
        }
    }

    pub fn load(&self) -> [f64; 3] {
        let mut out = [0.0; 3];
        if let Some(s) = read("/proc/loadavg") {
            for (i, part) in s.split_whitespace().take(3).enumerate() {
                out[i] = parse_number(part).unwrap_or(0.0);
            }
        }
        out
    }
}

#[derive(Debug, Default, Clone)]
pub struct CpuData {
    pub per_core: Vec<f64>,
    pub total: f64,
    pub freq_mhz: u64,
}

#[derive(Debug, Default, Clone)]
pub struct MemoryData {
    pub total_kb: u64,
    pub free_kb: u64,
    pub used_kb: u64,
    pub buffers_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_used_kb: u64,
}

impl MemoryData {
    pub fn used_ratio(&self) -> f64 {
        ratio(self.used_kb, self.total_kb)
    }
    pub fn swap_ratio(&self) -> f64 {
        ratio(self.swap_used_kb, self.swap_total_kb)
    }
}

#[derive(Debug, Default, Clone)]
#[allow(dead_code)]
pub struct NetIface {
    pub name: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub rx_rate: f64,
    pub tx_rate: f64,
}

#[derive(Debug, Default, Clone)]
pub struct NetData {
    pub ifaces: Vec<NetIface>,
    pub rx_rate: f64,
    pub tx_rate: f64,
}

#[derive(Debug, Default, Clone)]
#[allow(dead_code)]
pub struct DiskIo {
    pub name: String,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub read_rate: f64,
    pub write_rate: f64,
}

#[derive(Debug, Default, Clone)]
#[allow(dead_code)]
pub struct Mount {
    pub device: String,
    pub mount_point: String,
    pub fs_type: String,
    pub total: u64,
    pub used: u64,
    pub free: u64,
}

impl Mount {
    pub fn use_ratio(&self) -> f64 {
        ratio(self.used, self.total)
    }
}

#[derive(Debug, Default, Clone)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub vram_total: u64,
    pub vram_used: u64,
    pub busy_pct: Option<f64>,
}

#[derive(Debug, Default, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub cmd: String,
    pub user: String,
    pub state: char,
    pub threads: u32,
    pub cpu: f64,
    pub mem: f64,
    pub rss_kb: u64,
}

#[derive(Debug, Default, Clone)]
#[allow(dead_code)]
pub struct TempSensor {
    pub id: String,
    pub name: String,
    pub label: String,
    pub temp: f64,
    pub max: f64,
    pub crit: Option<f64>,
}

#[derive(Debug, Default, Clone)]
pub struct BatteryInfo {
    pub percent: Option<u8>,
    pub status: String,
}

impl BatteryInfo {
    pub fn display(&self) -> Option<String> {
        let pct = self.percent?;
        let status = self.status.to_ascii_lowercase();
        let charging = status.contains("charging") && !status.contains("dis") && !status.contains("not");
        let icon = if charging {
            "⚡"
        } else if pct >= 90 {
            "●"
        } else if pct >= 60 {
            "◕"
        } else if pct >= 30 {
            "◔"
        } else {
            "◌"
        };
        let label = match status.as_str() {
            "charging" => "charging",
            "discharging" => "discharging",
            "full" => "full",
            "not charging" => "not charging",
            _ => "battery",
        };
        Some(format!("{} {}% {}", icon, pct, label))
    }
}

fn ratio(part: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (part as f64 / total as f64).clamp(0.0, 1.0)
    }
}

fn rate(delta: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 {
        0.0
    } else {
        delta as f64 / elapsed_secs
    }
}

// ---------------------------------------------------------------------------
// Snapshots used to compute deltas
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default, Debug)]
struct CpuTimes {
    user: u64,
    nice: u64,
    system: u64,
    idle: u64,
    iowait: u64,
    irq: u64,
    softirq: u64,
    steal: u64,
}

impl CpuTimes {
    fn parse(line: &str) -> Option<Self> {
        let mut it = line.split_whitespace();
        let label = it.next()?;
        if label != "cpu" && !label.strip_prefix("cpu")?.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        // guest/guest_nice are already included in user/nice on Linux.
        Some(Self {
            user: next_num(&mut it)?,
            nice: next_num(&mut it)?,
            system: next_num(&mut it)?,
            idle: next_num(&mut it)?,
            iowait: next_num(&mut it)?,
            irq: next_num(&mut it)?,
            softirq: next_num(&mut it)?,
            steal: next_num(&mut it)?,
        })
    }
    fn total(self) -> u64 {
        self.user + self.nice + self.system + self.idle + self.iowait + self.irq + self.softirq + self.steal
    }
    fn idle(self) -> u64 {
        self.idle + self.iowait
    }
}

fn read_cpu_times() -> Vec<CpuTimes> {
    read("/proc/stat")
        .map(|s| s.lines().filter_map(CpuTimes::parse).collect())
        .unwrap_or_default()
}

fn read_net() -> HashMap<String, (u64, u64)> {
    let mut out = HashMap::new();
    if let Some(s) = read("/proc/net/dev") {
        for line in s.lines().skip(2) {
            let mut parts = line.split_whitespace();
            let Some(name) = parts.next() else { continue };
            let name = name.trim_end_matches(':').to_string();
            let vals: Vec<&str> = parts.collect();
            if vals.len() < 9 {
                continue;
            }
            let rx = parse_number(vals[0]).unwrap_or(0);
            let tx = parse_number(vals[8]).unwrap_or(0);
            out.insert(name, (rx, tx));
        }
    }
    out
}

fn is_real_disk(name: &str) -> bool {
    ["sd", "nvme", "vd", "xvd", "hd", "mmcblk"]
        .iter()
        .any(|p| name.starts_with(p))
}

fn read_diskstats() -> HashMap<String, (u64, u64)> {
    let mut out = HashMap::new();
    if let Some(s) = read("/proc/diskstats") {
        for line in s.lines() {
            let p: Vec<&str> = line.split_whitespace().collect();
            if p.len() < 10 {
                continue;
            }
            let name = p[2];
            if !is_real_disk(name) {
                continue;
            }
            let sectors_read: u64 = parse_number(p[5]).unwrap_or(0);
            let sectors_written: u64 = parse_number(p[9]).unwrap_or(0);
            out.insert(name.to_string(), (sectors_read * 512, sectors_written * 512));
        }
    }
    out
}

fn read_users() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    if let Some(s) = read("/etc/passwd") {
        for line in s.lines() {
            let mut parts = line.split(':');
            let name = parts.next().unwrap_or("").to_string();
            let _ = parts.next(); // password
            let uid = parts.next().and_then(parse_number::<u32>);
            if let Some(uid) = uid {
                out.insert(uid, name);
            }
        }
    }
    out
}

fn distro_name() -> String {
    if let Some(s) = read("/etc/os-release") {
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
        }
    }
    "Linux".to_string()
}

/// Read the temperature of the trip point actually marked as critical,
/// instead of blindly assuming trip_point_0 is critical (it is often
/// passive/active on real hardware).
fn critical_trip_temp(dir: &Path) -> Option<f64> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(idx) = name
            .strip_prefix("trip_point_")
            .and_then(|s| s.strip_suffix("_type"))
        else { continue };
        let is_critical = read(entry.path())
            .map(|s| s.trim() == "critical")
            .unwrap_or(false);
        if is_critical {
            return read(dir.join(format!("trip_point_{}_temp", idx)))
                .and_then(|s| s.trim().parse::<f64>().ok())
                .map(|v| v / 1000.0);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Collector
// ---------------------------------------------------------------------------

fn lookup_pci_name(vendor_id: &str, device_id: &str) -> Option<String> {
    let vid = vendor_id.trim_start_matches("0x").to_lowercase();
    let did = device_id.trim_start_matches("0x").to_lowercase();
    let text = read("/usr/share/hwdata/pci.ids").or_else(|| read("/usr/share/misc/pci.ids"))?;
    let mut in_vendor = false;
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() { continue; }
        if !line.starts_with('\t') {
            in_vendor = line.starts_with(&vid);
            continue;
        }
        if in_vendor && line.starts_with('\t') && !line.starts_with("\t\t") {
            let rest = line.trim_start();
            if let Some((id, name)) = rest.split_once("  ") {
                if id.trim().eq_ignore_ascii_case(&did) {
                    return Some(name.trim().to_string());
                }
            }
        }
    }
    None
}

fn drm_stats_for_pci(pci_bus: &str) -> (u64, u64, Option<f64>) {
    let Ok(entries) = fs::read_dir("/sys/class/drm") else { return (0, 0, None) };
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Some(fname) = fname.to_str() else { continue };
        if !fname.starts_with("card") || fname.contains('-') { continue; }
        let dev = entry.path().join("device");
        let uevent = read(dev.join("uevent")).unwrap_or_default();
        if !uevent.contains(pci_bus) { continue; }
        let total = read(dev.join("mem_info_vram_total")).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let used = read(dev.join("mem_info_vram_used")).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let busy = read(dev.join("gpu_busy_percent")).and_then(|s| s.trim().parse().ok());
        return (total, used, busy);
    }
    (0, 0, None)
}

pub struct Collector {
    host: HostInfo,
    users: HashMap<u32, String>,
    prev_cpu: Vec<CpuTimes>,
    prev_net: HashMap<String, (u64, u64)>,
    prev_disk: HashMap<String, (u64, u64)>,
    prev_proc: HashMap<u32, (u64, u64)>,
    last: Instant,
}

impl Collector {
    pub fn new() -> io::Result<Self> {
        let clk_tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f64;
        let clk_tck = if clk_tck > 0.0 { clk_tck } else { 100.0 };
        let cpuinfo = read("/proc/cpuinfo").unwrap_or_default();
        let mut cpu_model = String::new();
        let mut freq_mhz = 0;
        for line in cpuinfo.lines() {
            if cpu_model.is_empty() {
                if let Some(v) = line.strip_prefix("model name") {
                    if let Some((_, value)) = v.split_once(':') {
                        cpu_model = value.trim().to_string();
                    }
                }
            }
            if freq_mhz == 0 {
                if let Some(v) = line.strip_prefix("cpu MHz") {
                    if let Some((_, value)) = v.split_once(':') {
                        freq_mhz = value.trim().parse::<f64>().unwrap_or(0.0) as u64;
                    }
                }
            }
        }
        if cpu_model.is_empty() {
            cpu_model = "Unknown CPU".to_string();
        }
        let cpu_times = read_cpu_times();
        let host = HostInfo {
            hostname: read("/proc/sys/kernel/hostname").unwrap_or_else(|| "localhost".into()).trim().to_string(),
            kernel: read("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".into()).trim().to_string(),
            distro: distro_name(),
            cpu_model,
            clk_tck,
        };
        let users = read_users();
        let mut c = Self {
            host,
            users,
            prev_cpu: cpu_times,
            prev_net: read_net(),
            prev_disk: read_diskstats(),
            prev_proc: HashMap::new(),
            last: Instant::now(),
        };
        // Seed process times so the first refresh shows real values.
        c.prev_proc = c.snapshot_process_times();
        Ok(c)
    }

    pub fn host(&self) -> &HostInfo {
        &self.host
    }

    pub fn user_name(&self, uid: u32) -> String {
        self.users.get(&uid).cloned().unwrap_or_else(|| uid.to_string())
    }

    fn elapsed(&self) -> f64 {
        let e = self.last.elapsed().as_secs_f64();
        if e > 0.0 { e } else { 0.001 }
    }

    pub fn collect_cpu(&mut self) -> CpuData {
        let cur = read_cpu_times();
        let mut per_core = Vec::new();
        let mut total = 0.0;

        if cur.len() == self.prev_cpu.len() {
            for (i, (c, p)) in cur.iter().zip(self.prev_cpu.iter()).enumerate() {
                let dt = c.total().saturating_sub(p.total());
                let di = c.idle().saturating_sub(p.idle());
                let pct = if dt > 0 {
                    (1.0 - di as f64 / dt as f64).clamp(0.0, 1.0) * 100.0
                } else {
                    0.0
                };
                if i == 0 {
                    total = pct;
                } else {
                    per_core.push(pct);
                }
            }
        }
        self.prev_cpu = cur;

        let freq_mhz = read("/proc/cpuinfo")
            .and_then(|s| {
                s.lines().find_map(|l| {
                    l.strip_prefix("cpu MHz")
                        .and_then(|v| v.split_once(':'))
                        .and_then(|(_, x)| x.trim().parse::<f64>().ok())
                })
            })
            .unwrap_or(0.0) as u64;
        CpuData { per_core, total, freq_mhz }
    }

    /// Advance the shared delta clock once, after every collector has run.
    pub fn mark_refreshed(&mut self) {
        self.last = Instant::now();
    }

    pub fn collect_memory(&self) -> MemoryData {
        let mut d = MemoryData::default();
        let mut swap_free_kb = 0;
        if let Some(s) = read("/proc/meminfo") {
            for line in s.lines() {
                let (key, value) = match line.split_once(':') {
                    Some(kv) => kv,
                    None => continue,
                };
                let kb = value
                    .split_whitespace()
                    .next()
                    .and_then(parse_number::<u64>)
                    .unwrap_or(0);
                match key {
                    "MemTotal" => d.total_kb = kb,
                    "MemFree" => d.free_kb = kb,
                    "Buffers" => d.buffers_kb = kb,
                    "Cached" => d.cached_kb = kb,
                    "SwapTotal" => d.swap_total_kb = kb,
                    "SwapFree" => swap_free_kb = kb,
                    _ => {}
                }
            }
            d.used_kb = d
                .total_kb
                .saturating_sub(d.free_kb + d.buffers_kb + d.cached_kb);
            d.swap_used_kb = d.swap_total_kb.saturating_sub(swap_free_kb);
        }
        d
    }

    pub fn collect_network(&mut self) -> NetData {
        let cur = read_net();
        let elapsed = self.elapsed();
        let mut ifaces = Vec::new();
        let mut rx_total = 0.0;
        let mut tx_total = 0.0;
        for (name, (rx, tx)) in &cur {
            let (prx, ptx) = self.prev_net.get(name).copied().unwrap_or((*rx, *tx));
            let rx_rate = rate(rx.saturating_sub(prx), elapsed);
            let tx_rate = rate(tx.saturating_sub(ptx), elapsed);
            if name != "lo" {
                rx_total += rx_rate;
                tx_total += tx_rate;
            }
            ifaces.push(NetIface {
                name: name.clone(),
                rx_bytes: *rx,
                tx_bytes: *tx,
                rx_rate,
                tx_rate,
            });
        }
        ifaces.sort_by(|a, b| a.name.cmp(&b.name));
        self.prev_net = cur;
        NetData { ifaces, rx_rate: rx_total, tx_rate: tx_total }
    }

    pub fn collect_disks(&mut self) -> Vec<DiskIo> {
        let cur = read_diskstats();
        let elapsed = self.elapsed();
        let mut out = Vec::new();
        for (name, (r, w)) in &cur {
            let (pr, pw) = self.prev_disk.get(name).copied().unwrap_or((*r, *w));
            out.push(DiskIo {
                name: name.clone(),
                read_bytes: *r,
                write_bytes: *w,
                read_rate: rate(r.saturating_sub(pr), elapsed),
                write_rate: rate(w.saturating_sub(pw), elapsed),
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        self.prev_disk = cur;
        out
    }

    pub fn collect_mounts(&self) -> Vec<Mount> {
        const SKIP: &[&str] = &[
            "proc", "sysfs", "devpts", "tmpfs", "devtmpfs", "cgroup", "cgroup2",
            "securityfs", "pstore", "debugfs", "tracefs", "fusectl", "mqueue",
            "hugetlbfs", "bpf", "nsfs", "autofs", "binfmt_misc", "ramfs", "overlay",
        ];
        let mut out = Vec::new();
        if let Some(s) = read("/proc/mounts") {
            for line in s.lines() {
                let p: Vec<&str> = line.split_whitespace().collect();
                if p.len() < 3 || SKIP.contains(&p[2]) {
                    continue;
                }
                let path = p[1].replace("\\040", " ");
                let Ok(cpath) = CString::new(path.as_bytes()) else { continue };
                let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
                if unsafe { libc::statfs(cpath.as_ptr(), &mut stat) } != 0 {
                    continue;
                }
                let block_size = stat.f_bsize as u64;
                let total = stat.f_blocks.saturating_mul(block_size);
                let free = stat.f_bavail.saturating_mul(block_size);
                let used = stat
                    .f_blocks
                    .saturating_sub(stat.f_bfree)
                    .saturating_mul(block_size);
                if total == 0 {
                    continue;
                }
                out.push(Mount {
                    device: p[0].to_string(),
                    mount_point: path,
                    fs_type: p[2].to_string(),
                    total,
                    used,
                    free,
                });
            }
        }
        out.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
        out.dedup_by(|a, b| a.mount_point == b.mount_point);
        out
    }

    fn snapshot_process_times(&self) -> HashMap<u32, (u64, u64)> {
        let mut out = HashMap::new();
        let Ok(entries) = fs::read_dir("/proc") else { return out };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(pid) = name.parse::<u32>() else { continue };
            if let Some(s) = read(format!("/proc/{}/stat", pid)) {
                if let Some((_, rest)) = s.rfind(')').map(|i| (&s[..i], &s[i + 1..])) {
                    let p: Vec<&str> = rest.split_whitespace().collect();
                    if p.len() > 12 {
                        let utime = parse_number(p[11]).unwrap_or(0);
                        let stime = parse_number(p[12]).unwrap_or(0);
                        out.insert(pid, (utime, stime));
                    }
                }
            }
        }
        out
    }

    pub fn collect_processes(&mut self, mem_total_kb: u64) -> Vec<ProcessInfo> {
        let elapsed = self.elapsed();
        let mut now = HashMap::new();
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir("/proc") else { return out };

        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(pid) = name.parse::<u32>() else { continue };
            if pid == 0 {
                continue;
            }
            let Some(stat) = read(format!("/proc/{}/stat", pid)) else {
                continue;
            };
            let Some(idx) = stat.rfind(')') else { continue };
            let comm = stat[stat.find('(').map(|i| i + 1).unwrap_or(0)..idx].to_string();
            let rest = &stat[idx + 1..];
            let p: Vec<&str> = rest.split_whitespace().collect();
            if p.len() < 18 {
                continue;
            }
            let state = p[0].chars().next().unwrap_or('?');
            let ppid: u32 = parse_number(p[1]).unwrap_or(0);
            let utime: u64 = parse_number(p[11]).unwrap_or(0);
            let stime: u64 = parse_number(p[12]).unwrap_or(0);
            let threads: u32 = parse_number(p[17]).unwrap_or(0);
            now.insert(pid, (utime, stime));

            let (status_uid, rss_kb) = read(format!("/proc/{}/status", pid))
                .map(|s| {
                    let mut uid = 0;
                    let mut rss = 0;
                    for line in s.lines() {
                        if let Some(v) = line.strip_prefix("Uid:") {
                            uid = v.split_whitespace().next().and_then(parse_number).unwrap_or(0);
                        } else if let Some(v) = line.strip_prefix("VmRSS:") {
                            rss = v.split_whitespace().next().and_then(parse_number).unwrap_or(0);
                        }
                    }
                    (uid, rss)
                })
                .unwrap_or((0, 0));

            let ticks = self.prev_proc.get(&pid).copied().unwrap_or((utime, stime));
            let delta = utime.saturating_sub(ticks.0) + stime.saturating_sub(ticks.1);
            let cpu = rate(delta, elapsed) / self.host.clk_tck * 100.0;
            let mem = ratio(rss_kb, mem_total_kb) * 100.0;

            let cmd = read(format!("/proc/{}/cmdline", pid))
                .map(|s| {
                    s.split('\0')
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();

            let display_name = comm.clone();
            out.push(ProcessInfo {
                pid,
                ppid,
                name: comm,
                cmd: if cmd.is_empty() { format!("[{}]", display_name) } else { cmd.chars().take(240).collect() },
                user: self.user_name(status_uid),
                state,
                threads,
                cpu,
                mem,
                rss_kb,
            });
        }
        self.prev_proc = now;
        out
    }

    fn normalize_pci_bus(s: &str) -> String {
        let s = s.trim().to_lowercase();
        let parts: Vec<&str> = s.split(':').collect();
        if parts.len() == 3 {
            let domain = parts[0];
            let domain4 = if domain.len() > 4 { &domain[domain.len() - 4..] } else { domain };
            return format!("{}:{}:{}", domain4, parts[1], parts[2]);
        }
        s
    }

    fn nvidia_smi_stats() -> HashMap<String, (u64, u64, Option<f64>)> {
        let mut out = HashMap::new();
        let Ok(cmd) = std::process::Command::new("nvidia-smi")
            .args([
                "--query-gpu=pci.bus_id,memory.total,memory.used,utilization.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output()
        else {
            return out;
        };
        if !cmd.status.success() {
            return out;
        }
        let text = String::from_utf8_lossy(&cmd.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
            if parts.len() < 4 {
                continue;
            }
            let bus = Self::normalize_pci_bus(parts[0]);
            let total = parts[1].parse::<u64>().unwrap_or(0) * 1024 * 1024;
            let used = parts[2].parse::<u64>().unwrap_or(0) * 1024 * 1024;
            let busy = parts[3].parse::<f64>().ok();
            out.insert(bus, (total, used, busy));
        }
        out
    }

    pub fn collect_gpus(&self) -> Vec<GpuInfo> {
        let mut gpus = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let smi = Self::nvidia_smi_stats();

        // NVIDIA via /proc/driver/nvidia/gpus
        if let Ok(entries) = fs::read_dir("/proc/driver/nvidia/gpus") {
            for entry in entries.flatten() {
                let info_path = entry.path().join("information");
                let Some(text) = read(&info_path) else { continue };
                let mut name = String::new();
                for line in text.lines() {
                    if let Some(v) = line.strip_prefix("Model:") {
                        name = v.trim().to_string();
                    }
                }
                if name.is_empty() { name = "NVIDIA GPU".to_string(); }
                let key = name.clone();
                if seen.insert(key) {
                    // try VRAM/busy from drm card matching same pci bus, then nvidia-smi
                    let bus = entry.file_name().to_string_lossy().to_string();
                    let (mut vram_total, mut vram_used, mut busy) = drm_stats_for_pci(&bus);
                    if let Some((t, u, b)) = smi.get(&Self::normalize_pci_bus(&bus)) {
                        if vram_total == 0 { vram_total = *t; }
                        if vram_used == 0 { vram_used = *u; }
                        if busy.is_none() { busy = *b; }
                    }
                    gpus.push(GpuInfo {
                        name,
                        vendor: "NVIDIA".to_string(),
                        vram_total,
                        vram_used,
                        busy_pct: busy,
                    });
                }
            }
        }

        // DRM cards (AMD/Intel/others)
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            let mut cards: Vec<_> = entries.flatten().collect();
            cards.sort_by_key(|e| e.file_name());
            for entry in cards {
                let fname = entry.file_name();
                let Some(fname) = fname.to_str() else { continue };
                if !fname.starts_with("card") || fname.contains('-') { continue; }
                let dev = entry.path().join("device");
                let vendor_id = read(dev.join("vendor")).unwrap_or_default().trim().to_string();
                let device_id = read(dev.join("device")).unwrap_or_default().trim().to_string();
                if vendor_id.is_empty() || device_id.is_empty() { continue; }
                let vendor = match vendor_id.as_str() {
                    "0x1002" => "AMD",
                    "0x10de" => "NVIDIA",
                    "0x8086" => "Intel",
                    _ => "GPU",
                }.to_string();
                // Skip NVIDIA drm duplicates if already found via /proc
                if vendor == "NVIDIA" && gpus.iter().any(|g| g.vendor == "NVIDIA") { continue; }

                let name = lookup_pci_name(&vendor_id, &device_id)
                    .or_else(|| read(dev.join("product_name")).map(|s| s.trim().to_string()))
                    .unwrap_or_else(|| format!("{} {}:{}", vendor, vendor_id, device_id));
                let key = format!("{}{}", vendor_id, device_id);
                if !seen.insert(key) { continue; }

                let mut vram_total = read(dev.join("mem_info_vram_total"))
                    .and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
                let mut vram_used = read(dev.join("mem_info_vram_used"))
                    .and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
                let mut busy_pct = read(dev.join("gpu_busy_percent"))
                    .and_then(|s| s.trim().parse::<f64>().ok());

                if vendor == "NVIDIA" {
                    let bus = read(dev.join("uevent"))
                        .unwrap_or_default()
                        .lines()
                        .find_map(|l| l.strip_prefix("PCI_SLOT_NAME="))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    if let Some((t, u, b)) = smi.get(&Self::normalize_pci_bus(&bus)) {
                        if vram_total == 0 { vram_total = *t; }
                        if vram_used == 0 { vram_used = *u; }
                        if busy_pct.is_none() { busy_pct = *b; }
                    }
                }

                gpus.push(GpuInfo { name, vendor, vram_total, vram_used, busy_pct });
            }
        }
        gpus
    }

    pub fn collect_temperatures(&self) -> Vec<TempSensor> {
        let mut out = Vec::new();
        if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if !name.starts_with("thermal_zone") {
                    continue;
                }
                let dir = entry.path();
                let Some(milli) = read(dir.join("temp")).and_then(|s| s.trim().parse::<f64>().ok()) else {
                    continue;
                };
                let label = read(dir.join("type")).unwrap_or_else(|| name.to_string()).trim().to_string();
                let crit = critical_trip_temp(&dir);
                out.push(TempSensor {
                    id: name.to_string(),
                    name: label.clone(),
                    label,
                    temp: milli / 1000.0,
                    max: crit.unwrap_or(100.0),
                    crit,
                });
            }
        }
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let dir = entry.path();
                let chip = read(dir.join("name")).unwrap_or_else(|| "hwmon".into()).trim().to_string();
                let Ok(files) = fs::read_dir(&dir) else { continue };
                for file in files.flatten() {
                    let fname = file.file_name();
                    let Some(fname) = fname.to_str() else { continue };
                    if !fname.starts_with("temp") || !fname.ends_with("_input") {
                        continue;
                    }
                    let Some(milli) = read(file.path()).and_then(|s| s.trim().parse::<f64>().ok()) else {
                        continue;
                    };
                    if milli <= 0.0 {
                        continue;
                    }
                    let base = fname.trim_end_matches("_input");
                    let label = read(dir.join(format!("{}_label", base)))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|| chip.clone());
                    let crit = read(dir.join(format!("{}_crit", base)))
                        .and_then(|s| s.trim().parse::<f64>().ok())
                        .map(|v| v / 1000.0);
                    let max = read(dir.join(format!("{}_max", base)))
                        .and_then(|s| s.trim().parse::<f64>().ok())
                        .map(|v| v / 1000.0)
                        .unwrap_or(100.0);
                    out.push(TempSensor {
                        id: format!("{}-{}", chip, base),
                        name: format!("{} {}", chip, label),
                        label,
                        temp: milli / 1000.0,
                        max,
                        crit,
                    });
                }
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out.dedup_by(|a, b| a.name == b.name);
        out
    }

    pub fn read_battery() -> BatteryInfo {
        let base = Path::new("/sys/class/power_supply");
        let Ok(entries) = fs::read_dir(base) else {
            return BatteryInfo::default();
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let typ = read(path.join("type")).unwrap_or_default();
            if typ.trim().to_ascii_lowercase() != "battery" {
                continue;
            }
            let percent = read(path.join("capacity")).and_then(|s| parse_number::<u8>(s.trim()));
            let status = read(path.join("status")).unwrap_or_default().trim().to_string();
            if percent.is_some() || !status.is_empty() {
                return BatteryInfo {
                    percent,
                    status: if status.is_empty() { "Unknown".into() } else { status },
                };
            }
        }
        BatteryInfo::default()
    }
}
