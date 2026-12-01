use crate::app::App;
use crate::ui::{border, format_bytes, format_rate, CYAN, DARK, GRAY, GREEN, MAGENTA, YELLOW};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Chart, Dataset, Gauge, GraphType, Row, Table};
use ratatui::Frame;

pub fn render(f: &mut Frame, area: ratatui::layout::Rect, app: &mut App) {
    let main = Layout::vertical([Constraint::Percentage(56), Constraint::Percentage(44)]).split(area);
    let top = Layout::horizontal([Constraint::Percentage(62), Constraint::Percentage(38)]).split(main[0]);
    let bottom = Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).split(main[1]);

    draw_cpu(f, top[0], app);
    draw_memory(f, top[1], app);
    draw_network(f, bottom[0], app);
    draw_disks(f, bottom[1], app);
}

fn axis_labels(max: f64, unit: &str) -> Vec<Span<'static>> {
    vec![
        Span::raw("0"),
        Span::raw(format!("{:.0}{}", max / 2.0, unit)),
        Span::raw(format!("{:.0}{}", max, unit)),
    ]
}

fn draw_cpu(f: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let points = app.hist_cpu.points();
    let datasets = vec![
        Dataset::default()
            .name("CPU")
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(CYAN))
            .data(&points),
    ];
    let title = format!(
        " CPU  {:.1}%  (avg {:.1}%) ",
        app.cpu.total,
        app.hist_cpu.last()
    );
    let chart = Chart::new(datasets)
        .block(border().title(Span::styled(title, Style::default().fg(CYAN).add_modifier(Modifier::BOLD))))
        .x_axis(
            Axis::default()
                .title(Span::styled("time", Style::default().fg(DARK)))
                .bounds([0.0, app.hist_cpu.len().max(2) as f64])
                .labels(vec![Span::raw("-2m"), Span::raw("now")]),
        )
        .y_axis(
            Axis::default()
                .title(Span::styled("%", Style::default().fg(DARK)))
                .bounds([0.0, 100.0])
                .labels(axis_labels(100.0, "%")),
        );
    f.render_widget(chart, area);
}

fn gauge(label: &'static str, ratio: f64, text: String, color: ratatui::style::Color) -> Gauge<'static> {
    Gauge::default()
        .block(border().title(label))
        .gauge_style(Style::default().fg(color).bg(ratatui::style::Color::DarkGray))
        .ratio(ratio.clamp(0.0, 1.0))
        .label(Span::styled(text, Style::default().fg(ratatui::style::Color::White)))
}

fn draw_memory(f: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let m = &app.mem;
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(3),
        Constraint::Min(0),
    ])
    .split(area);
    f.render_widget(
        gauge(
            " RAM ",
            m.used_ratio(),
            format!("{:.1}%", m.used_ratio() * 100.0),
            CYAN,
        ),
        chunks[0],
    );
    f.render_widget(
        gauge(
            " SWAP ",
            m.swap_ratio(),
            format!("{:.1}%", m.swap_ratio() * 100.0),
            MAGENTA,
        ),
        chunks[1],
    );
    let details = vec![
        Line::from(vec![
            Span::styled("Used    ", Style::default().fg(DARK)),
            Span::styled(format_bytes(m.used_kb as f64 * 1024.0), Style::default().fg(GREEN)),
            Span::raw(" / "),
            Span::styled(format_bytes(m.total_kb as f64 * 1024.0), Style::default().fg(GRAY)),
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
    f.render_widget(
        ratatui::widgets::Paragraph::new(details).block(border().title(" Memory ")),
        chunks[2],
    );
}

fn draw_network(f: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let rx = app.hist_net_rx.points();
    let tx = app.hist_net_tx.points();
    let max = app
        .hist_net_rx
        .max()
        .max(app.hist_net_tx.max())
        .max(1024.0)
        * 1.15;
    let datasets = vec![
        Dataset::default()
            .name("RX")
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(GREEN))
            .data(&rx),
        Dataset::default()
            .name("TX")
            .marker(Marker::Braille)
            .graph_type(GraphType::Line)
            .style(Style::default().fg(MAGENTA))
            .data(&tx),
    ];
    let mut legend_spans = vec![
        Span::styled(" RX ", Style::default().fg(GREEN)),
        Span::styled(format_rate(app.net.rx_rate), Style::default().fg(GRAY)),
        Span::raw("   "),
        Span::styled(" TX ", Style::default().fg(MAGENTA)),
        Span::styled(format_rate(app.net.tx_rate), Style::default().fg(GRAY)),
    ];
    for iface in app.net.ifaces.iter().filter(|i| i.name != "lo").take(3) {
        legend_spans.push(Span::raw(" | "));
        legend_spans.push(Span::styled(iface.name.clone(), Style::default().fg(CYAN)));
        legend_spans.push(Span::styled(
            format!(
                " R{} ({}) T{} ({})",
                format_bytes(iface.rx_rate),
                format_bytes(iface.rx_bytes as f64),
                format_bytes(iface.tx_rate),
                format_bytes(iface.tx_bytes as f64)
            ),
            Style::default().fg(DARK),
        ));
    }
    let legend = Line::from(legend_spans);
    let chart = Chart::new(datasets)
        .block(border().title(" Network ").title_bottom(legend))
        .x_axis(
            Axis::default()
                .bounds([0.0, rx.len().max(2) as f64])
                .labels(vec![Span::raw("-2m"), Span::raw("now")]),
        )
        .y_axis(
            Axis::default()
                .bounds([0.0, max])
                .labels(vec![
                    Span::raw("0"),
                    Span::raw(format_bytes(max / 2.0)),
                    Span::raw(format_bytes(max)),
                ]),
        );
    f.render_widget(chart, area);
}

fn draw_disks(f: &mut Frame, area: ratatui::layout::Rect, app: &App) {
    let rows: Vec<Row> = app
        .disks
        .iter()
        .filter(|d| d.read_rate > 0.0 || d.write_rate > 0.0 || d.name.starts_with("sd") || d.name.starts_with("nvme"))
        .take(20)
        .map(|d| {
            Row::new(vec![
                d.name.clone(),
                format_rate(d.read_rate),
                format_rate(d.write_rate),
                format!("{} / {}", format_bytes(d.read_bytes as f64), format_bytes(d.write_bytes as f64)),
            ])
        })
        .collect();
    let header = ratatui::widgets::Row::new(vec!["DISK", "READ/s", "WRITE/s", "TOTAL R / W"])
        .style(Style::default().fg(DARK).add_modifier(Modifier::BOLD))
        .bottom_margin(0);
    let table = Table::new(rows, [
        Constraint::Percentage(24),
        Constraint::Percentage(24),
        Constraint::Percentage(24),
        Constraint::Percentage(28),
    ])
    .header(header)
    .block(border().title(" Disk I/O "));
    f.render_widget(table, area);
}
