use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use mg_core::AnalysisReport;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::ui;

pub enum View {
    Overview,
    Findings,
    Breaking,
    Performance,
    Locks,
    Rollback,
    Recommendations,
    Summary,
}

pub struct App {
    pub report: AnalysisReport,
    pub selected_finding: usize,
    pub sidebar_index: usize,
    pub search: String,
    pub search_active: bool,
    pub should_quit: bool,
    pub views: Vec<View>,
}

impl App {
    pub fn new(report: AnalysisReport) -> Self {
        Self {
            report,
            selected_finding: 0,
            sidebar_index: 0,
            search: String::new(),
            search_active: false,
            should_quit: false,
            views: vec![
                View::Overview,
                View::Findings,
                View::Breaking,
                View::Performance,
                View::Locks,
                View::Rollback,
                View::Recommendations,
                View::Summary,
            ],
        }
    }

    pub fn filtered_findings(&self) -> Vec<&mg_core::Finding> {
        let view = &self.views[self.sidebar_index];
        let search_lower = self.search.to_lowercase();

        self.report
            .findings
            .iter()
            .filter(|f| {
                let view_match = match view {
                    View::Overview | View::Findings | View::Summary => true,
                    View::Breaking => {
                        f.category == mg_core::RiskCategory::Breaking
                            || f.severity == mg_core::Severity::Critical
                            || f.severity == mg_core::Severity::High
                    }
                    View::Performance => f.category == mg_core::RiskCategory::Performance,
                    View::Locks => f.category == mg_core::RiskCategory::Locking,
                    View::Rollback => f.category == mg_core::RiskCategory::Rollback,
                    View::Recommendations => !f.recommendation.is_empty(),
                };

                let search_match = search_lower.is_empty()
                    || f.title.to_lowercase().contains(&search_lower)
                    || f.description.to_lowercase().contains(&search_lower)
                    || f.sql_statement.to_lowercase().contains(&search_lower);

                view_match && search_match
            })
            .collect()
    }

    pub fn view_name(&self) -> &'static str {
        match self.views[self.sidebar_index] {
            View::Overview => "Overview",
            View::Findings => "Findings",
            View::Breaking => "Breaking",
            View::Performance => "Performance",
            View::Locks => "Locks",
            View::Rollback => "Rollback",
            View::Recommendations => "Recommendations",
            View::Summary => "Summary",
        }
    }
}

pub fn run_tui(report: AnalysisReport) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, crossterm::cursor::Hide)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::new(report);
    let tick_rate = Duration::from_millis(100);

    loop {
        terminal.draw(|frame| ui::draw(frame, &app))?;

        if event::poll(tick_rate)? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                if app.search_active {
                    match key.code {
                        KeyCode::Esc => {
                            app.search_active = false;
                            app.search.clear();
                        }
                        KeyCode::Enter => app.search_active = false,
                        KeyCode::Backspace => {
                            app.search.pop();
                        }
                        KeyCode::Char(c) => app.search.push(c),
                        _ => {}
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => app.should_quit = true,
                    KeyCode::Char('/') => app.search_active = true,
                    KeyCode::Char('j') | KeyCode::Down => {
                        let len = app.filtered_findings().len();
                        if len > 0 {
                            app.selected_finding = (app.selected_finding + 1).min(len - 1);
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        app.selected_finding = app.selected_finding.saturating_sub(1);
                    }
                    KeyCode::Char('g') => app.selected_finding = 0,
                    KeyCode::Char('G') => {
                        let len = app.filtered_findings().len();
                        if len > 0 {
                            app.selected_finding = len - 1;
                        }
                    }
                    KeyCode::Tab => {
                        app.sidebar_index = (app.sidebar_index + 1) % app.views.len();
                        app.selected_finding = 0;
                    }
                    KeyCode::BackTab => {
                        app.sidebar_index = if app.sidebar_index == 0 {
                            app.views.len() - 1
                        } else {
                            app.sidebar_index - 1
                        };
                        app.selected_finding = 0;
                    }
                    KeyCode::Char('?') => {}
                    _ => {}
                }

                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    app.should_quit = true;
                }
            }
        }

        if app.should_quit {
            break;
        }
    }

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        crossterm::cursor::Show
    )?;
    terminal.show_cursor()?;

    Ok(())
}
