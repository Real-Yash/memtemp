use crate::history::History;
use crate::system::{BatteryInfo, Collector, CpuData, DiskIo, GpuInfo, HostInfo, MemoryData, Mount, NetData, ProcessInfo, TempSensor};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

const HISTORY_CAP: usize = 120;

pub const SIGNALS: &[(&str, i32)] = &[
    ("TERM", 15),
    ("KILL", 9),
    ("INT", 2),
    ("HUP", 1),
    ("STOP", 19),
    ("CONT", 18),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dashboard {
    Overview,
    Processes,
    Temperature,
    Usage,
}

impl Dashboard {
    pub fn all() -> [Self; 4] {
        [Self::Overview, Self::Processes, Self::Temperature, Self::Usage]
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::Temperature => "Temperature",
            Self::Usage => "Usage",
        }
    }
    pub fn key(self) -> char {
        match self {
            Self::Overview => '1',
            Self::Processes => '2',
            Self::Temperature => '3',
            Self::Usage => '4',
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Overview => Self::Processes,
            Self::Processes => Self::Temperature,
            Self::Temperature => Self::Usage,
            Self::Usage => Self::Overview,
        }
    }
    fn prev(self) -> Self {
        match self {
            Self::Overview => Self::Usage,
            Self::Processes => Self::Overview,
            Self::Temperature => Self::Processes,
            Self::Usage => Self::Temperature,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Pid,
    Name,
    Cpu,
    Mem,
    State,
    Threads,
}

impl SortKey {
    pub fn all() -> [Self; 6] {
        [Self::Pid, Self::Name, Self::Cpu, Self::Mem, Self::State, Self::Threads]
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Pid => "PID",
            Self::Name => "Name",
            Self::Cpu => "CPU %",
            Self::Mem => "MEM %",
            Self::State => "State",
            Self::Threads => "Threads",
        }
    }
}

/// Extra information shown when inspecting a process.
#[derive(Debug, Clone, Default)]
pub struct ProcessDetail {
    pub pid: u32,
    pub name: String,
    pub cmd: String,
    pub user: String,
    pub state: char,
    pub ppid: u32,
    pub threads: u32,
    pub rss_kb: u64,
    pub vm_size_kb: u64,
    pub cpu: f64,
    pub mem: f64,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub cwd: String,
    pub status: Vec<(String, String)>,
}

/// An action bound to a screen region for mouse interaction.
#[derive(Debug, Clone)]
pub enum Action {
    Dashboard(Dashboard),
    SelectProcess(usize),
    Scroll(i32),
    Sort(usize),
    Signal(usize),
    CloseOverlay,
    Quit,
    Interval(i64),
    SearchFocus,
    Help,
}

pub struct App {
    pub running: bool,
    pub dashboard: Dashboard,
    pub collector: Collector,
    pub host: HostInfo,

    pub cpu: CpuData,
    pub mem: MemoryData,
    pub net: NetData,
    pub disks: Vec<DiskIo>,
    pub mounts: Vec<Mount>,
    pub procs: Vec<ProcessInfo>,
    pub temps: Vec<TempSensor>,
    pub gpus: Vec<GpuInfo>,
    pub battery: BatteryInfo,

    pub hist_cpu: History,
    pub hist_net_rx: History,
    pub hist_net_tx: History,
    pub hist_disk_read: History,
    pub hist_disk_write: History,
    pub hist_temp: HashMap<String, History>,

    pub interval_ms: u64,
    pub last_refresh: Instant,

    pub proc_selected: usize,
    pub proc_sort: SortKey,
    pub proc_reverse: bool,
    pub search: String,
    pub searching: bool,
    pub sort_menu: bool,
    pub sort_choice: usize,
    pub kill_pid: Option<u32>,
    pub signal_choice: usize,
    pub show_help: bool,
    pub detail: Option<ProcessDetail>,
    pub detail_scroll: usize,
    pub hover_pos: Option<(u16, u16)>,
    pub last_click: Option<(Instant, usize)>,
    pub message: Option<String>,
    pub message_error: bool,
    pub message_at: Instant,

    /// Regions registered during rendering, used for mouse hit-testing.
    pub regions: Vec<(Rect, Action)>,
}

impl App {
    pub fn new() -> std::io::Result<Self> {
        let collector = Collector::new()?;
        let host = collector.host().clone();
        let mut app = Self {
            running: true,
            dashboard: Dashboard::Overview,
            collector,
            host,
            cpu: CpuData::default(),
            mem: MemoryData::default(),
            net: NetData::default(),
            disks: Vec::new(),
            mounts: Vec::new(),
            procs: Vec::new(),
            temps: Vec::new(),
            gpus: Vec::new(),
            battery: BatteryInfo::default(),
            hist_cpu: History::new(HISTORY_CAP),
            hist_net_rx: History::new(HISTORY_CAP),
            hist_net_tx: History::new(HISTORY_CAP),
            hist_disk_read: History::new(HISTORY_CAP),
            hist_disk_write: History::new(HISTORY_CAP),
            hist_temp: HashMap::new(),
            interval_ms: 1000,
            last_refresh: Instant::now(),
            proc_selected: 0,
            proc_sort: SortKey::Cpu,
            proc_reverse: true,
            search: String::new(),
            searching: false,
            sort_menu: false,
            sort_choice: 2,
            kill_pid: None,
            signal_choice: 1, // SIGKILL by default (index 1)
            show_help: false,
            detail: None,
            detail_scroll: 0,
            hover_pos: None,
            last_click: None,
            message: None,
            message_error: false,
            message_at: Instant::now(),
            regions: Vec::new(),
        };
        app.refresh();
        Ok(app)
    }

    pub fn refresh(&mut self) {
        self.cpu = self.collector.collect_cpu();
        self.mem = self.collector.collect_memory();
        self.net = self.collector.collect_network();
        self.disks = self.collector.collect_disks();
        self.mounts = self.collector.collect_mounts();
        self.temps = self.collector.collect_temperatures();
        self.gpus = self.collector.collect_gpus();
        self.battery = crate::system::Collector::read_battery();
        self.procs = self.collector.collect_processes(self.mem.total_kb);
        self.collector.mark_refreshed();
        self.sort_processes();

        self.hist_cpu.push(self.cpu.total);
        self.hist_net_rx.push(self.net.rx_rate);
        self.hist_net_tx.push(self.net.tx_rate);
        self.hist_disk_read.push(self.disks.iter().map(|d| d.read_rate).sum());
        self.hist_disk_write.push(self.disks.iter().map(|d| d.write_rate).sum());
        for sensor in &self.temps {
            self.hist_temp
                .entry(sensor.id.clone())
                .or_insert_with(|| History::new(HISTORY_CAP))
                .push(sensor.temp);
        }
        self.hist_temp.retain(|id, _| self.temps.iter().any(|t| &t.id == id));

        if !self.procs.is_empty() && self.proc_selected >= self.procs.len() {
            self.proc_selected = self.procs.len() - 1;
        }
        self.last_refresh = Instant::now();
    }

    fn sort_processes(&mut self) {
        let key = self.proc_sort;
        let reverse = self.proc_reverse;
        self.procs.sort_by(|a, b| {
            let ord = match key {
                SortKey::Pid => a.pid.cmp(&b.pid),
                SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortKey::Cpu => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
                SortKey::Mem => a.mem.partial_cmp(&b.mem).unwrap_or(std::cmp::Ordering::Equal),
                SortKey::State => a.state.cmp(&b.state),
                SortKey::Threads => a.threads.cmp(&b.threads),
            };
            if reverse { ord.reverse() } else { ord }
        });
    }

    /// Visible processes after applying the search filter. Returns indexes into `self.procs`.
    pub fn visible_processes(&self) -> Vec<(usize, &ProcessInfo)> {
        let needle = self.search.trim().to_lowercase();
        self.procs
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                if needle.is_empty() {
                    true
                } else {
                    p.name.to_lowercase().contains(&needle)
                        || p.cmd.to_lowercase().contains(&needle)
                        || p.user.to_lowercase().contains(&needle)
                        || p.pid.to_string().contains(&needle)
                }
            })
            .collect()
    }

    pub fn selected_process(&self) -> Option<&ProcessInfo> {
        self.visible_processes()
            .get(self.proc_selected)
            .map(|(_, p)| *p)
    }

    pub fn move_selection(&mut self, delta: i32) {
        let len = self.visible_processes().len();
        if len == 0 {
            self.proc_selected = 0;
            return;
        }
        let cur = self.proc_selected as i64 + delta as i64;
        self.proc_selected = cur.clamp(0, len as i64 - 1) as usize;
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.message = Some(text.into());
        self.message_error = error;
        self.message_at = Instant::now();
    }

    pub fn should_refresh(&self) -> bool {
        self.last_refresh.elapsed().as_millis() >= self.interval_ms as u128
    }

    pub fn time_until_refresh(&self) -> Duration {
        let remaining = self
            .interval_ms
            .saturating_sub(self.last_refresh.elapsed().as_millis() as u64);
        Duration::from_millis(remaining.min(200).max(10))
    }

    pub fn tick(&mut self) {
        if let Some(msg) = &self.message {
            if self.message_at.elapsed() > Duration::from_secs(4) && !msg.starts_with("search:") {
                self.message = None;
            }
        }
    }

    pub fn register(&mut self, rect: Rect, action: Action) {
        self.regions.push((rect, action));
    }

    pub fn is_hovered(&self, rect: Rect) -> bool {
        self.hover_pos
            .map(|p| rect.contains(p.into()))
            .unwrap_or(false)
    }

    pub fn open_details(&mut self) {
        let Some(p) = self.selected_process().cloned() else { return };
        let base = format!("/proc/{}", p.pid);
        let mut vm_size_kb = 0;
        let mut read_bytes = 0;
        let mut write_bytes = 0;
        let mut status = Vec::new();
        if let Some(s) = fs::read_to_string(format!("{}/status", base)).ok() {
            for line in s.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_string();
                    let value = v.trim().to_string();
                    if key == "VmSize" {
                        vm_size_kb = value.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0);
                    }
                    status.push((key, value));
                }
            }
        }
        if let Some(s) = fs::read_to_string(format!("{}/io", base)).ok() {
            for line in s.lines() {
                if let Some(v) = line.strip_prefix("rchar:") {
                    read_bytes = v.trim().parse().unwrap_or(0);
                } else if let Some(v) = line.strip_prefix("wchar:") {
                    write_bytes = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let cwd = fs::read_link(format!("{}/cwd", base))
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        self.detail = Some(ProcessDetail {
            pid: p.pid,
            name: p.name.clone(),
            cmd: p.cmd.clone(),
            user: p.user.clone(),
            state: p.state,
            ppid: p.ppid,
            threads: p.threads,
            rss_kb: p.rss_kb,
            vm_size_kb,
            cpu: p.cpu,
            mem: p.mem,
            read_bytes,
            write_bytes,
            cwd,
            status,
        });
        self.detail_scroll = 0;
    }

    pub fn scroll_details(&mut self, delta: i32) {
        let cur = self.detail_scroll as i64 + delta as i64;
        self.detail_scroll = cur.clamp(0, 500) as usize;
    }

    // -----------------------------------------------------------------------
    // Keyboard
    // -----------------------------------------------------------------------

    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.show_help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('q')) {
                self.show_help = false;
            }
            return;
        }

        if self.detail.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => self.detail = None,
                KeyCode::Down | KeyCode::Char('j') => self.scroll_details(1),
                KeyCode::Up | KeyCode::Char('k') => self.scroll_details(-1),
                KeyCode::PageDown => self.scroll_details(10),
                KeyCode::PageUp => self.scroll_details(-10),
                _ => {}
            }
            return;
        }

        if self.searching {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.searching = false;
                    self.notify(format!("search: {}", self.search), false);
                }
                KeyCode::Backspace => {
                    self.search.pop();
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.search.push(c);
                }
                _ => {}
            }
            return;
        }

        if self.sort_menu {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.sort_choice = self.sort_choice.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.sort_choice = (self.sort_choice + 1).min(SortKey::all().len() - 1);
                }
                KeyCode::Enter => self.apply_sort(),
                KeyCode::Esc => self.sort_menu = false,
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    let n = c.to_digit(10).unwrap() as usize;
                    if n > 0 && n <= SortKey::all().len() {
                        self.sort_choice = n - 1;
                        self.apply_sort();
                    }
                }
                _ => {}
            }
            return;
        }

        if let Some(pid) = self.kill_pid {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.signal_choice = self.signal_choice.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.signal_choice = (self.signal_choice + 1).min(SIGNALS.len() - 1);
                }
                KeyCode::Enter => self.send_signal(pid),
                KeyCode::Esc => self.kill_pid = None,
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    let n = c.to_digit(10).unwrap() as usize;
                    if n > 0 && n <= SIGNALS.len() {
                        self.signal_choice = n - 1;
                        self.send_signal(pid);
                    }
                }
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.running = false,
            KeyCode::Tab => self.dashboard = self.dashboard.next(),
            KeyCode::BackTab => self.dashboard = self.dashboard.prev(),
            KeyCode::Char(c) if c.is_ascii_digit() && c != '0' => {
                if let Some(d) = Dashboard::all().into_iter().find(|d| d.key() == c) {
                    self.dashboard = d;
                }
            }
            KeyCode::Enter => self.open_details(),
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char('/') => {
                self.searching = true;
            }
            KeyCode::Char('s') => {
                self.sort_menu = true;
                self.sort_choice = SortKey::all().iter().position(|k| *k == self.proc_sort).unwrap_or(0);
            }
            KeyCode::Char('R') => {
                self.proc_reverse = !self.proc_reverse;
                self.sort_processes();
            }
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Char('+') | KeyCode::Char('=') => self.change_interval(-200),
            KeyCode::Char('-') | KeyCode::Char('_') => self.change_interval(200),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::Home => self.proc_selected = 0,
            KeyCode::End => self.proc_selected = self.visible_processes().len().saturating_sub(1),
            KeyCode::Delete | KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(p) = self.selected_process() {
                    self.kill_pid = Some(p.pid);
                }
            }
            _ => {}
        }
    }

    fn change_interval(&mut self, delta: i64) {
        let v = self.interval_ms as i64 + delta;
        self.interval_ms = v.clamp(200, 5000) as u64;
        self.notify(format!("refresh interval: {} ms", self.interval_ms), false);
    }

    fn apply_sort(&mut self) {
        self.proc_sort = SortKey::all()[self.sort_choice];
        self.sort_menu = false;
        self.proc_selected = 0;
        self.sort_processes();
        self.notify(format!("sorted by {}", self.proc_sort.label()), false);
    }

    fn send_signal(&mut self, pid: u32) {
        let (name, sig) = SIGNALS[self.signal_choice];
        let result = unsafe { libc::kill(pid as i32, sig) };
        self.kill_pid = None;
        if result == 0 {
            self.notify(format!("sent SIG{} to PID {}", name, pid), false);
        } else {
            let err = std::io::Error::last_os_error();
            self.notify(format!("kill {} failed: {}", pid, err), true);
        }
        self.refresh();
    }

    // -----------------------------------------------------------------------
    // Mouse
    // -----------------------------------------------------------------------

    pub fn handle_mouse(&mut self, mouse: MouseEvent) {
        self.hover_pos = Some((mouse.column, mouse.row));
        match mouse.kind {
            MouseEventKind::Moved => {}
            MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                let mut hit = None;
                for (rect, action) in self.regions.iter().rev() {
                    if rect.contains((mouse.column, mouse.row).into()) {
                        hit = Some(action.clone());
                        break;
                    }
                }
                match hit {
                    Some(Action::Dashboard(d)) => self.dashboard = d,
                    Some(Action::SelectProcess(i)) => {
                        let now = Instant::now();
                        let double_click = self.last_click.map(|(t, idx)| {
                            idx == i && now.duration_since(t).as_millis() < 400
                        }).unwrap_or(false);
                        self.proc_selected = i;
                        if double_click {
                            self.open_details();
                            self.last_click = None;
                        } else {
                            self.last_click = Some((now, i));
                        }
                    }
                    Some(Action::Scroll(n)) => self.move_selection(n),
                    Some(Action::Sort(i)) => {
                        self.sort_choice = i;
                        self.apply_sort();
                    }
                    Some(Action::Signal(i)) => {
                        self.signal_choice = i;
                        if let Some(pid) = self.kill_pid {
                            self.send_signal(pid);
                        }
                    }
                    Some(Action::CloseOverlay) => {
                        self.sort_menu = false;
                        self.kill_pid = None;
                        self.show_help = false;
                        self.detail = None;
                    }
                    Some(Action::Quit) => self.running = false,
                    Some(Action::Interval(d)) => self.change_interval(d),
                    Some(Action::SearchFocus) => {
                        self.dashboard = Dashboard::Processes;
                        self.searching = true;
                    }
                    Some(Action::Help) => self.show_help = !self.show_help,
                    None => {
                        if self.sort_menu || self.kill_pid.is_some() || self.show_help {
                            self.sort_menu = false;
                            self.kill_pid = None;
                            self.show_help = false;
                        }
                    }
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let dir = if matches!(mouse.kind, MouseEventKind::ScrollUp) { -3 } else { 3 };
                if self.detail.is_some() {
                    self.scroll_details(dir);
                    return;
                }
                for (rect, action) in self.regions.iter().rev() {
                    if rect.contains((mouse.column, mouse.row).into()) {
                        match action {
                            Action::Scroll(_) | Action::SelectProcess(_) => {
                                self.move_selection(dir);
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
