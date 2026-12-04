use crate::app::{Action, App, SIGNALS, SortKey};
use crate::ui::{format_bytes, format_rate, panel_block, theme_count, theme_index, theme_name, BLUE, BORDER_DIM, CPU_C, DARK, DISK_C, GPU_C, GRAY, GREEN, MEM_C, MUTED, NET_DOWN_C, NET_UP_C, PANEL, RED, TEXT, YELLOW};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Chart, Clear, Dataset, GraphType, Paragraph, Row, Table, Wrap,
};
use ratatui::Frame;

pub fn render(f: &mut Frame, area: Rect, app: &mut App) {
    let padded = area.inner(ratatui::layout::Margin { horizontal: 1, vertical: 0 });
    let cols = Layout::horizontal([
        Constraint::Ratio(2, 3),
        Constraint::Length(1),
        Constraint::Ratio(1, 3),
    ])
    .split(padded);
    let left = cols[0];
    let right = cols[2];

    let left_rows = Layout::vertical([
        Constraint::Percentage(30),
        Constraint::Length(1),
        Constraint::Percentage(14),
        Constraint::Length(1),
        Constraint::Percentage(16),
        Constraint::Length(1),
        Constraint::Percentage(18),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .split(left);

    draw_cpu(f, left_rows[0], app);
    draw_gpu(f, left_rows[2], app);
    draw_memory(f, left_rows[4], app);
    draw_disk(f, left_rows[6], app);
    draw_network(f, left_rows[8], app);
    draw_processes(f, right, app);

    if app.sort_menu {
        draw_sort_menu(f, area, app);
    }
    if app.theme_menu {
        draw_theme_menu(f, area, app);
    }
    if let Some(pid) = app.kill_pid {
        draw_kill_menu(f, area, pid, app);
    }
    if app.detail.is_some() {
        draw_detail(f, area, app);
    }
}

fn usage_color(r: f64) -> Color {
    if r >= 0.9 { RED() } else if r >= 0.7 { YELLOW() } else { GREEN() }
}

fn bar(ratio: f64, width: usize) -> String {
    let filled = (ratio.clamp(0.0, 1.0) * width as f64).round() as usize;
    let mut s = String::with_capacity(width);
    for i in 0..width {
        s.push(if i < filled { '█' } else { '░' });
    }
    s
}

fn draw_cpu(f: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::horizontal([Constraint::Percentage(60), Constraint::Length(1), Constraint::Percentage(40)]).split(area);
    let points = app.hist_cpu.points();
    let datasets = vec![Dataset::default()
        .marker(crate::ui::graph_marker())
        .graph_type(GraphType::Line)
        .style(Style::default().fg(CPU_C()))
        .data(&points)];
    let cpu_temp = app.temps.iter().filter(|t| {
        let n = t.name.to_lowercase();
        n.contains("cpu") || n.contains("tctl") || n.contains("core") || n.contains("package")
    }).map(|t| t.temp).fold(f64::NEG_INFINITY, f64::max);
    let temp_str = if cpu_temp.is_finite() { format!("  {}°C", cpu_temp as i32) } else { String::new() };
    let title = Line::from(vec![
        Span::styled(" CPU ", Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {} ", app.host.cpu_model), Style::default().fg(TEXT())),
        Span::styled(format!(" {:.1}% ", app.cpu.total), Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD)),
        Span::styled(format!("{}MHz{}", app.cpu.freq_mhz, temp_str), Style::default().fg(MUTED())),
    ]);
    let chart = Chart::new(datasets)
        .block(panel_block(title, CPU_C()))
        .style(Style::default().bg(PANEL()))
        .x_axis(Axis::default().bounds([0.0, points.len().max(2) as f64]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled(app.history_window(), Style::default().fg(MUTED())), Span::styled("now", Style::default().fg(MUTED()))]))
        .y_axis(Axis::default().bounds([0.0, 100.0]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled("0", Style::default().fg(MUTED())), Span::styled("50", Style::default().fg(MUTED())), Span::styled("100", Style::default().fg(MUTED()))]));
    f.render_widget(chart, chunks[0]);

    let bar_w = chunks[2].width.saturating_sub(16).min(20) as usize;
    let lines: Vec<Line> = app.cpu.per_core.iter().enumerate().map(|(i, u)| {
        let r = *u / 100.0;
        let c = usage_color(r);
        Line::from(vec![
            Span::styled(format!(" C{:02} ", i), Style::default().fg(MUTED())),
            Span::styled(bar(r, bar_w), Style::default().fg(c)),
            Span::styled(format!(" {:>3.0}%", u), Style::default().fg(c)),
        ])
    }).collect();
    f.render_widget(Paragraph::new(lines).block(panel_block(Line::from(Span::styled(" Cores ", Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD))), CPU_C())), chunks[2]);
}

fn draw_gpu(f: &mut Frame, area: Rect, app: &App) {
    if app.gpus.is_empty() {
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" No GPU detected ", Style::default().fg(MUTED())),
                Span::styled("(checked /sys/class/drm and nvidia-smi)", Style::default().fg(DARK())),
            ]))
                .style(Style::default().bg(PANEL()))
                .block(panel_block(Line::from(Span::styled(" GPU ", Style::default().fg(GPU_C()).add_modifier(Modifier::BOLD))), GPU_C())),
            area,
        );
        return;
    }
    let chunks = Layout::horizontal(
        app.gpus.iter().map(|_| Constraint::Ratio(1, app.gpus.len() as u32)).collect::<Vec<_>>()
    ).split(area);
    for (i, gpu) in app.gpus.iter().enumerate() {
        let display_name = if gpu.name.to_ascii_lowercase().starts_with(&gpu.vendor.to_ascii_lowercase()) {
            gpu.name.clone()
        } else {
            format!("{} {}", gpu.vendor, gpu.name)
        };
        let mut lines = vec![
            Line::from(vec![
                Span::styled(display_name, Style::default().fg(TEXT())),
            ]),
        ];
        if gpu.vram_total > 0 {
            let ratio = if gpu.vram_total > 0 { gpu.vram_used as f64 / gpu.vram_total as f64 } else { 0.0 };
            let w = chunks[i].width.saturating_sub(22).min(26) as usize;
            lines.push(Line::from(vec![
                Span::styled(" VRAM ", Style::default().fg(MUTED())),
                Span::styled(bar(ratio, w), Style::default().fg(GPU_C())),
                Span::styled(format!(" {}/{}", format_bytes(gpu.vram_used as f64), format_bytes(gpu.vram_total as f64)), Style::default().fg(TEXT())),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(" VRAM ", Style::default().fg(MUTED())),
                Span::styled("N/A", Style::default().fg(DARK())),
            ]));
        }
        if let Some(busy) = gpu.busy_pct {
            let r = busy / 100.0;
            let w = chunks[i].width.saturating_sub(22).min(26) as usize;
            lines.push(Line::from(vec![
                Span::styled(" BUSY ", Style::default().fg(MUTED())),
                Span::styled(bar(r, w), Style::default().fg(usage_color(r))),
                Span::styled(format!(" {:>3.0}%", busy), Style::default().fg(usage_color(r))),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(" BUSY ", Style::default().fg(MUTED())),
                Span::styled("N/A", Style::default().fg(DARK())),
            ]));
        }
        f.render_widget(Paragraph::new(lines).block(panel_block(Line::from(Span::styled(format!(" GPU {} ", i + 1), Style::default().fg(GPU_C()).add_modifier(Modifier::BOLD))), GPU_C())), chunks[i]);
    }
}

fn draw_memory(f: &mut Frame, area: Rect, app: &App) {
    let m = &app.mem;
    let total = m.total_kb.max(1) as f64;
    let used = m.used_kb as f64;
    let buf = m.buffers_kb as f64;
    let cache = m.cached_kb as f64;
    let free = m.free_kb as f64;
    let w = area.width.saturating_sub(14).max(10) as usize;
    // Stacked bar: used | buffers | cached | free
    let seg = |kb: f64| -> usize { ((kb / total) * w as f64).round() as usize };
    let u = seg(used);
    let b = seg(buf);
    let c = seg(cache);
    let fz = w.saturating_sub(u + b + c);
    let mut bar_spans = Vec::new();
    bar_spans.push(Span::styled("█".repeat(u), Style::default().fg(MEM_C())));
    bar_spans.push(Span::styled("█".repeat(b), Style::default().fg(DISK_C())));
    bar_spans.push(Span::styled("█".repeat(c), Style::default().fg(BLUE())));
    bar_spans.push(Span::styled("░".repeat(fz), Style::default().fg(BORDER_DIM())));

    let swap_w = w;
    let sr = m.swap_ratio();
    let lines = vec![
        Line::from(vec![
            Span::styled(" RAM  ", Style::default().fg(MUTED())),
        ].into_iter().chain(bar_spans).chain(vec![
            Span::styled(format!(" {:>5.1}%", m.used_ratio() * 100.0), Style::default().fg(MEM_C()).add_modifier(Modifier::BOLD)),
        ]).collect::<Vec<_>>()),
        Line::from(vec![
            Span::styled("      ", Style::default().fg(DARK())),
            Span::styled("■ used ", Style::default().fg(MEM_C())),
            Span::styled(format!("{}  ", format_bytes(used * 1024.0)), Style::default().fg(TEXT())),
            Span::styled("■ buf ", Style::default().fg(DISK_C())),
            Span::styled(format!("{}  ", format_bytes(buf * 1024.0)), Style::default().fg(TEXT())),
            Span::styled("■ cache ", Style::default().fg(BLUE())),
            Span::styled(format!("{}  ", format_bytes(cache * 1024.0)), Style::default().fg(TEXT())),
            Span::styled("■ free ", Style::default().fg(MUTED())),
            Span::styled(format!("{}", format_bytes(free * 1024.0)), Style::default().fg(TEXT())),
        ]),
        Line::from(vec![
            Span::styled(" SWAP ", Style::default().fg(MUTED())),
            Span::styled(bar(sr, swap_w), Style::default().fg(CPU_C())),
            Span::styled(format!(" {:>5.1}%  {}/{}", sr * 100.0, format_bytes(m.swap_used_kb as f64 * 1024.0), format_bytes(m.swap_total_kb as f64 * 1024.0)), Style::default().fg(MUTED())),
        ]),
    ];
    f.render_widget(Paragraph::new(lines).block(panel_block(Line::from(vec![
        Span::styled(" Memory ", Style::default().fg(MEM_C()).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {} / {} ", format_bytes(m.used_kb as f64 * 1024.0), format_bytes(m.total_kb as f64 * 1024.0)), Style::default().fg(MUTED())),
    ]), MEM_C())), area);
}

fn draw_disk(f: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::horizontal([Constraint::Percentage(55), Constraint::Percentage(45)]).split(area);
    let read = app.hist_disk_read.points();
    let write = app.hist_disk_write.points();
    let max = app.hist_disk_read.max().max(app.hist_disk_write.max()).max(1024.0) * 1.15;
    let datasets = vec![
        Dataset::default().name("read").marker(crate::ui::graph_marker()).graph_type(GraphType::Line).style(Style::default().fg(MEM_C())).data(&read),
        Dataset::default().name("write").marker(crate::ui::graph_marker()).graph_type(GraphType::Line).style(Style::default().fg(DISK_C())).data(&write),
    ];
    let total_r: f64 = app.disks.iter().map(|d| d.read_rate).sum();
    let total_w: f64 = app.disks.iter().map(|d| d.write_rate).sum();
    let chart = Chart::new(datasets)
        .block(panel_block(Line::from(vec![
            Span::styled(" Disk I/O ", Style::default().fg(DISK_C()).add_modifier(Modifier::BOLD)),
            Span::styled(" R ", Style::default().fg(MEM_C())),
            Span::styled(format_rate(total_r), Style::default().fg(TEXT())),
            Span::styled("  W ", Style::default().fg(DISK_C())),
            Span::styled(format_rate(total_w), Style::default().fg(TEXT())),
        ]), DISK_C()))
        .style(Style::default().bg(PANEL()))
        .x_axis(Axis::default().bounds([0.0, read.len().max(2) as f64]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled(app.history_window(), Style::default().fg(MUTED())), Span::styled("now", Style::default().fg(MUTED()))]))
        .y_axis(Axis::default().bounds([0.0, max]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled("0", Style::default().fg(MUTED())), Span::styled(format_bytes(max / 2.0), Style::default().fg(MUTED())), Span::styled(format_bytes(max), Style::default().fg(MUTED()))]));
    f.render_widget(chart, chunks[0]);

    let rows: Vec<Row> = app.mounts.iter().take(6).map(|m| {
        let r = m.use_ratio();
        let c = usage_color(r);
        Row::new(vec![
            Span::styled(truncate(&m.mount_point, 14), Style::default().fg(TEXT())),
            Span::styled(format!("{:.0}%", r * 100.0), Style::default().fg(c)),
            Span::styled(format!("{}/{}", format_bytes(m.used as f64), format_bytes(m.total as f64)), Style::default().fg(MUTED())),
        ])
    }).collect();
    let table = Table::new(rows, [Constraint::Min(8), Constraint::Length(5), Constraint::Min(12)])
        .block(panel_block(Line::from(Span::styled(" Mounts ", Style::default().fg(DISK_C()).add_modifier(Modifier::BOLD))), DISK_C()))
        .column_spacing(1);
    f.render_widget(table, chunks[1]);
}

fn draw_network(f: &mut Frame, area: Rect, app: &App) {
    let rx = app.hist_net_rx.points();
    let tx = app.hist_net_tx.points();
    let max = app.hist_net_rx.max().max(app.hist_net_tx.max()).max(1024.0) * 1.15;
    let datasets = vec![
        Dataset::default().name("down").marker(crate::ui::graph_marker()).graph_type(GraphType::Line).style(Style::default().fg(NET_DOWN_C())).data(&rx),
        Dataset::default().name("up").marker(crate::ui::graph_marker()).graph_type(GraphType::Line).style(Style::default().fg(NET_UP_C())).data(&tx),
    ];
    let mut legend = vec![
        Span::styled(" ↓ ", Style::default().fg(NET_DOWN_C())),
        Span::styled(format_rate(app.net.rx_rate), Style::default().fg(TEXT())),
        Span::raw("   "),
        Span::styled("↑ ", Style::default().fg(NET_UP_C())),
        Span::styled(format_rate(app.net.tx_rate), Style::default().fg(TEXT())),
    ];
    for iface in app.net.ifaces.iter().filter(|i| i.name != "lo").take(2) {
        legend.push(Span::raw("   "));
        legend.push(Span::styled(iface.name.clone(), Style::default().fg(MUTED())));
        legend.push(Span::styled(format!(" ↓{} ↑{}", format_rate(iface.rx_rate), format_rate(iface.tx_rate)), Style::default().fg(MUTED())));
    }
    let chart = Chart::new(datasets)
        .block(panel_block(Line::from(Span::styled(" Network ", Style::default().fg(NET_DOWN_C()).add_modifier(Modifier::BOLD))), NET_DOWN_C()).title_bottom(Line::from(legend)))
        .style(Style::default().bg(PANEL()))
        .x_axis(Axis::default().bounds([0.0, rx.len().max(2) as f64]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled(app.history_window(), Style::default().fg(MUTED())), Span::styled("now", Style::default().fg(MUTED()))]))
        .y_axis(Axis::default().bounds([0.0, max]).style(Style::default().fg(BORDER_DIM())).labels(vec![Span::styled("0", Style::default().fg(MUTED())), Span::styled(format_bytes(max / 2.0), Style::default().fg(MUTED())), Span::styled(format_bytes(max), Style::default().fg(MUTED()))]));
    f.render_widget(chart, area);
}

fn draw_processes(f: &mut Frame, area: Rect, app: &mut App) {
    app.register(area, Action::Scroll(0));
    let visible: Vec<usize> = app.visible_processes().into_iter().map(|(i, _)| i).collect();
    let inner_h = area.height.saturating_sub(4) as usize;
    let len = visible.len();
    let sel = app.proc_selected;
    let start = sel.saturating_sub(inner_h / 2).min(len.saturating_sub(inner_h));
    let end = (start + inner_h).min(len);

    let mut regions = Vec::new();
    let rows: Vec<Row> = visible[start..end].iter().enumerate().map(|(offset, idx)| {
        let visible_index = start + offset;
        let p = &app.procs[*idx];
        let selected = visible_index == sel;
        let style = if selected { Style::default().bg(CPU_C()).fg(Color::Rgb(11, 13, 18)).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT()) };
        let name_w = area.width.saturating_sub(26) as usize;
        let name = truncate(&p.name, name_w.max(8));
        regions.push((Rect::new(area.x + 1, area.y + 3 + offset as u16, area.width.saturating_sub(2), 1), visible_index));
        Row::new(vec![
            cell_span(format!(" {}", p.pid), style),
            cell_span(format!("{:>4.0}", p.cpu), if selected { style } else { Style::default().fg(usage_color(p.cpu / 100.0)) }),
            cell_span(format!("{:>4.0}", p.mem), if selected { style } else { Style::default().fg(usage_color(p.mem / 100.0)) }),
            cell_span(name, style),
        ]).style(style)
    }).collect();
    for (r, idx) in regions { app.register(r, Action::SelectProcess(idx)); }

    let search_info = if app.searching || !app.search.is_empty() {
        format!(" /{} ", app.search)
    } else {
        String::new()
    };
    let title = Line::from(vec![
        Span::styled(" Processes ", Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD)),
        Span::styled(format!("{}/{} ", len, app.procs.len()), Style::default().fg(MUTED())),
        Span::styled(format!("{}{}", app.proc_sort.label(), search_info), Style::default().fg(TEXT())),
    ]);
    let header = Row::new(vec![" PID", "CPU%", "MEM%", "NAME"]).style(Style::default().fg(MUTED()).add_modifier(Modifier::BOLD)).bottom_margin(0);
    let bottom = if app.searching {
        Line::from(vec![Span::styled(" typing…  Esc/Enter close ", Style::default().fg(DISK_C()).add_modifier(Modifier::BOLD))])
    } else {
        Line::from(vec![
            Span::styled(" Enter ", Style::default().fg(TEXT())),
            Span::styled("details  ", Style::default().fg(MUTED())),
            Span::styled("/ ", Style::default().fg(TEXT())),
            Span::styled("find  ", Style::default().fg(MUTED())),
            Span::styled("s ", Style::default().fg(TEXT())),
            Span::styled("sort  ", Style::default().fg(MUTED())),
            Span::styled("^d ", Style::default().fg(TEXT())),
            Span::styled("kill ", Style::default().fg(MUTED())),
        ])
    };
    let table = Table::new(rows, [Constraint::Length(7), Constraint::Length(6), Constraint::Length(6), Constraint::Min(8)])
        .header(header)
        .block(panel_block(title, CPU_C()).title_bottom(bottom))
        .column_spacing(2);
    f.render_widget(table, area);
}

fn cell_span(text: String, style: Style) -> ratatui::widgets::Cell<'static> {
    ratatui::widgets::Cell::from(text).style(style)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>()) }
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2));
    let h = h.min(area.height.saturating_sub(2));
    Rect::new(area.x + (area.width.saturating_sub(w)) / 2, area.y + (area.height.saturating_sub(h)) / 2, w, h)
}

fn draw_sort_menu(f: &mut Frame, area: Rect, app: &mut App) {
    let rect = centered(area, 38, 12);
    f.render_widget(Clear, rect);
    f.render_widget(panel_block(Line::from(Span::styled(" Sort by ", Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD))), CPU_C()), rect);
    app.register(rect, Action::CloseOverlay);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    for (i, key) in SortKey::all().iter().enumerate() {
        let selected = i == app.sort_choice;
        let label = format!(" {}  {}", i + 1, key.label());
        let style = if selected { Style::default().bg(CPU_C()).fg(Color::Rgb(11,13,18)).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT()) };
        let item = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        app.register(item, Action::Sort(i));
        f.render_widget(Paragraph::new(label).style(style), item);
    }
}

fn draw_theme_menu(f: &mut Frame, area: Rect, app: &mut App) {
    let count = theme_count();
    let rect = centered(area, 40, (count as u16) + 4);
    f.render_widget(Clear, rect);
    f.render_widget(panel_block(Line::from(Span::styled(" Theme ", Style::default().fg(GPU_C()).add_modifier(Modifier::BOLD))), GPU_C()), rect);
    app.register(rect, Action::CloseOverlay);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    let active = theme_index();
    for i in 0..count {
        let selected = i == app.theme_choice;
        let marker = if i == active { "●" } else { " " };
        let label = format!(" {} {}  {}", i + 1, marker, theme_name(i));
        let style = if selected {
            Style::default().bg(GPU_C()).fg(Color::Rgb(11, 13, 18)).add_modifier(Modifier::BOLD)
        } else if i == active {
            Style::default().fg(GREEN()).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(TEXT())
        };
        let item = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        app.register(item, Action::Theme(i));
        f.render_widget(Paragraph::new(label).style(style), item);
    }
}

fn draw_kill_menu(f: &mut Frame, area: Rect, pid: u32, app: &mut App) {
    let name = app.procs.iter().find(|p| p.pid == pid).map(|p| p.name.clone()).unwrap_or_default();
    let rect = centered(area, 46, 12);
    f.render_widget(Clear, rect);
    f.render_widget(panel_block(Line::from(Span::styled(format!(" Signal PID {} ({}) ", pid, name), Style::default().fg(RED()).add_modifier(Modifier::BOLD))), RED()), rect);
    app.register(rect, Action::CloseOverlay);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    for (i, (name, sig)) in SIGNALS.iter().enumerate() {
        let selected = i == app.signal_choice;
        let color = if *sig == 9 || *sig == 19 { RED() } else { YELLOW() };
        let label = format!(" {}  SIG{:<5} ({})", i + 1, name, sig);
        let style = if selected { Style::default().bg(color).fg(PANEL()).add_modifier(Modifier::BOLD) } else { Style::default().fg(GRAY()) };
        let item = Rect::new(inner.x, inner.y + i as u16, inner.width, 1);
        app.register(item, Action::Signal(i));
        f.render_widget(Paragraph::new(label).style(style), item);
    }
}

fn draw_detail(f: &mut Frame, area: Rect, app: &mut App) {
    let rect = centered(area, area.width.saturating_sub(8).min(100), area.height.saturating_sub(4).min(28));
    app.register(rect, Action::CloseOverlay);
    let Some(d) = &app.detail else { return };
    f.render_widget(Clear, rect);
    f.render_widget(panel_block(Line::from(Span::styled(format!(" Process {} - {} ", d.pid, d.name), Style::default().fg(CPU_C()).add_modifier(Modifier::BOLD))), CPU_C()), rect);
    let inner = Rect::new(rect.x + 2, rect.y + 1, rect.width.saturating_sub(4), rect.height.saturating_sub(2));
    let mut lines = vec![
        Line::from(vec![Span::styled("CMD  ", Style::default().fg(DARK())), Span::styled(d.cmd.clone(), Style::default().fg(GRAY()))]),
        Line::from(vec![
            Span::styled("USER ", Style::default().fg(DARK())), Span::styled(format!("{:<12}", d.user), Style::default().fg(GREEN())),
            Span::styled(" STATE ", Style::default().fg(DARK())), Span::styled(d.state.to_string(), Style::default().fg(YELLOW())),
            Span::styled(" PPID ", Style::default().fg(DARK())), Span::styled(d.ppid.to_string(), Style::default().fg(GRAY())),
            Span::styled(" THR ", Style::default().fg(DARK())), Span::styled(d.threads.to_string(), Style::default().fg(GRAY())),
        ]),
        Line::from(vec![
            Span::styled("CPU ", Style::default().fg(DARK())), Span::styled(format!("{:.1}%  ", d.cpu), Style::default().fg(CPU_C())),
            Span::styled("MEM ", Style::default().fg(DARK())), Span::styled(format!("{:.1}%  ", d.mem), Style::default().fg(GREEN())),
            Span::styled("RSS ", Style::default().fg(DARK())), Span::styled(format!("{}  ", format_bytes(d.rss_kb as f64 * 1024.0)), Style::default().fg(GRAY())),
            Span::styled("VSZ ", Style::default().fg(DARK())), Span::styled(format_bytes(d.vm_size_kb as f64 * 1024.0), Style::default().fg(GRAY())),
        ]),
        Line::from(vec![
            Span::styled("IO   ", Style::default().fg(DARK())),
            Span::styled(format!("read {}  write {}", format_bytes(d.read_bytes as f64), format_bytes(d.write_bytes as f64)), Style::default().fg(GRAY())),
        ]),
        Line::from(vec![Span::styled("CWD  ", Style::default().fg(DARK())), Span::styled(d.cwd.clone(), Style::default().fg(GRAY()))]),
        Line::from(Span::styled("─".repeat(inner.width as usize), Style::default().fg(DARK()))),
    ];
    for (k, v) in d.status.iter().skip(app.detail_scroll).take(inner.height.saturating_sub(lines.len() as u16) as usize) {
        lines.push(Line::from(vec![
            Span::styled(format!("{:<14}", k), Style::default().fg(DARK())),
            Span::styled(v.clone(), Style::default().fg(GRAY())),
        ]));
    }
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}
