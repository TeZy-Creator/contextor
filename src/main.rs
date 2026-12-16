use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use contextor::{
    Config, OutputFormat, ScanOptions, analyze, config, diff::compare, doctor::diagnose, generate,
    model::Analysis, render, snapshot,
};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Parser)]
#[command(
    name = "contextor",
    version,
    about = "Local-first repository intelligence for AI coding agents",
    long_about = "Contextor maps repositories, audits agent instructions, generates compact context, \
                  and diffs local snapshots. It never executes project commands or uses the network.",
    after_help = "Examples:\n  contextor analyze .\n  contextor generate . --output .contextor\n  contextor doctor .\n  contextor analyze . && contextor diff .\n  contextor init .\n\nConfiguration: contextor.toml in the repository root.\nSnapshots: OS application-data directory (override with CONTEXTOR_DATA_DIR)."
)]
struct Cli {
    /// Output format for reports and command status
    #[arg(long, global = true, value_enum)]
    format: Option<OutputFormat>,

    /// Add a gitignore-style exclusion glob (repeatable)
    #[arg(long, global = true, value_name = "GLOB")]
    exclude: Vec<String>,

    /// Maximum directory traversal depth (default: 12 or contextor.toml)
    #[arg(long, global = true, value_name = "N")]
    max_depth: Option<usize>,

    /// Print scan warnings and storage paths to stderr
    #[arg(short = 'v', long, global = true)]
    verbose: bool,

    /// Also mask base64-looking values and path segments (same as CONTEXTOR_STRICT_REDACTION=1)
    #[arg(long, global = true)]
    strict_redaction: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Analyze a repository and record a local snapshot
    Analyze(ReportArgs),
    /// Generate contextor.md and contextor.json
    Generate(GenerateArgs),
    /// Audit agent instruction files without modifying them
    Doctor(ReportArgs),
    /// Compare the working tree with the latest analyze snapshot
    Diff(ReportArgs),
    /// Create an optional contextor.toml template
    Init(InitArgs),
}

#[derive(Debug, Args)]
struct ReportArgs {
    /// Repository directory
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Write the report to a file instead of stdout
    #[arg(long, value_name = "FILE")]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct GenerateArgs {
    /// Repository directory
    #[arg(default_value = ".")]
    path: PathBuf,

    /// Directory for contextor.md and contextor.json
    #[arg(long, value_name = "DIR")]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct InitArgs {
    /// Repository directory
    #[arg(default_value = ".")]
    path: PathBuf,
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let prefix = if stderr_color() {
                "\x1b[1;31merror:\x1b[0m"
            } else {
                "error:"
            };
            eprintln!("{prefix} {error:#}");
            std::process::ExitCode::from(1)
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    match &cli.command {
        Command::Analyze(args) => run_analyze(&cli, args),
        Command::Generate(args) => run_generate(&cli, args),
        Command::Doctor(args) => run_doctor(&cli, args),
        Command::Diff(args) => run_diff(&cli, args),
        Command::Init(args) => run_init(&cli, args),
    }
}

fn run_analyze(cli: &Cli, args: &ReportArgs) -> Result<()> {
    let (root, config) = load_repository(&args.path)?;
    let options = scan_options(cli, &config, true)?;
    let analysis = analyze(&root, &options)?;
    print_scan_warnings(&analysis, cli.verbose);
    match snapshot::save(&analysis, &root) {
        Ok(path) => {
            if cli.verbose {
                eprintln!("snapshot: {}", display_path(&path));
            }
        }
        Err(error) => eprintln!("warning: could not record snapshot: {error:#}"),
    }
    let format = report_format(cli, &config);
    let text = match format {
        OutputFormat::Json => render::to_json_pretty(&analysis)?,
        OutputFormat::Markdown => {
            render::analysis_markdown(&analysis, render_options(cli, &config))
        }
    };
    write_report(&args.output, &text, format, cli.verbose)
}

fn run_generate(cli: &Cli, args: &GenerateArgs) -> Result<()> {
    let (root, config) = load_repository(&args.path)?;
    let options = scan_options(cli, &config, false)?;
    let analysis = analyze(&root, &options)?;
    print_scan_warnings(&analysis, cli.verbose);
    let output_dir = args.output.clone().unwrap_or(root);
    let files = generate::write(&analysis, &output_dir, render_options(cli, &config))?;
    let format = report_format(cli, &config);
    match format {
        OutputFormat::Json => {
            let status = serde_json::json!({
                "generated": [display_path(&files.markdown), display_path(&files.json)],
            });
            let text = format!("{}\n", serde_json::to_string_pretty(&status)?);
            write_stdout(&text, false)?;
        }
        OutputFormat::Markdown => {
            let text = format!(
                "Generated:\n- {}\n- {}\n",
                display_path(&files.markdown),
                display_path(&files.json)
            );
            write_stdout(&text, stdout_color())?;
        }
    }
    Ok(())
}

fn run_doctor(cli: &Cli, args: &ReportArgs) -> Result<()> {
    let (root, config) = load_repository(&args.path)?;
    let options = scan_options(cli, &config, false)?;
    let analysis = analyze(&root, &options)?;
    print_scan_warnings(&analysis, cli.verbose);
    let report = diagnose(
        &root,
        &analysis,
        config.instructions.max_bytes,
        config.instructions.max_lines,
        render_options(cli, &config).strict,
    );
    let format = report_format(cli, &config);
    let text = match format {
        OutputFormat::Json => render::to_json_pretty(&report)?,
        OutputFormat::Markdown => render::doctor_markdown(&report, render_options(cli, &config)),
    };
    write_report(&args.output, &text, format, cli.verbose)
}

fn run_diff(cli: &Cli, args: &ReportArgs) -> Result<()> {
    let (root, config) = load_repository(&args.path)?;
    let options = scan_options(cli, &config, true)?;
    let current = analyze(&root, &options)?;
    print_scan_warnings(&current, cli.verbose);
    let previous = snapshot::load_latest(&root)?.ok_or_else(|| {
        anyhow::anyhow!(
            "no previous snapshot for this repository; run `contextor analyze {}` first",
            args.path.display()
        )
    })?;
    let report = compare(&previous, &current);
    let format = report_format(cli, &config);
    let text = match format {
        OutputFormat::Json => render::to_json_pretty(&report)?,
        OutputFormat::Markdown => render::diff_markdown(&report, render_options(cli, &config)),
    };
    write_report(&args.output, &text, format, cli.verbose)
}

fn run_init(cli: &Cli, args: &InitArgs) -> Result<()> {
    let root = fs::canonicalize(&args.path)
        .with_context(|| format!("cannot resolve repository path `{}`", args.path.display()))?;
    if !root.is_dir() {
        bail!("`{}` is not a directory", args.path.display());
    }
    let path = config::config_path(&root);
    if fs::symlink_metadata(&path).is_ok() {
        bail!(
            "{} already exists; Contextor does not overwrite configuration",
            display_path(&path)
        );
    }
    fs::write(&path, config::TEMPLATE)
        .with_context(|| format!("cannot write {}", display_path(&path)))?;
    let format = cli.format.unwrap_or(OutputFormat::Markdown);
    match format {
        OutputFormat::Json => {
            let status = serde_json::json!({ "initialized": display_path(&path) });
            let text = format!("{}\n", serde_json::to_string_pretty(&status)?);
            write_stdout(&text, false)?;
        }
        OutputFormat::Markdown => {
            let text = format!(
                "Initialized {}.\nEdit it to customize exclusions, depth, and instruction limits.\n",
                display_path(&path)
            );
            write_stdout(&text, stdout_color())?;
        }
    }
    Ok(())
}

// Windows canonical paths carry a \\?\ prefix that only confuses humans.
fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn load_repository(path: &Path) -> Result<(PathBuf, Config)> {
    let root = fs::canonicalize(path)
        .with_context(|| format!("cannot resolve repository path `{}`", path.display()))?;
    if !root.is_dir() {
        bail!("`{}` is not a directory", path.display());
    }
    let config = config::load(&root)?;
    Ok((root, config))
}

fn scan_options(cli: &Cli, config: &Config, hash_files: bool) -> Result<ScanOptions> {
    let max_depth = cli.max_depth.unwrap_or(config.max_depth);
    if !(1..=128).contains(&max_depth) {
        bail!("--max-depth must be between 1 and 128");
    }
    let mut exclusions = config.exclude.clone();
    exclusions.extend(cli.exclude.iter().cloned());
    Ok(ScanOptions {
        max_depth,
        max_file_size: config.max_file_size,
        structure_depth: config.structure_depth,
        exclusions,
        important_patterns: config.important_files.clone(),
        hash_files,
    })
}

fn report_format(cli: &Cli, config: &Config) -> OutputFormat {
    cli.format.unwrap_or(config.output.format)
}

// Strict redaction is opt-in: flag, then contextor.toml, then environment.
fn render_options(cli: &Cli, config: &Config) -> render::RenderOptions {
    let from_env = env::var_os("CONTEXTOR_STRICT_REDACTION")
        .is_some_and(|value| !value.is_empty() && value != "0" && value != "false");
    render::RenderOptions {
        strict: cli.strict_redaction || config.output.strict_redaction || from_env,
    }
}

fn write_report(
    output: &Option<PathBuf>,
    text: &str,
    format: OutputFormat,
    verbose: bool,
) -> Result<()> {
    if let Some(path) = output {
        fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))?;
        if verbose {
            eprintln!("wrote {}", path.display());
        }
        return Ok(());
    }
    match format {
        OutputFormat::Json => write_stdout(text, false),
        OutputFormat::Markdown => write_stdout(text, stdout_color()),
    }
}

fn print_scan_warnings(analysis: &Analysis, verbose: bool) {
    if !verbose || analysis.warning_count == 0 {
        return;
    }
    let yellow = stderr_color();
    for warning in &analysis.warnings {
        if yellow {
            eprintln!("\x1b[33mwarning:\x1b[0m {warning}");
        } else {
            eprintln!("warning: {warning}");
        }
    }
    if analysis.warning_count > analysis.warnings.len() {
        eprintln!(
            "warning: {} additional scan warnings not shown",
            analysis.warning_count - analysis.warnings.len()
        );
    }
}

fn write_stdout(text: &str, color: bool) -> Result<()> {
    let stdout = io::stdout();
    let mut writer = io::BufWriter::new(stdout.lock());
    let result = if color {
        write_colored_markdown(&mut writer, text)
    } else {
        writer.write_all(text.as_bytes())
    };
    if let Err(error) = result {
        if error.kind() == io::ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(error.into());
    }
    if let Err(error) = writer.flush() {
        if error.kind() == io::ErrorKind::BrokenPipe {
            return Ok(());
        }
        return Err(error.into());
    }
    Ok(())
}

fn write_colored_markdown(writer: &mut impl Write, text: &str) -> io::Result<()> {
    let mut in_code = false;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches('\n');
        if content.trim_start().starts_with("```") {
            in_code = !in_code;
            writer.write_all(line.as_bytes())?;
        } else if !in_code && content.starts_with('#') {
            writeln!(writer, "\x1b[1;36m{content}\x1b[0m")?;
        } else {
            writer.write_all(line.as_bytes())?;
        }
    }
    Ok(())
}

fn stdout_color() -> bool {
    io::stdout().is_terminal()
        && env::var_os("NO_COLOR").is_none()
        && env::var_os("TERM").is_none_or(|term| term != "dumb")
}

fn stderr_color() -> bool {
    io::stderr().is_terminal()
        && env::var_os("NO_COLOR").is_none()
        && env::var_os("TERM").is_none_or(|term| term != "dumb")
}
