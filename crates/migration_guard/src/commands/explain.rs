use mg_advisor::Advisor;
use mg_engine::AnalysisPipeline;
use mg_parser::load_migration;
use mg_report::render_terminal;

pub fn run(config: &mg_core::Config, path: &std::path::Path) -> anyhow::Result<()> {
    let input = load_migration(path, config.database.kind())?;
    let pipeline = AnalysisPipeline::new(config.clone());
    let report = pipeline.analyze(&input)?;

    println!("{}", render_terminal(&report, config.output.color));

    if !report.findings.is_empty() {
        println!("\n--- Detailed Explanations ---\n");
        for finding in &report.findings {
            println!("## {}\n", finding.title);
            println!("{}\n", finding.technical_explanation);
            if !finding.safer_alternative.is_empty() {
                println!("Safer alternative:\n{}\n", finding.safer_alternative);
            }
        }

        let plan = Advisor::generate_plan(&report.findings);
        println!("--- Deployment Plan ---\n");
        for step in &plan.steps {
            println!("  {step}");
        }
    }

    Ok(())
}
