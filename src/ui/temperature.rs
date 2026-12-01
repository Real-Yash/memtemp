use crate::app::App;
use crate::ui::{border, BLUE, CYAN, DARK, GRAY, GREEN, MAGENTA, RED, YELLOW};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Axis, Block, Borders, Chart, Dataset, GraphType, Paragraph, Sparkline};
use ratatui::Frame;

const COLORS: [ratatui::style::Color; 6] = [CYAN, GREEN, YELLOW, MAGENTA, RED, BLUE];

pub fn render(f: &mut Frame, area: Rect, app: &mut App) {
    let main = Layout::horizontal([Constraint::Percentage(64), Constraint::Percentage(36)]).split(area);
    draw_chart(f, main[0], app);
    draw_list(f, main[1], app);
}

fn draw_chart(f: &mut Frame, area: Rect, app: &App) {
    if app.temps.is_empty() {
        f.render_widget(
            Paragraph::new("No temperature sensors found in /sys/class/thermal or /sys/class/hwmon")
                .style(Style::default().fg(DARK))
                .block(border().title(" Temperature history ")),
            area,
        );
        return;
    }
    let mut points: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut max_temp = 40.0_f64;
    for sensor in &app.temps {
        let p = app
            .hist_temp
            .get(&sensor.id)
            .map(|h| h.points())
            .unwrap_or_default();
        max_temp = max_temp.max(sensor.temp).max(sensor.max);
        points.push(p);
    }
    let max_temp = (max_temp * 1.1).max(45.0);
    let datasets: Vec<Dataset> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            Dataset::default()
                .name(app.temps[i].name.clone())
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .style(Style::default().fg(COLORS[i % COLORS.len()]))
                .data(p)
        })
        .collect();

    let chart = Chart::new(datasets)
        .block(border().title(format!(" Temperature history  {:.1}°C ", app.temps[0].temp)))
        .x_axis(
            Axis::default()
                .bounds([0.0, points[0].len().max(2) as f64])
                .labels(vec![Span::raw("-2m"), Span::raw("now")]),
        )
        .y_axis(
            Axis::default()
                .bounds([0.0, max_temp])
                .labels(vec![
                    Span::raw("0°"),
                    Span::raw(format!("{:.0}°", max_temp / 2.0)),
                    Span::raw(format!("{:.0}°", max_temp)),
                ]),
        );
    f.render_widget(chart, area);
}

fn draw_list(f: &mut Frame, area: Rect, app: &App) {
    let rows = area.height.saturating_sub(2) as usize / 4;
    f.render_widget(border().title(" Sensors "), area);
    if rows == 0 {
        return;
    }
    for (i, sensor) in app.temps.iter().take(rows).enumerate() {
        let y = area.y + 1 + (i * 4) as u16;
        if y + 3 > area.y + area.height {
            break;
        }
        let rect = Rect::new(area.x + 1, y, area.width.saturating_sub(2), 3);
        let color = if sensor.crit.map(|c| sensor.temp >= c).unwrap_or(sensor.temp >= 90.0) {
            RED
        } else if sensor.temp >= 75.0 {
            YELLOW
        } else {
            GREEN
        };
        let line = Line::from(vec![
            Span::styled(
                format!(" {:<18}", truncate(&sensor.label, 18)),
                Style::default().fg(GRAY),
            ),
            Span::styled(
                format!("{:>6.1}°C ", sensor.temp),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
        ]);
        f.render_widget(Paragraph::new(line), rect);
        let spark_rect = Rect::new(rect.x + 1, rect.y + 1, rect.width.saturating_sub(2), 1);
        let data = app
            .hist_temp
            .get(&sensor.id)
            .map(|h| h.spark(10.0))
            .unwrap_or_default();
        if !data.is_empty() {
            f.render_widget(
                Sparkline::default()
                    .data(data)
                    .style(Style::default().fg(COLORS[i % COLORS.len()])),
                spark_rect,
            );
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

#[allow(dead_code)]
fn _block() -> Block<'static> {
    Block::default().borders(Borders::ALL)
}
