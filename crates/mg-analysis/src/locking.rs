use mg_core::{Finding, LockLevel};
use mg_parser::ParsedStatement;
use sqlparser::ast::Statement;

#[derive(Debug, Clone)]
pub struct LockAnalysis {
    pub level: LockLevel,
    pub description: String,
    pub blocking_probability: f32,
}

impl Default for LockAnalysis {
    fn default() -> Self {
        Self {
            level: LockLevel::NoLock,
            description: String::new(),
            blocking_probability: 0.0,
        }
    }
}

pub fn analyze_locks(statements: &[ParsedStatement]) -> Vec<LockAnalysis> {
    statements.iter().map(analyze_statement_lock).collect()
}

fn analyze_statement_lock(parsed: &ParsedStatement) -> LockAnalysis {
    let sql_upper = parsed.sql.to_uppercase();

    match &parsed.statement {
        Statement::CreateIndex(create_index) => {
            if sql_upper.contains("CONCURRENTLY") || create_index.concurrently {
                LockAnalysis {
                    level: LockLevel::LightLock,
                    description: "CREATE INDEX CONCURRENTLY uses lighter locks".into(),
                    blocking_probability: 0.2,
                }
            } else {
                LockAnalysis {
                    level: LockLevel::ModerateLock,
                    description: "CREATE INDEX blocks writes during build".into(),
                    blocking_probability: 0.8,
                }
            }
        }
        Statement::AlterTable { .. } => LockAnalysis {
            level: LockLevel::HeavyLock,
            description: "ALTER TABLE typically requires ACCESS EXCLUSIVE lock".into(),
            blocking_probability: 0.9,
        },
        Statement::Drop { .. } | Statement::Truncate { .. } => LockAnalysis {
            level: LockLevel::ExclusiveLock,
            description: "DROP/TRUNCATE requires exclusive access".into(),
            blocking_probability: 0.95,
        },
        Statement::CreateTable(_) | Statement::CreateView { .. } => LockAnalysis {
            level: LockLevel::LightLock,
            description: "CREATE operations use brief metadata locks".into(),
            blocking_probability: 0.1,
        },
        _ => LockAnalysis {
            level: LockLevel::NoLock,
            description: "No significant locking expected".into(),
            blocking_probability: 0.05,
        },
    }
}

pub fn enrich_findings_with_locks(findings: &mut [Finding], locks: &[LockAnalysis]) {
    for (finding, lock) in findings.iter_mut().zip(locks.iter()) {
        if finding.estimated_lock.is_empty() {
            finding.estimated_lock = lock.description.clone();
        }
    }
}
