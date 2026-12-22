use mg_core::{Finding, ZeroDowntimeAnalysis};
use mg_parser::ParsedStatement;
use sqlparser::ast::Statement;

pub fn analyze_zero_downtime(
    statements: &[ParsedStatement],
    findings: &[Finding],
) -> ZeroDowntimeAnalysis {
    let mut zd = ZeroDowntimeAnalysis::default();

    for parsed in statements {
        match &parsed.statement {
            Statement::Drop { .. } | Statement::Truncate { .. } => {
                zd.blue_green_compatible = false;
                zd.rolling_deployment_compatible = false;
                zd.online_schema_change_possible = false;
                zd.violations.push(format!(
                    "Destructive operation in step {}: {}",
                    parsed.index + 1,
                    truncate_sql(&parsed.sql, 80)
                ));
            }
            Statement::AlterTable { operations, .. } => {
                for op in operations {
                    if matches!(
                        op,
                        sqlparser::ast::AlterTableOperation::DropColumn { .. }
                            | sqlparser::ast::AlterTableOperation::RenameColumn { .. }
                    ) {
                        zd.expand_contract_compatible = false;
                        zd.backward_compatible = false;
                        zd.violations.push(
                            "Contract-phase operation detected before application migration"
                                .to_string(),
                        );
                    }
                }
            }
            Statement::CreateIndex(create_index) => {
                if !create_index.concurrently && !parsed.sql.to_uppercase().contains("CONCURRENTLY")
                {
                    zd.canary_compatible = false;
                    zd.suggestions.push(
                        "Use CREATE INDEX CONCURRENTLY for zero-downtime index creation"
                            .to_string(),
                    );
                }
            }
            _ => {}
        }
    }

    for finding in findings {
        if finding.severity == mg_core::Severity::Critical {
            zd.do_not_deploy_hint();
        }
    }

    if !zd.violations.is_empty() {
        zd.suggestions.push(
            "Follow expand/contract: add new schema, deploy app, migrate data, remove old schema."
                .to_string(),
        );
    }

    zd
}

fn truncate_sql(sql: &str, max: usize) -> String {
    if sql.len() <= max {
        sql.to_string()
    } else {
        format!("{}...", &sql[..max])
    }
}

trait ZeroDowntimeHints {
    fn do_not_deploy_hint(&mut self);
}

impl ZeroDowntimeHints for ZeroDowntimeAnalysis {
    fn do_not_deploy_hint(&mut self) {
        self.blue_green_compatible = false;
        self.rolling_deployment_compatible = false;
    }
}
