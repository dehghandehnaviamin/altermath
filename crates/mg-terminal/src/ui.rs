use mg_core::Severity;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::Frame;

use crate::app::{App, View};

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(1),
        ])
        .split(area);

    draw_header(frame, chunks[0], app);
    draw_body(frame, chunks[1], app);
    draw_status_bar(frame, chunks[2], app);
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let decision = app.report.deployment_recommendation.as_str();
    let score = app.report.score.overall;

    let header = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("migration_guard", Style::default().fg(Color::Cyan).bold()),
            Span::raw("  "),
            Span::styled(
                app.report.database.as_str(),
                Style::default().fg(Color::DarkGray),
            ),
            Span::raw("    "),
            Span::styled(
                format!("{decision} {score}"),
                Style::default().fg(decision_color(&app.report.deployment_recommendation)),
            ),
        ]),
    ])
    .block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(header, area);
}

fn draw_body(frame: &mut Frame, area: Rect, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(22), Constraint::Min(30), Constraint::Length(40)])
        .split(area);

    draw_sidebar(frame, chunks[0], app);
    draw_findings_list(frame, chunks[1], app);
    draw_detail_panel(frame, chunks[2], app);
}

fn draw_sidebar(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = app
        .views
        .iter()
        .enumerate()
        .map(|(i, view)| {
            let name = match view {
                View::Overview => "Overview",
                View::Findings => "Findings",
                View::Breaking => "Breaking",
                View::Performance => "Performance",
                View::Locks => "Locks",
                View::Rollback => "Rollback",
                View::Recommendations => "Recommendations",
                View::Summary => "Summary",
            };
            let style = if i == app.sidebar_index {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            };
            ListItem::new(Line::from(Span::styled(format!("  {name}"), style)))
        })
        .collect();

    let sidebar = List::new(items).block(
        Block::default()
            .title(" Navigation ")
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(Color::DarkGray)),
    );
    frame.render_widget(sidebar, area);
}

fn draw_findings_list(frame: &mut Frame, area: Rect, app: &App) {
    let findings = app.filtered_findings();

    let items: Vec<ListItem> = findings
        .iter()
        .map(|f| {
            let sev_style = Style::default().fg(severity_color(f.severity));
            ListItem::new(Line::from(vec![
                Span::styled(format!("{} ", f.severity.as_str()), sev_style),
                Span::raw(truncate(&f.title, 40)),
            ]))
        })
        .collect();

    let title = if app.search_active {
        format!(" Findings — /{} ", app.search)
    } else {
        format!(" {} ({}) ", app.view_name(), findings.len())
    };

    let list = List::new(items).block(
        Block::default()
            .title(title)
            .borders(Borders::RIGHT)
            .border_style(Style::default().fg(Color::DarkGray)),
    );

    let mut state = ListState::default();
    if !findings.is_empty() {
        state.select(Some(app.selected_finding.min(findings.len() - 1)));
    }

    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_detail_panel(frame: &mut Frame, area: Rect, app: &App) {
    let findings = app.filtered_findings();
    let content = if let Some(finding) = findings.get(app.selected_finding) {
        Text::from(vec![
            Line::from(Span::styled(
                &finding.title,
                Style::default().fg(severity_color(finding.severity)).bold(),
            )),
            Line::from(""),
            Line::from(vec![
                Span::styled("Severity: ", Style::default().fg(Color::DarkGray)),
                Span::raw(finding.severity.as_str()),
            ]),
            Line::from(vec![
                Span::styled("Category: ", Style::default().fg(Color::DarkGray)),
                Span::raw(finding.category.as_str()),
            ]),
            Line::from(""),
            Line::from(Span::raw(&finding.description)),
            Line::from(""),
            Line::from(Span::styled(
                "Impact",
                Style::default().fg(Color::Yellow).bold(),
            )),
            Line::from(Span::raw(&finding.production_impact)),
            Line::from(""),
            Line::from(Span::styled(
                "Recommendation",
                Style::default().fg(Color::Cyan).bold(),
            )),
            Line::from(Span::raw(&finding.recommendation)),
            Line::from(""),
            Line::from(Span::styled(
                "Rollback",
                Style::default().fg(Color::Magenta).bold(),
            )),
            Line::from(Span::raw(format!("{:?}", finding.rollback_difficulty))),
            Line::from(vec![
                Span::styled("Lock: ", Style::default().fg(Color::DarkGray)),
                Span::raw(&finding.estimated_lock),
            ]),
            Line::from(""),
            Line::from(Span::styled("SQL", Style::default().fg(Color::DarkGray).bold())),
            Line::from(Span::styled(
                &finding.sql_statement,
                Style::default().fg(Color::Green),
            )),
        ])
    } else {
        Text::from("Select a finding to view details.")
    };

    let detail = Paragraph::new(content)
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .title(" Details ")
                .borders(Borders::NONE)
                .border_style(Style::default().fg(Color::DarkGray)),
        );
    frame.render_widget(detail, area);
}

fn draw_status_bar(frame: &mut Frame, area: Rect, app: &App) {
    let hints = if app.search_active {
        "Type to search · Enter confirm · Esc cancel"
    } else {
        "j/k navigate · Tab panels · / search · q quit · ? help"
    };

    let bar = Paragraph::new(Line::from(vec![
        Span::styled(
            format!(" {} findings ", app.report.findings.len()),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled(hints, Style::default().fg(Color::DarkGray)),
    ]));
    frame.render_widget(bar, area);
}

fn severity_color(severity: Severity) -> Color {
    match severity {
        Severity::Critical => Color::Red,
        Severity::High => Color::Rgb(255, 140, 0),
        Severity::Medium => Color::Yellow,
        Severity::Low => Color::Blue,
        Severity::Info => Color::DarkGray,
    }
}

fn decision_color(rec: &mg_core::DeploymentRecommendation) -> Color {
    use mg_core::DeploymentRecommendation::*;
    match rec {
        Safe => Color::Green,
        SafeWithCaution => Color::Cyan,
        ManualReviewRequired => Color::Yellow,
        HighRisk => Color::Rgb(255, 140, 0),
        DoNotDeploy => Color::Red,
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...", &s[..max])
    }
}
