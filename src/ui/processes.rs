use crate::app::{Action, App, SIGNALS, SortKey};
use crate::ui::{border, format_bytes, CYAN, DARK, GRAY, GREEN, RED, YELLOW};
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table};
use ratatui::Frame;

pub fn render(f: &mut Frame, area: Rect, app: &mut App) {
    let show_search = app.searching || !app.search.is_empty();
    let chunks = if show_search {
        Layout::vertical([Constraint::Length(3), Constraint::Min(0)]).split(area)
    } else {
        Layout::vertical([Constraint::Min(0)]).split(area)
    };
    let search_area = if show_search { Some(chunks[0]) } else { None };
    let table_area = if show_search { chunks[1] } else { chunks[0] };

    if let Some(a) = search_area {
        draw_search(f, a, app);
    }
    draw_table(f, table_area, app);

    if app.sort_menu {
        draw_sort_menu(f, area, app);
    }
    if let Some(pid) = app.kill_pid {
        draw_kill_menu(f, area, pid, app);
    }
}

fn draw_search(f: &mut Frame, area: Rect, app: &mut App) {
    let text = if app.searching {
        format!("{}_", app.search)
    } else {
        app.search.clone()
    };
    let title = format!(" Search (Esc to close) ");
    let p = Paragraph::new(Line::from(vec![
        Span::styled("> ", Style::default().fg(CYAN)),
        Span::styled(text, Style::default().fg(GREEN).add_modifier(Modifier::BOLD)),
    ]))
    .block(border().title(title));
    f.render_widget(p, area);
}

fn state_color(state: char) -> ratatui::style::Color {
    match state {
        'R' => GREEN,
        'S' => CYAN,
        'D' => RED,
        'Z' => YELLOW,
        'T' => RED,
        _ => GRAY,
    }
}

fn draw_table(f: &mut Frame, area: Rect, app: &mut App) {
    app.register(area, Action::Scroll(0));

    let visible: Vec<usize> = app.visible_processes().into_iter().map(|(i, _)| i).collect();
    let inner_height = area.height.saturating_sub(3) as usize;
    let len = visible.len();
    let selected = app.proc_selected;
    let start = selected
        .saturating_sub(inner_height / 2)
        .min(len.saturating_sub(inner_height));
    let end = (start + inner_height).min(len);

    let mut row_regions = Vec::new();
    let rows: Vec<Row> = visible[start..end]
        .iter()
        .enumerate()
        .map(|(offset, index)| {
            let p = &app.procs[*index];
            let is_selected = *index == selected;
            let style = if is_selected {
                Style::default().bg(CYAN).fg(ratatui::style::Color::Black)
            } else {
                Style::default()
            };
            let row = Row::new(vec![
                Cell::from(p.pid.to_string()),
                Cell::from(p.user.clone()),
                Cell::from(p.state.to_string()).style(Style::default().fg(if is_selected {
                    ratatui::style::Color::Black
                } else {
                    state_color(p.state)
                })),
                Cell::from(format!("{:.1}", p.cpu)),
                Cell::from(format!("{:.1}", p.mem)),
                Cell::from(format_bytes(p.rss_kb as f64 * 1024.0)),
                Cell::from(p.threads.to_string()),
                Cell::from(p.name.clone()),
            ])
            .style(style);

            row_regions.push((
                Rect::new(
                    area.x + 1,
                    area.y + 2 + offset as u16,
                    area.width.saturating_sub(2),
                    1,
                ),
                *index,
            ));
            row
        })
        .collect();
    for (rect, index) in row_regions {
        app.register(rect, Action::SelectProcess(index));
    }

    let title = format!(
        " Processes  {} ({}/{}) sorted by {} ",
        if app.proc_reverse { "▼" } else { "▲" },
        len,
        app.procs.len(),
        app.proc_sort.label()
    );
    let header = Row::new(vec!["PID", "USER", "S", "CPU%", "MEM%", "RSS", "THR", "COMMAND"])
        .style(Style::default().fg(DARK).add_modifier(Modifier::BOLD))
        .bottom_margin(0);
    let widths = [
        Constraint::Length(7),
        Constraint::Length(11),
        Constraint::Length(3),
        Constraint::Length(7),
        Constraint::Length(7),
        Constraint::Length(9),
        Constraint::Length(5),
        Constraint::Min(10),
    ];
    let search_button = Line::from(Span::styled(
        " / find ",
        Style::default().fg(CYAN).add_modifier(Modifier::BOLD),
    ));
    let table = Table::new(rows, widths)
        .header(header)
        .block(border().title(title).title_bottom(search_button))
        .column_spacing(1);
    f.render_widget(table, area);
    app.register(
        Rect::new(area.right().saturating_sub(10), area.bottom().saturating_sub(1), 8, 1),
        Action::SearchFocus,
    );
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width.saturating_sub(2));
    let h = height.min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    )
}

fn draw_sort_menu(f: &mut Frame, area: Rect, app: &mut App) {
    let rect = centered(area, 38, 12);
    f.render_widget(Clear, rect);
    f.render_widget(
        Block::default()
            .title(" Sort by ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(CYAN))
            .style(Style::default().bg(ratatui::style::Color::Black)),
        rect,
    );
    app.register(rect, Action::CloseOverlay);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    for (i, key) in SortKey::all().iter().enumerate() {
        let selected = i == app.sort_choice;
        let label = format!(" {}  {} {}", i + 1, key.label(), if selected { "  ◄" } else { "" });
        let style = if selected {
            Style::default().bg(CYAN).fg(ratatui::style::Color::Black).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(GRAY)
        };
        let item_rect = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        app.register(item_rect, Action::Sort(i));
        f.render_widget(Paragraph::new(Line::from(Span::styled(label, style))), item_rect);
    }
    let hint = Rect::new(inner.x, rect.y + rect.height.saturating_sub(2), inner.width, 1);
    f.render_widget(
        Paragraph::new(" j/k or click  •  Enter apply  •  Esc cancel")
            .style(Style::default().fg(DARK))
            .alignment(Alignment::Center),
        hint,
    );
}

fn draw_kill_menu(f: &mut Frame, area: Rect, pid: u32, app: &mut App) {
    let proc = app.procs.iter().find(|p| p.pid == pid);
    let name = proc
        .map(|p| format!("{}, parent {}", p.name, p.ppid))
        .unwrap_or_default();
    let rect = centered(area, 52, 14);
    f.render_widget(Clear, rect);
    f.render_widget(
        Block::default()
            .title(format!(" Signal for PID {} ({}) ", pid, name))
            .borders(Borders::ALL)
            .border_style(Style::default().fg(RED))
            .style(Style::default().bg(ratatui::style::Color::Black)),
        rect,
    );
    app.register(rect, Action::CloseOverlay);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(3));
    for (i, (name, sig)) in SIGNALS.iter().enumerate() {
        let selected = i == app.signal_choice;
        let color = if *sig == 9 || *sig == 19 { RED } else { YELLOW };
        let label = format!(" {}  SIG{:<6} ({}) {}", i + 1, name, sig, if selected { " ◄" } else { "" });
        let style = if selected {
            Style::default().bg(color).fg(ratatui::style::Color::Black).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(GRAY)
        };
        let item_rect = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        app.register(item_rect, Action::Signal(i));
        f.render_widget(Paragraph::new(Line::from(Span::styled(label, style))), item_rect);
    }
    let hint = Rect::new(inner.x, rect.y + rect.height.saturating_sub(2), inner.width, 1);
    f.render_widget(
        Paragraph::new(" j/k or click  •  Enter send  •  Esc cancel")
            .style(Style::default().fg(DARK))
            .alignment(Alignment::Center),
        hint,
    );
}
