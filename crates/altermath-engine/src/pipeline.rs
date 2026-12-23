use altermath_analysis::{analyze_rollback, analyze_zero_downtime};
use altermath_core::finding::assign_ids;
use altermath_core::{
    AnalysisReport, Config, Finding, MigrationStep, Result, RiskCategory, RollbackDifficulty,
    ScoringEngine, Severity,
};
use altermath_parser::words::{upper_words, Literals};
use altermath_parser::{MigrationInput, ParsedStatement};
use altermath_risk::RiskEngine;
use altermath_schema::{
    build_schema_from_statements, diff_schemas, Schema, SchemaChange, SchemaChangeKind,
};

use crate::ignores;

pub struct AnalysisPipeline {
    config: Config,
}

impl AnalysisPipeline {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    pub fn analyze(&self, input: &MigrationInput) -> Result<AnalysisReport> {
        self.analyze_after(&mut Schema::default(), input)
    }

    /// Analyzes migrations that run on a database with the given schema, and
    /// adds what they change to it.
    pub fn analyze_after(
        &self,
        known: &mut Schema,
        input: &MigrationInput,
    ) -> Result<AnalysisReport> {
        let findings = RiskEngine::new(input.database, self.config.rules.clone())
            .analyze_after(known, &input.statements);
        self.report(input, findings)
    }

    /// Reports how the schema in `after` differs from the one in `before`,
    /// along with the risks of running `after` itself.
    pub fn compare(
        &self,
        before: &MigrationInput,
        after: &MigrationInput,
    ) -> Result<AnalysisReport> {
        let changes = diff_schemas(
            &build_schema_from_statements(&before.statements),
            &build_schema_from_statements(&after.statements),
        );

        let mut findings = RiskEngine::new(after.database, self.config.rules.clone())
            .analyze_statements(&after.statements);
        for (input, other) in [(before, after), (after, before)] {
            for parsed in &input.statements {
                let reported = findings
                    .iter()
                    .any(|f| f.file == parsed.file && f.line == parsed.line);
                let same_on_both_sides = other.statements.iter().any(|s| s.sql == parsed.sql);
                if !reported && !same_on_both_sides && is_missing_from_schema(parsed) {
                    findings.push(not_compared(input, parsed));
                }
            }
        }
        findings.extend(changes.iter().map(|c| change_to_finding(c, after)));

        let mut report = self.report(after, findings)?;
        report.source = format!("compare: {} → {}", before.source, after.source);
        Ok(report)
    }

    /// Applies the configuration to the findings and derives everything else.
    fn report(&self, input: &MigrationInput, mut findings: Vec<Finding>) -> Result<AnalysisReport> {
        let ignored = ignores::apply(input, &mut findings, &self.config.rules);
        self.config.rules.apply(&mut findings)?;
        assign_ids(&mut findings);

        let mut report = AnalysisReport::new(input.database, &input.source);
        report.migration_steps = input
            .statements
            .iter()
            .map(|s| MigrationStep {
                index: s.index,
                sql: s.sql.clone(),
                file: s.file.clone(),
                line: s.line,
            })
            .collect();
        report.zero_downtime = analyze_zero_downtime(&findings);
        report.rollback = analyze_rollback(&input.statements, input.database);
        report.score = ScoringEngine::calculate(&findings, report.rollback.difficulty);
        report.deployment_recommendation =
            ScoringEngine::deployment_recommendation(&report.score, &findings);
        report.deployment_reasoning = ScoringEngine::deployment_reasoning(
            report.deployment_recommendation,
            &report.score,
            &findings,
        );
        report.findings = findings;
        report.statistics.ignored_count = ignored;
        report.compute_statistics();
        Ok(report)
    }
}

/// Whether the statement changes the schema but could not be replayed.
fn is_missing_from_schema(parsed: &ParsedStatement) -> bool {
    parsed.statement.is_none()
        && matches!(
            upper_words(&parsed.sql, Literals::Skip).first(),
            Some(word) if ["CREATE", "ALTER", "DROP"].contains(&word.as_str())
        )
        && upper_words(&parsed.sql, Literals::Skip)
            .iter()
            .take(4)
            .any(|word| ["TABLE", "INDEX", "VIEW"].contains(&word.as_str()))
}

fn not_compared(input: &MigrationInput, parsed: &ParsedStatement) -> Finding {
    let mut finding = Finding::builder()
        .rule_id("unparsed-statement")
        .severity(Severity::Medium)
        .category(RiskCategory::Information)
        .database(input.database)
        .sql_statement(parsed.sql.clone())
        .migration_step(parsed.index)
        .title("Statement left out of the comparison")
        .description("The schema diff does not include the effect of this statement.")
        .technical_explanation(parsed.parse_error.clone().unwrap_or_default())
        .rollback_difficulty(RollbackDifficulty::Manual)
        .recommendation("Compare this statement by hand.")
        .confidence(0.3)
        .probability(0.5)
        .build();
    finding.file = parsed.file.clone();
    finding.line = parsed.line;
    finding
}

fn change_to_finding(change: &SchemaChange, after: &MigrationInput) -> Finding {
    use RiskCategory::{Breaking, DataLoss, Information, Integrity, Performance};
    use SchemaChangeKind as Kind;
    use Severity::{Critical, High, Info, Low, Medium};

    let (rule_id, severity, category, title) = match change.kind {
        Kind::TableAdded => ("diff-table-added", Info, Information, "Table added"),
        Kind::TableRemoved => ("diff-table-removed", Critical, DataLoss, "Table removed"),
        Kind::ColumnAdded => ("diff-column-added", Low, Information, "Column added"),
        Kind::ColumnRemoved => ("diff-column-removed", Critical, DataLoss, "Column removed"),
        Kind::ColumnTypeChanged => (
            "diff-column-type-changed",
            High,
            Breaking,
            "Column type changed",
        ),
        Kind::ColumnNullableChanged => (
            "diff-column-nullable-changed",
            Medium,
            Integrity,
            "Nullability changed",
        ),
        Kind::ColumnDefaultChanged => (
            "diff-column-default-changed",
            Low,
            Integrity,
            "Default changed",
        ),
        Kind::IndexAdded => ("diff-index-added", Info, Performance, "Index added"),
        Kind::IndexRemoved => ("diff-index-removed", Medium, Performance, "Index removed"),
        Kind::IndexChanged => ("diff-index-changed", Medium, Performance, "Index changed"),
        Kind::ConstraintAdded => (
            "diff-constraint-added",
            Medium,
            Integrity,
            "Constraint added",
        ),
        Kind::ConstraintRemoved => (
            "diff-constraint-removed",
            Medium,
            Integrity,
            "Constraint removed",
        ),
        Kind::ViewAdded => ("diff-view-added", Info, Information, "View added"),
        Kind::ViewRemoved => ("diff-view-removed", Medium, Breaking, "View removed"),
        Kind::ViewChanged => ("diff-view-changed", Medium, Breaking, "View changed"),
    };

    let mut finding = Finding::builder()
        .rule_id(rule_id)
        .severity(severity)
        .category(category)
        .database(after.database)
        .affected_objects(vec![change.object.clone()])
        .title(format!("{title}: {}", change.object))
        .description(change.details.clone())
        .technical_explanation("Found by comparing the two schema files.")
        .rollback_difficulty(match category {
            DataLoss => RollbackDifficulty::Impossible,
            _ => RollbackDifficulty::Manual,
        })
        .recommendation("Plan a migration for the change and coordinate the deployment.")
        .confidence(0.85)
        .probability(0.7)
        .build();
    finding.file = Some(after.source.clone());
    finding
}
