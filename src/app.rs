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
    SelectProcess(usize),
    Scroll(i32),
    Sort(usize),
    Theme(usize),
    Signal(usize),
    CloseOverlay,
    Quit,
    Interval(i64),
    Help,
}

pub struct App {
    pub running: bool,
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

    /// Row index into `visible_processes()` (used for rendering/scrolling).
    pub proc_selected: usize,
    /// PID the selection is anchored to, so it survives sorting and refreshes.
    pub selected_pid: Option<u32>,
    pub proc_sort: SortKey,
    pub proc_reverse: bool,
    pub search: String,
    pub searching: bool,
    pub sort_menu: bool,
    pub sort_choice: usize,
    pub theme_menu: bool,
    pub theme_choice: usize,
    pub kill_pid: Option<u32>,
    pub signal_choice: usize,
    pub show_help: bool,
    pub detail: Option<ProcessDetail>,
    pub detail_scroll: usize,
    pub hover_pos: Option<(u16, u16)>,
    pub last_click: Option<(Instant, u32)>,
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
            selected_pid: None,
            proc_sort: SortKey::Cpu,
            proc_reverse: true,
            search: String::new(),
            searching: false,
            sort_menu: false,
            sort_choice: 2,
            theme_menu: false,
            theme_choice: 0,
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

        self.sync_selection();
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

    /// Re-resolve the row index after sorting, filtering or refreshing.
    /// The highlight is anchored to a PID, so a process keeps its selection
    /// even when it moves to a different row.
    fn sync_selection(&mut self) {
        let visible = self.visible_processes();
        if visible.is_empty() {
            self.proc_selected = 0;
            return;
        }
        if let Some(pid) = self.selected_pid {
            if let Some(pos) = visible.iter().position(|(_, p)| p.pid == pid) {
                self.proc_selected = pos;
                return;
            }
        }
        // Selected process is gone or no longer matches the filter: adopt
        // the closest visible row so arrow keys keep working.
        let pos = self.proc_selected.min(visible.len() - 1);
        let pid = visible[pos].1.pid;
        self.proc_selected = pos;
        self.selected_pid = Some(pid);
    }

    fn set_selected_index(&mut self, index: usize) {
        let visible = self.visible_processes();
        if visible.is_empty() {
            self.proc_selected = 0;
            self.selected_pid = None;
            return;
        }
        let pos = index.min(visible.len() - 1);
        let pid = visible[pos].1.pid;
        self.proc_selected = pos;
        self.selected_pid = Some(pid);
    }

    fn close_overlays(&mut self) {
        self.sort_menu = false;
        self.theme_menu = false;
        self.kill_pid = None;
        self.show_help = false;
        self.detail = None;
    }

    fn open_signal_menu(&mut self) {
        if let Some(p) = self.selected_process() {
            self.kill_pid = Some(p.pid);
        }
    }

    /// Time span covered by the graph history at the current refresh rate.
    pub fn history_window(&self) -> String {
        let secs = self.interval_ms * HISTORY_CAP as u64 / 1000;
        if secs >= 60 && secs % 60 == 0 {
            format!("-{}m", secs / 60)
        } else if secs >= 60 {
            format!("-{}m{}s", secs / 60, secs % 60)
        } else {
            format!("-{}s", secs)
        }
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
            self.selected_pid = None;
            return;
        }
        let cur = self.proc_selected as i64 + delta as i64;
        self.set_selected_index(cur.clamp(0, len as i64 - 1) as usize);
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
        if self.message.is_some() && self.message_at.elapsed() > Duration::from_secs(4) {
            self.message = None;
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
                    self.sync_selection();
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.search.push(c);
                    self.sync_selection();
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

        if self.theme_menu {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.theme_choice = self.theme_choice.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.theme_choice = (self.theme_choice + 1).min(crate::ui::theme_count().saturating_sub(1));
                }
                KeyCode::Enter => {
                    crate::ui::set_theme_index(self.theme_choice);
                    self.theme_menu = false;
                    self.notify(format!("theme: {}", crate::ui::theme_name(self.theme_choice)), false);
                }
                KeyCode::Esc => self.theme_menu = false,
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    let n = c.to_digit(10).unwrap() as usize;
                    if n > 0 && n <= crate::ui::theme_count() {
                        self.theme_choice = n - 1;
                        crate::ui::set_theme_index(self.theme_choice);
                        self.theme_menu = false;
                        self.notify(format!("theme: {}", crate::ui::theme_name(self.theme_choice)), false);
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
            KeyCode::Enter => self.open_details(),
            KeyCode::Char('?') => self.show_help = true,
            KeyCode::Char('/') => {
                self.searching = true;
            }
            KeyCode::Char('s') => {
                self.sort_menu = true;
                self.sort_choice = SortKey::all().iter().position(|k| *k == self.proc_sort).unwrap_or(0);
            }
            KeyCode::Char('t') => {
                self.theme_menu = true;
                self.theme_choice = crate::ui::theme_index();
            }
            KeyCode::Char('g') => {
                let next = (crate::ui::graph_index() + 1) % crate::ui::graph_count();
                crate::ui::set_graph_index(next);
                self.notify(format!("graph: {}", crate::ui::graph_name(next)), false);
            }
            KeyCode::Char('R') => {
                self.proc_reverse = !self.proc_reverse;
                self.sort_processes();
                self.sync_selection();
            }
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Char('+') | KeyCode::Char('=') => self.change_interval(-200),
            KeyCode::Char('-') | KeyCode::Char('_') => self.change_interval(200),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::Home => self.set_selected_index(0),
            KeyCode::End => {
                let len = self.visible_processes().len();
                self.set_selected_index(len.saturating_sub(1));
            }
            KeyCode::Delete => self.open_signal_menu(),
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => self.open_signal_menu(),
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
        self.sort_processes();
        self.sync_selection();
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
        let overlay_open = self.sort_menu
            || self.theme_menu
            || self.kill_pid.is_some()
            || self.show_help
            || self.detail.is_some();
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
                // While an overlay is open only the overlay may react. A click
                // anywhere else dismisses it instead of changing the process
                // list behind it.
                if overlay_open {
                    match &hit {
                        Some(Action::Sort(_))
                        | Some(Action::Theme(_))
                        | Some(Action::Signal(_))
                        | Some(Action::CloseOverlay)
                        | Some(Action::Quit)
                        | Some(Action::Help) => {}
                        _ => {
                            self.close_overlays();
                            return;
                        }
                    }
                }
                match hit {
                    Some(Action::SelectProcess(i)) => {
                        self.set_selected_index(i);
                        let pid = self.selected_pid.unwrap_or(0);
                        let now = Instant::now();
                        let double_click = self
                            .last_click
                            .map(|(t, last_pid)| {
                                pid == last_pid && now.duration_since(t).as_millis() < 400
                            })
                            .unwrap_or(false);
                        if double_click {
                            self.open_details();
                            self.last_click = None;
                        } else {
                            self.last_click = Some((now, pid));
                        }
                    }
                    Some(Action::Scroll(n)) => self.move_selection(n),
                    Some(Action::Sort(i)) => {
                        self.sort_choice = i;
                        self.apply_sort();
                    }
                    Some(Action::Theme(i)) => {
                        self.theme_choice = i;
                        crate::ui::set_theme_index(i);
                        self.theme_menu = false;
                        self.notify(format!("theme: {}", crate::ui::theme_name(i)), false);
                    }
                    Some(Action::Signal(i)) => {
                        self.signal_choice = i;
                        if let Some(pid) = self.kill_pid {
                            self.send_signal(pid);
                        }
                    }
                    Some(Action::CloseOverlay) => self.close_overlays(),
                    Some(Action::Quit) => self.running = false,
                    Some(Action::Interval(d)) => self.change_interval(d),
                    Some(Action::Help) => self.show_help = !self.show_help,
                    None => {}
                }
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                if self.sort_menu || self.theme_menu || self.kill_pid.is_some() || self.show_help {
                    return;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(pid: u32, name: &str, cpu: f64, mem: f64) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_string(),
            cmd: name.to_string(),
            user: "user".to_string(),
            state: 'S',
            threads: 1,
            cpu,
            mem,
            rss_kb: mem as u64,
            ..ProcessInfo::default()
        }
    }

    fn app_with_procs() -> App {
        let mut app = App::new().unwrap();
        app.procs = vec![
            proc(1, "a", 10.0, 1.0),
            proc(2, "firefox", 90.0, 2.0),
            proc(3, "c", 50.0, 99.0),
        ];
        app.selected_pid = Some(2);
        app.proc_selected = 1;
        app
    }

    #[test]
    fn selection_follows_process_when_sort_changes() {
        let mut app = app_with_procs();
        // Default: CPU descending -> firefox (90) is first.
        app.sort_processes();
        app.sync_selection();
        assert_eq!(app.proc_selected, 0);
        assert_eq!(app.selected_process().unwrap().pid, 2);

        // Switch to MEM descending -> c (99), firefox (2), a (1).
        app.proc_sort = SortKey::Mem;
        app.sort_processes();
        app.sync_selection();
        assert_eq!(app.proc_selected, 1);
        assert_eq!(app.selected_process().unwrap().pid, 2);

        // Reverse it -> a, firefox, c; firefox moved again.
        app.proc_reverse = false;
        app.sort_processes();
        app.sync_selection();
        assert_eq!(app.proc_selected, 1);
        assert_eq!(app.selected_process().unwrap().pid, 2);
    }

    #[test]
    fn selection_and_arrow_keys_work_after_search() {
        let mut app = app_with_procs();
        app.search = "fire".into();
        app.sync_selection();
        assert_eq!(app.visible_processes().len(), 1);
        assert_eq!(app.proc_selected, 0);
        assert_eq!(app.selected_process().unwrap().pid, 2);

        // Moving past the end must stay on the match, not an unrelated row.
        app.move_selection(1);
        assert_eq!(app.selected_process().unwrap().pid, 2);
        app.set_selected_index(0);
        assert_eq!(app.selected_pid, Some(2));

        // Clearing the filter restores the full list but keeps firefox selected.
        app.search.clear();
        app.sync_selection();
        assert_eq!(app.selected_process().unwrap().pid, 2);
    }

    #[test]
    fn selection_adopts_visible_row_when_process_is_filtered_out() {
        let mut app = app_with_procs();
        app.search = "zzz".into();
        app.sync_selection();
        assert!(app.selected_process().is_none());
        assert_eq!(app.proc_selected, 0);

        app.search = "a".into();
        app.sync_selection();
        assert_eq!(app.selected_process().unwrap().name, "a");
        app.move_selection(1);
        assert!(app.selected_process().is_some());
    }

    #[test]
    fn history_window_tracks_refresh_interval() {
        let mut app = app_with_procs();
        app.interval_ms = 1000;
        assert_eq!(app.history_window(), "-2m");
        app.interval_ms = 200;
        assert_eq!(app.history_window(), "-24s");
        app.interval_ms = 5000;
        assert_eq!(app.history_window(), "-10m");
    }
}
