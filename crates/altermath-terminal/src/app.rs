use std::io;

use altermath_core::{AnalysisReport, Finding, RiskCategory, RollbackDifficulty, Severity};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::ui;

/// Subset of the findings that is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    All,
    Breaking,
    Performance,
    Locks,
    Rollback,
}

impl View {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Breaking,
        Self::Performance,
        Self::Locks,
        Self::Rollback,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "All findings",
            Self::Breaking => "Breaking",
            Self::Performance => "Performance",
            Self::Locks => "Locks",
            Self::Rollback => "Hard to undo",
        }
    }

    fn includes(self, finding: &Finding) -> bool {
        match self {
            Self::All => true,
            Self::Breaking => {
                finding.category == RiskCategory::Breaking || finding.severity == Severity::Critical
            }
            Self::Performance => finding.category == RiskCategory::Performance,
            Self::Locks => matches!(
                finding.category,
                RiskCategory::Locking | RiskCategory::Downtime
            ),
            Self::Rollback => finding.rollback_difficulty >= RollbackDifficulty::Partial,
        }
    }
}

pub struct App {
    pub report: AnalysisReport,
    pub selected_finding: usize,
    pub view_index: usize,
    pub search: String,
    pub search_active: bool,
    pub should_quit: bool,
}

impl App {
    pub fn new(report: AnalysisReport) -> Self {
        Self {
            report,
            selected_finding: 0,
            view_index: 0,
            search: String::new(),
            search_active: false,
            should_quit: false,
        }
    }

    pub fn view(&self) -> View {
        View::ALL[self.view_index]
    }

    pub fn filtered_findings(&self) -> Vec<&Finding> {
        let search = self.search.to_lowercase();
        self.report
            .findings
            .iter()
            .filter(|f| self.view().includes(f))
            .filter(|f| {
                [&f.title, &f.description, &f.sql_statement, &f.rule_id]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&search))
            })
            .collect()
    }

    fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            if key.code == KeyCode::Char('c') {
                self.should_quit = true;
            }
            return;
        }
        if self.search_active {
            match key.code {
                KeyCode::Esc => {
                    self.search_active = false;
                    self.search.clear();
                }
                KeyCode::Enter => self.search_active = false,
                KeyCode::Backspace => {
                    self.search.pop();
                }
                KeyCode::Char(c) => self.search.push(c),
                _ => return,
            }
            self.selected_finding = 0;
            return;
        }

        let last = self.filtered_findings().len().saturating_sub(1);
        let views = View::ALL.len();
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('/') => self.search_active = true,
            KeyCode::Char('j') | KeyCode::Down => {
                self.selected_finding = (self.selected_finding + 1).min(last);
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.selected_finding = self.selected_finding.saturating_sub(1);
            }
            KeyCode::Char('g') => self.selected_finding = 0,
            KeyCode::Char('G') => self.selected_finding = last,
            KeyCode::Tab => {
                self.view_index = (self.view_index + 1) % views;
                self.selected_finding = 0;
            }
            KeyCode::BackTab => {
                self.view_index = (self.view_index + views - 1) % views;
                self.selected_finding = 0;
            }
            _ => {}
        }
    }
}

/// Shows the report until the user quits. The terminal is restored on return,
/// on errors and on panics.
pub fn run_tui(report: AnalysisReport) -> io::Result<()> {
    let mut terminal = ratatui::try_init()?;
    let result = run(&mut terminal, App::new(report));
    ratatui::try_restore()?;
    result
}

fn run(terminal: &mut ratatui::DefaultTerminal, mut app: App) -> io::Result<()> {
    while !app.should_quit {
        terminal.draw(|frame| ui::draw(frame, &app))?;
        // Resizing also ends the wait, which redraws the screen.
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press {
                app.handle_key(key);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use altermath_core::DatabaseKind;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn app() -> App {
        let finding = |title: &str, category| {
            Finding::builder()
                .title(title)
                .category(category)
                .severity(Severity::High)
                .sql_statement("سلام ".repeat(30))
                .build()
        };
        let mut report = AnalysisReport::new(DatabaseKind::PostgreSQL, "a.sql");
        report.findings = vec![
            finding("first problem", RiskCategory::Locking),
            finding("second problem", RiskCategory::Breaking),
        ];
        App::new(report)
    }

    fn press(app: &mut App, code: KeyCode) {
        app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| ui::draw(frame, app)).unwrap();
        terminal.backend().to_string()
    }

    #[test]
    fn draws_the_selected_finding_at_any_size() {
        let mut app = app();
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.selected_finding, 1);
        assert!(screen(&app, 120, 30).contains("second problem"));
        for (width, height) in [(1, 1), (20, 5), (300, 80)] {
            screen(&app, width, height);
        }
    }

    #[test]
    fn views_and_search_filter_the_list() {
        let mut app = app();
        press(&mut app, KeyCode::BackTab);
        assert_eq!(app.view(), View::Rollback);
        assert!(app.filtered_findings().is_empty());
        press(&mut app, KeyCode::Down);
        screen(&app, 100, 20);

        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Char('/'));
        for c in "SECOND".chars() {
            press(&mut app, KeyCode::Char(c));
        }
        assert_eq!(app.filtered_findings().len(), 1);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.filtered_findings().len(), 2);
        assert!(!app.should_quit);
    }

    #[test]
    fn control_c_quits_while_searching() {
        let mut app = app();
        press(&mut app, KeyCode::Char('/'));
        app.handle_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(app.should_quit);
    }
}
