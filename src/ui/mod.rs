pub mod dashboard;
pub mod overview;
pub mod processes;
pub mod temperature;
pub mod usage;

use crate::app::{Action, App, Dashboard};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use ratatui::Frame;

pub const BG: Color = Color::Rgb(11, 13, 18);
pub const PANEL: Color = Color::Rgb(17, 20, 28);
pub const BORDER: Color = Color::Rgb(52, 48, 68);
pub const TEXT: Color = Color::Rgb(226, 232, 240);
pub const MUTED: Color = Color::Rgb(148, 163, 184);

pub const CPU_C: Color = Color::Rgb(168, 85, 247);
pub const GPU_C: Color = Color::Rgb(34, 211, 238);
pub const MEM_C: Color = Color::Rgb(52, 211, 153);
pub const DISK_C: Color = Color::Rgb(245, 158, 11);
pub const NET_DOWN_C: Color = Color::Rgb(34, 211, 238);
pub const NET_UP_C: Color = Color::Rgb(168, 85, 247);
pub const OK: Color = Color::Rgb(34, 197, 94);

pub const CYAN: Color = GPU_C;
pub const GREEN: Color = MEM_C;
pub const YELLOW: Color = DISK_C;
pub const RED: Color = Color::Rgb(239, 68, 68);
pub const MAGENTA: Color = CPU_C;
pub const BLUE: Color = Color::Rgb(96, 165, 250);
pub const GRAY: Color = TEXT;
pub const DARK: Color = MUTED;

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
        .border_style(Style::default().fg(BORDER))
        .style(Style::default().bg(PANEL))
}

pub fn render(f: &mut Frame, app: &mut App) {
    app.regions.clear();
    let area = f.area();
    f.render_widget(Block::default().style(Style::default().bg(BG)), area);
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);

    render_header(f, chunks[0], app);
    dashboard::render(f, chunks[2], app);
    render_footer(f, chunks[3], app);

    if app.show_help {
        render_help(f, area, app);
    }
    render_toast(f, area, app);
}

fn render_header(f: &mut Frame, area: Rect, app: &mut App) {
    let load = app.host.load();
    let title_line = Line::from(vec![
        Span::styled(
            "  memtemp  ",
            Style::default().fg(Color::Rgb(16, 18, 24)).bg(CYAN).add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled("host ", Style::default().fg(DARK)),
        Span::styled(app.host.hostname.clone(), Style::default().fg(GREEN).add_modifier(Modifier::BOLD)),
        Span::raw("    "),
        Span::styled("up ", Style::default().fg(DARK)),
        Span::styled(app.host.uptime_string(), Style::default().fg(YELLOW)),
        Span::raw("    "),
        Span::styled("load ", Style::default().fg(DARK)),
        Span::styled(
            format!("{:.2}  {:.2}  {:.2}", load[0], load[1], load[2]),
            Style::default().fg(MAGENTA),
        ),
    ]);
    f.render_widget(Paragraph::new(title_line).style(Style::default().bg(BG)), area);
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
    let hint = " q quit | j/k select | Enter details | / find | s sort | Ctrl+d kill | + / - speed | ? help ";
    let mut spans = vec![Span::styled(hint, Style::default().fg(DARK))];
    let mut x = area.x + 1 + hint.len() as u16;
    push_button(&mut spans, &mut x, area.y, "-", Action::Interval(200), YELLOW, app);
    let interval = format!(" {}ms ", app.interval_ms);
    spans.push(Span::styled(interval.clone(), Style::default().fg(GRAY)));
    x += interval.len() as u16;
    push_button(&mut spans, &mut x, area.y, "+", Action::Interval(-200), YELLOW, app);
    push_button(&mut spans, &mut x, area.y, "?", Action::Help, BLUE, app);
    push_button(&mut spans, &mut x, area.y, "quit", Action::Quit, RED, app);
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_help(f: &mut Frame, area: Rect, app: &App) {
    let width = area.width.min(74);
    let height = area.height.min(26);
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let rect = Rect::new(x, y, width, height);
    f.render_widget(Clear, rect);
    let block = Block::default()
        .title(" memtemp help ")
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(CYAN))
        .style(Style::default().bg(PANEL));
    f.render_widget(block, rect);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    let keys = [
        ("q / Esc", "Quit (or close a menu)"),
        ("1 2 3 4", "Jump to Overview / Processes / Temperature / Usage"),
        ("Tab / Shift+Tab", "Cycle dashboards"),
        ("Mouse", "Click a tab, click a process, scroll to move, click menu items"),
        ("j / k / ↑ / ↓", "Move process selection"),
        ("PgUp / PgDn", "Move 10 processes"),
        ("/", "Search processes (name, command, user, PID)"),
        ("s", "Open sort menu"),
        ("R", "Reverse current sort"),
        ("Ctrl+d / Delete", "Send a signal to the selected process"),
        ("r", "Force an immediate refresh"),
        ("+ / -", "Change refresh interval"),
        ("?", "Toggle this help"),
    ];
    let mut lines: Vec<Line> = keys
        .iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!(" {:<18}", k), Style::default().fg(YELLOW).add_modifier(Modifier::BOLD)),
                Span::styled(*v, Style::default().fg(GRAY)),
            ])
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!(" {}" , app.host.distro),
        Style::default().fg(GREEN),
    )));
    lines.push(Line::from(Span::styled(
        format!(" Linux kernel {}", app.host.kernel),
        Style::default().fg(DARK),
    )));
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
    let color = if app.message_error { RED } else { GREEN };
    f.render_widget(Clear, rect);
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            format!(" {} ", msg),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )))
        .alignment(Alignment::Center)
        .style(Style::default().bg(PANEL)),
        rect,
    );
}
