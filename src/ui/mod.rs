pub mod dashboard;

use crate::app::{Action, App};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub panel: Color,
    pub panel_alt: Color,
    pub border: Color,
    pub border_dim: Color,
    pub text: Color,
    pub muted: Color,
    pub cpu: Color,
    pub gpu: Color,
    pub mem: Color,
    pub disk: Color,
    pub net_down: Color,
    pub net_up: Color,
    pub ok: Color,
    pub red: Color,
    pub blue: Color,
}

impl Palette {
    pub const fn cyan(&self) -> Color { self.gpu }
    pub const fn green(&self) -> Color { self.mem }
    pub const fn yellow(&self) -> Color { self.disk }
    pub const fn magenta(&self) -> Color { self.cpu }
    pub const fn gray(&self) -> Color { self.text }
    pub const fn dark(&self) -> Color { self.muted }
}

#[derive(Clone, Copy)]
pub struct ThemeDef {
    pub name: &'static str,
    pub p: Palette,
}

pub const THEMES: &[ThemeDef] = &[
    ThemeDef { name: "Default", p: Palette {
        bg: Color::Rgb(16, 18, 24), panel: Color::Rgb(24, 28, 36), panel_alt: Color::Rgb(30, 35, 45),
        border: Color::Rgb(70, 80, 96), border_dim: Color::Rgb(46, 54, 68), text: Color::Rgb(220, 226, 235), muted: Color::Rgb(140, 150, 165),
        cpu: Color::Rgb(139, 130, 255), gpu: Color::Rgb(90, 200, 230), mem: Color::Rgb(110, 210, 150), disk: Color::Rgb(240, 185, 90),
        net_down: Color::Rgb(90, 200, 230), net_up: Color::Rgb(139, 130, 255), ok: Color::Rgb(110, 210, 150), red: Color::Rgb(235, 110, 110), blue: Color::Rgb(100, 160, 255),
    }},
    ThemeDef { name: "Midnight", p: Palette {
        bg: Color::Rgb(14, 20, 30), panel: Color::Rgb(20, 28, 40), panel_alt: Color::Rgb(26, 36, 50),
        border: Color::Rgb(62, 86, 112), border_dim: Color::Rgb(42, 58, 78), text: Color::Rgb(210, 225, 240), muted: Color::Rgb(130, 150, 175),
        cpu: Color::Rgb(120, 170, 255), gpu: Color::Rgb(90, 210, 210), mem: Color::Rgb(120, 210, 170), disk: Color::Rgb(240, 190, 110),
        net_down: Color::Rgb(90, 210, 210), net_up: Color::Rgb(120, 170, 255), ok: Color::Rgb(120, 210, 170), red: Color::Rgb(230, 110, 120), blue: Color::Rgb(120, 170, 255),
    }},
    ThemeDef { name: "Nord", p: Palette {
        bg: Color::Rgb(46, 52, 64), panel: Color::Rgb(59, 66, 82), panel_alt: Color::Rgb(67, 76, 94),
        border: Color::Rgb(94, 110, 135), border_dim: Color::Rgb(76, 86, 106), text: Color::Rgb(229, 233, 240), muted: Color::Rgb(171, 185, 205),
        cpu: Color::Rgb(180, 142, 173), gpu: Color::Rgb(136, 192, 208), mem: Color::Rgb(163, 190, 140), disk: Color::Rgb(235, 203, 139),
        net_down: Color::Rgb(136, 192, 208), net_up: Color::Rgb(180, 142, 173), ok: Color::Rgb(163, 190, 140), red: Color::Rgb(191, 97, 106), blue: Color::Rgb(129, 161, 193),
    }},
    ThemeDef { name: "Gruvbox", p: Palette {
        bg: Color::Rgb(35, 34, 33), panel: Color::Rgb(45, 43, 41), panel_alt: Color::Rgb(55, 52, 48),
        border: Color::Rgb(110, 100, 90), border_dim: Color::Rgb(74, 68, 62), text: Color::Rgb(220, 205, 170), muted: Color::Rgb(160, 145, 125),
        cpu: Color::Rgb(210, 140, 160), gpu: Color::Rgb(140, 185, 170), mem: Color::Rgb(170, 185, 90), disk: Color::Rgb(235, 180, 85),
        net_down: Color::Rgb(140, 185, 170), net_up: Color::Rgb(210, 140, 160), ok: Color::Rgb(170, 185, 90), red: Color::Rgb(225, 90, 75), blue: Color::Rgb(130, 165, 175),
    }},
    ThemeDef { name: "Mono", p: Palette {
        bg: Color::Rgb(14, 16, 14), panel: Color::Rgb(20, 24, 20), panel_alt: Color::Rgb(26, 30, 26),
        border: Color::Rgb(70, 95, 70), border_dim: Color::Rgb(45, 62, 45), text: Color::Rgb(200, 220, 200), muted: Color::Rgb(130, 155, 130),
        cpu: Color::Rgb(140, 220, 140), gpu: Color::Rgb(120, 210, 180), mem: Color::Rgb(150, 230, 120), disk: Color::Rgb(210, 210, 120),
        net_down: Color::Rgb(120, 210, 180), net_up: Color::Rgb(140, 220, 140), ok: Color::Rgb(150, 230, 120), red: Color::Rgb(230, 120, 110), blue: Color::Rgb(130, 190, 170),
    }},
];

static THEME_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn theme_index() -> usize { THEME_INDEX.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_theme_index(i: usize) { THEME_INDEX.store(i.min(THEMES.len().saturating_sub(1)), std::sync::atomic::Ordering::Relaxed); }
pub fn theme_count() -> usize { THEMES.len() }
pub fn theme_name(i: usize) -> &'static str { THEMES.get(i).map(|t| t.name).unwrap_or("Unknown") }
pub fn theme() -> &'static Palette { &THEMES[theme_index()].p }

#[derive(Clone, Copy)]
pub struct GraphStyleDef {
    pub name: &'static str,
    pub marker: Marker,
}

pub const GRAPH_STYLES: &[GraphStyleDef] = &[
    GraphStyleDef { name: "Braille", marker: Marker::Braille },
    GraphStyleDef { name: "Block", marker: Marker::Block },
    GraphStyleDef { name: "Dot", marker: Marker::Dot },
    GraphStyleDef { name: "Bar", marker: Marker::Bar },
];

static GRAPH_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn graph_index() -> usize { GRAPH_INDEX.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_graph_index(i: usize) { GRAPH_INDEX.store(i.min(GRAPH_STYLES.len().saturating_sub(1)), std::sync::atomic::Ordering::Relaxed); }
pub fn graph_count() -> usize { GRAPH_STYLES.len() }
pub fn graph_name(i: usize) -> &'static str { GRAPH_STYLES.get(i).map(|g| g.name).unwrap_or("Unknown") }
pub fn graph_marker() -> Marker { GRAPH_STYLES[graph_index()].marker }

#[allow(non_snake_case)]
pub fn BG() -> Color { theme().bg }
#[allow(non_snake_case)]
pub fn PANEL() -> Color { theme().panel }
#[allow(non_snake_case)]
pub fn PANEL_ALT() -> Color { theme().panel_alt }
#[allow(non_snake_case)]
pub fn BORDER() -> Color { theme().border }
#[allow(non_snake_case)]
pub fn BORDER_DIM() -> Color { theme().border_dim }
#[allow(non_snake_case)]
pub fn TEXT() -> Color { theme().text }
#[allow(non_snake_case)]
pub fn MUTED() -> Color { theme().muted }
#[allow(non_snake_case)]
pub fn CPU_C() -> Color { theme().cpu }
#[allow(non_snake_case)]
pub fn GPU_C() -> Color { theme().gpu }
#[allow(non_snake_case)]
pub fn MEM_C() -> Color { theme().mem }
#[allow(non_snake_case)]
pub fn DISK_C() -> Color { theme().disk }
#[allow(non_snake_case)]
pub fn NET_DOWN_C() -> Color { theme().net_down }
#[allow(non_snake_case)]
pub fn NET_UP_C() -> Color { theme().net_up }
#[allow(non_snake_case)]
pub fn OK() -> Color { theme().ok }
#[allow(non_snake_case)]
pub fn CYAN() -> Color { theme().cyan() }
#[allow(non_snake_case)]
pub fn GREEN() -> Color { theme().green() }
#[allow(non_snake_case)]
pub fn YELLOW() -> Color { theme().yellow() }
#[allow(non_snake_case)]
pub fn RED() -> Color { theme().red }
#[allow(non_snake_case)]
pub fn MAGENTA() -> Color { theme().magenta() }
#[allow(non_snake_case)]
pub fn BLUE() -> Color { theme().blue }
#[allow(non_snake_case)]
pub fn GRAY() -> Color { theme().gray() }
#[allow(non_snake_case)]
pub fn DARK() -> Color { theme().dark() }

pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{:.0} {}", value, UNITS[unit])
    } else {
        format!("{:.1} {}", value, UNITS[unit])
    }
}

pub fn format_rate(bytes: f64) -> String {
    format!("{}/s", format_bytes(bytes))
}

pub fn border() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER()))
        .style(Style::default().bg(PANEL()))
}

pub fn panel_block(title: Line<'static>, accent: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent))
        .title(title)
        .style(Style::default().bg(PANEL()))
}

pub fn panel_title(label: &str, accent: Color) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {} ", label), Style::default().fg(accent).add_modifier(Modifier::BOLD)),
    ])
}

fn local_time_string() -> String {
    unsafe {
        let mut t: libc::time_t = 0;
        libc::time(&mut t as *mut libc::time_t);
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t as *const libc::time_t, &mut tm as *mut libc::tm);
        format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

pub fn render(f: &mut Frame, app: &mut App) {
    app.regions.clear();
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(BG())), area);
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .split(area);

    render_header(f, chunks[0], app);
    dashboard::render(f, chunks[1], app);
    render_footer(f, chunks[2], app);

    if app.show_help {
        render_help(f, area, app);
    }
    render_toast(f, area, app);
}

fn render_header(f: &mut Frame, area: Rect, app: &mut App) {
    let load = app.host.load();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER()))
        .style(Style::default().bg(PANEL()));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let title_line = Line::from(vec![
        Span::styled(
            " memtemp ",
            Style::default().fg(Color::Rgb(13, 17, 23)).bg(CYAN()).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled("host ", Style::default().fg(DARK())),
        Span::styled(app.host.hostname.clone(), Style::default().fg(GREEN()).add_modifier(Modifier::BOLD)),
        Span::raw("   "),
        Span::styled("up ", Style::default().fg(DARK())),
        Span::styled(app.host.uptime_string(), Style::default().fg(YELLOW())),
        Span::raw("   "),
        Span::styled("load ", Style::default().fg(DARK())),
        Span::styled(
            format!("{:.2}  {:.2}  {:.2}", load[0], load[1], load[2]),
            Style::default().fg(MAGENTA()),
        ),
    ]);

    let mut right: Vec<Span> = Vec::new();
    right.push(Span::styled(local_time_string(), Style::default().fg(TEXT()).add_modifier(Modifier::BOLD)));
    if let Some(bat) = app.battery.display() {
        let pct = app.battery.percent.unwrap_or(0);
        let status = app.battery.status.to_ascii_lowercase();
        let charging = status.contains("charging") && !status.contains("dis") && !status.contains("not");
        let color = if charging || pct >= 50 { GREEN() } else if pct >= 20 { YELLOW() } else { RED() };
        right.push(Span::raw("   "));
        right.push(Span::styled(bat, Style::default().fg(color).add_modifier(Modifier::BOLD)));
    }
    right.push(Span::raw(" "));

    f.render_widget(Paragraph::new(title_line).style(Style::default().bg(PANEL())), inner);
    f.render_widget(Paragraph::new(Line::from(right)).alignment(Alignment::Right).style(Style::default().bg(PANEL())), inner);
}

fn push_button<'a>(
    spans: &mut Vec<Span<'a>>,
    x: &mut u16,
    y: u16,
    label: &'a str,
    action: Action,
    color: Color,
    app: &mut App,
) {
    let text = format!(" {} ", label);
    spans.push(Span::styled(
        text.clone(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    ));
    app.register(Rect::new(*x, y, text.len() as u16, 1), action);
    *x += text.len() as u16;
}

fn render_footer(f: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(BORDER()))
        .style(Style::default().bg(PANEL()));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let hint = " q quit • j/k select • Enter details • / find • s sort • t theme • g graph • ^d kill • +/- speed • ? help ";
    let mut spans = vec![Span::styled(hint, Style::default().fg(DARK()))];
    let mut x = inner.x + 1 + hint.chars().count() as u16;
    let y = inner.y;
    push_button(&mut spans, &mut x, y, "-", Action::Interval(200), YELLOW(), app);
    let interval = format!(" {}ms ", app.interval_ms);
    spans.push(Span::styled(interval.clone(), Style::default().fg(GRAY())));
    x += interval.chars().count() as u16;
    push_button(&mut spans, &mut x, y, "+", Action::Interval(-200), YELLOW(), app);
    push_button(&mut spans, &mut x, y, "?", Action::Help, BLUE(), app);
    push_button(&mut spans, &mut x, y, "quit", Action::Quit, RED(), app);
    f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(PANEL())), inner);
}

fn render_help(f: &mut Frame, area: Rect, app: &App) {
    let width = area.width.min(78);
    let height = area.height.min(24);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let rect = Rect::new(x, y, width, height);
    f.render_widget(Clear, rect);
    let block = panel_block(Line::from(Span::styled(" Help ", Style::default().fg(CYAN()).add_modifier(Modifier::BOLD))), CYAN());
    f.render_widget(block, rect);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    let keys = [
        ("q / Esc", "Quit (or close menu / details / help)"),
        ("j / k / ↑ / ↓", "Move process selection"),
        ("PgUp / PgDn", "Move selection by 10"),
        ("Enter", "Open process details"),
        ("/", "Search processes (name, command, user, PID)"),
        ("s", "Open sort menu"),
        ("t", "Open theme menu"),
        ("g", "Cycle graph style (Braille/Block/Dot/Bar)"),
        ("R", "Reverse current sort order"),
        ("Ctrl+d / Delete", "Open signal menu for selected process"),
        ("r", "Refresh now"),
        ("+ / -", "Change refresh interval"),
        ("?", "Toggle this help"),
        ("Mouse", "Click rows/buttons, scroll process list, click menu items"),
    ];
    let mut lines: Vec<Line> = keys
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!(" {:<18}", k), Style::default().fg(YELLOW()).add_modifier(Modifier::BOLD)),
                Span::styled(*v, Style::default().fg(GRAY())),
            ])
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" System  ", Style::default().fg(DARK())),
        Span::styled(app.host.distro.clone(), Style::default().fg(GREEN())),
        Span::styled(format!("  •  kernel {}", app.host.kernel), Style::default().fg(DARK())),
    ]));
    f.render_widget(Paragraph::new(lines), inner);
}

fn render_toast(f: &mut Frame, area: Rect, app: &mut App) {
    let Some(msg) = &app.message else { return };
    let width = (msg.len() as u16 + 4).min(area.width.saturating_sub(2));
    if width < 4 {
        return;
    }
    let rect = Rect::new(
        area.x + area.width.saturating_sub(width + 1),
        area.y + area.height.saturating_sub(3),
        width,
        1,
    );
    let color = if app.message_error { RED() } else { GREEN() };
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {} ", msg),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )))
        .alignment(Alignment::Center)
        .style(Style::default().bg(PANEL())),
        rect,
    );
}
