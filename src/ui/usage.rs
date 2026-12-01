use crate::app::App;
use crate::ui::{border, format_bytes, CYAN, DARK, GRAY, GREEN, MAGENTA, YELLOW};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Row, Table};
use ratatui::Frame;

fn bar(ratio: f64, width: usize) -> String {
    let filled = (ratio.clamp(0.0, 1.0) * width as f64).round() as usize;
    let mut s = String::with_capacity(width);
    for i in 0..width {
        s.push(if i < filled { '█' } else { '░' });
    }
    s
}

fn usage_color(ratio: f64) -> ratatui::style::Color {
    if ratio > 0.9 { crate::ui::RED } else if ratio > 0.7 { YELLOW } else { GREEN }
}

pub fn render(f: &mut Frame, area: Rect, app: &mut App) {
    let main = Layout::vertical([Constraint::Percentage(46), Constraint::Percentage(54)]).split(area);
    let top = Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).split(main[0]);
    draw_cores(f, top[0], app);
    draw_memory(f, top[1], app);
    draw_mounts(f, main[1], app);
}

fn draw_cores(f: &mut Frame, area: Rect, app: &App) {
    let bar_width = area.width.saturating_sub(20).min(28) as usize;
    let lines: Vec<Line> = app
        .cpu
        .per_core
        .iter()
        .enumerate()
        .map(|(i, usage)| {
            let r = usage / 100.0;
            Line::from(vec![
                Span::styled(
                    format!(" CPU{:02} ", i),
                    Style::default().fg(GRAY),
                ),
                Span::styled(bar(r, bar_width), Style::default().fg(usage_color(r))),
                Span::styled(
                    format!(" {:>5.1}%", usage),
                    Style::default().fg(usage_color(r)).add_modifier(Modifier::BOLD),
                ),
            ])
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).block(border().title(format!(" CPU cores ({}) ", app.cpu.per_core.len()))),
        area,
    );
}

fn draw_memory(f: &mut Frame, area: Rect, app: &App) {
    let m = &app.mem;
    let bar_width = area.width.saturating_sub(14).min(24) as usize;
    let lines = vec![
        Line::from(vec![
            Span::styled("RAM  ", Style::default().fg(GRAY)),
            Span::styled(bar(m.used_ratio(), bar_width), Style::default().fg(usage_color(m.used_ratio()))),
            Span::styled(
                format!(" {:>5.1}%", m.used_ratio() * 100.0),
                Style::default().fg(usage_color(m.used_ratio())),
            ),
        ]),
        Line::from(vec![
            Span::styled("SWAP ", Style::default().fg(GRAY)),
            Span::styled(bar(m.swap_ratio(), bar_width), Style::default().fg(MAGENTA)),
            Span::styled(
                format!(" {:>5.1}%", m.swap_ratio() * 100.0),
                Style::default().fg(MAGENTA),
            ),
        ]),
        Line::from(vec![
            Span::styled("Total   ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.total_kb as f64 * 1024.0), Style::default().fg(CYAN)),
        ]),
        Line::from(vec![
            Span::styled("Used    ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.used_kb as f64 * 1024.0), Style::default().fg(GREEN)),
        ]),
        Line::from(vec![
            Span::styled("Free    ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.free_kb as f64 * 1024.0), Style::default().fg(GRAY)),
        ]),
        Line::from(vec![
            Span::styled("Buffers ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.buffers_kb as f64 * 1024.0), Style::default().fg(YELLOW)),
        ]),
        Line::from(vec![
            Span::styled("Cached  ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.cached_kb as f64 * 1024.0), Style::default().fg(YELLOW)),
        ]),
    ];
    let available = area.height.saturating_sub(2) as usize;
    f.render_widget(
        Paragraph::new(lines.into_iter().take(available).collect::<Vec<_>>())
            .block(border().title(" Memory detail ")),
        area,
    );
}

fn draw_mounts(f: &mut Frame, area: Rect, app: &App) {
    let rows: Vec<Row> = app
        .mounts
        .iter()
        .map(|m| {
            let r = m.use_ratio();
            Row::new(vec![
                truncate(&m.mount_point, 24),
                truncate(&m.device, 18),
                format_bytes(m.total as f64),
                format_bytes(m.used as f64),
                format_bytes(m.free as f64),
                format!("{:.0}%", r * 100.0),
                bar(r, 10),
                m.fs_type.clone(),
            ])
        })
        .collect();
    let header = Row::new(vec!["MOUNT", "DEVICE", "SIZE", "USED", "FREE", "USE%", "", "TYPE"])
        .style(Style::default().fg(DARK).add_modifier(Modifier::BOLD))
        .bottom_margin(0);
    let widths = [
        Constraint::Percentage(25),
        Constraint::Percentage(18),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(10),
        Constraint::Length(6),
        Constraint::Length(11),
        Constraint::Length(9),
    ];
    let table = Table::new(rows, widths)
        .header(header)
        .block(border().title(" Filesystems "));
    f.render_widget(table, area);
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}
