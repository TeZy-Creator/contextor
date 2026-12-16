use crate::{
    model::{
        CommandInfo, CommandPurpose, Confidence, Framework, GitInfo, InstructionFileInfo,
        LanguageStat, ManifestCategory, ManifestFile, ProjectInfo,
    },
    secret::safe_repo_text,
    util::{basename, one_line},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const LANGUAGE_BY_EXTENSION: &[(&str, &str)] = &[
    ("rs", "Rust"),
    ("ts", "TypeScript"),
    ("tsx", "TypeScript"),
    ("mts", "TypeScript"),
    ("cts", "TypeScript"),
    ("js", "JavaScript"),
    ("jsx", "JavaScript"),
    ("mjs", "JavaScript"),
    ("cjs", "JavaScript"),
    ("py", "Python"),
    ("pyi", "Python"),
    ("go", "Go"),
    ("java", "Java"),
    ("kt", "Kotlin"),
    ("kts", "Kotlin"),
    ("swift", "Swift"),
    ("c", "C"),
    ("h", "C"),
    ("cc", "C++"),
    ("cpp", "C++"),
    ("cxx", "C++"),
    ("hpp", "C++"),
    ("hh", "C++"),
    ("cs", "C#"),
    ("rb", "Ruby"),
    ("php", "PHP"),
    ("ex", "Elixir"),
    ("exs", "Elixir"),
    ("erl", "Erlang"),
    ("hs", "Haskell"),
    ("ml", "OCaml"),
    ("mli", "OCaml"),
    ("clj", "Clojure"),
    ("cljs", "Clojure"),
    ("scala", "Scala"),
    ("dart", "Dart"),
    ("lua", "Lua"),
    ("pl", "Perl"),
    ("pm", "Perl"),
    ("r", "R"),
    ("jl", "Julia"),
    ("zig", "Zig"),
    ("nim", "Nim"),
    ("sol", "Solidity"),
    ("sh", "Shell"),
    ("bash", "Shell"),
    ("zsh", "Shell"),
    ("fish", "Shell"),
    ("ps1", "PowerShell"),
    ("sql", "SQL"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("astro", "Astro"),
];

pub fn language_for_path(path: &str) -> Option<&'static str> {
    let name = basename(path).to_ascii_lowercase();
    let extension = name.rsplit_once('.')?.1;
    LANGUAGE_BY_EXTENSION
        .iter()
        .find_map(|(candidate, language)| (*candidate == extension).then_some(*language))
}

#[derive(Debug, Clone, Copy)]
struct ManifestSpec {
    name: &'static str,
    ecosystem: &'static str,
    category: ManifestCategory,
}

const MANIFESTS: &[ManifestSpec] = &[
    ManifestSpec {
        name: "Cargo.toml",
        ecosystem: "Rust",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "package.json",
        ecosystem: "Node.js",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "pyproject.toml",
        ecosystem: "Python",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "setup.py",
        ecosystem: "Python",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "Pipfile",
        ecosystem: "Python",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "requirements.txt",
        ecosystem: "Python",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "go.mod",
        ecosystem: "Go",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "pom.xml",
        ecosystem: "Java",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "build.gradle",
        ecosystem: "Java",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "build.gradle.kts",
        ecosystem: "Kotlin",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "Gemfile",
        ecosystem: "Ruby",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "composer.json",
        ecosystem: "PHP",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "mix.exs",
        ecosystem: "Elixir",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "Package.swift",
        ecosystem: "Swift",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "pubspec.yaml",
        ecosystem: "Dart",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "CMakeLists.txt",
        ecosystem: "CMake",
        category: ManifestCategory::Project,
    },
    ManifestSpec {
        name: "Cargo.lock",
        ecosystem: "Rust",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "package-lock.json",
        ecosystem: "Node.js",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "pnpm-lock.yaml",
        ecosystem: "Node.js",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "yarn.lock",
        ecosystem: "Node.js",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "bun.lockb",
        ecosystem: "Node.js",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "go.sum",
        ecosystem: "Go",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "poetry.lock",
        ecosystem: "Python",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "Pipfile.lock",
        ecosystem: "Python",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "composer.lock",
        ecosystem: "PHP",
        category: ManifestCategory::Dependencies,
    },
    ManifestSpec {
        name: "Gemfile.lock",
        ecosystem: "Ruby",
        category: ManifestCategory::Dependencies,
    },
];

const CONFIGURATION_FILES: &[&str] = &[
    ".editorconfig",
    ".gitignore",
    ".gitattributes",
    ".dockerignore",
    ".nvmrc",
    ".node-version",
    ".python-version",
    ".rustfmt.toml",
    "rustfmt.toml",
    "clippy.toml",
    "tsconfig.json",
    "jsconfig.json",
    "vite.config.ts",
    "vite.config.js",
    "next.config.js",
    "next.config.mjs",
    "webpack.config.js",
    "rollup.config.js",
    "babel.config.js",
    ".babelrc",
    "jest.config.js",
    "jest.config.ts",
    "vitest.config.ts",
    "playwright.config.ts",
    "eslint.config.js",
    ".eslintrc",
    ".eslintrc.json",
    ".prettierrc",
    "pytest.ini",
    "tox.ini",
    "mypy.ini",
    "ruff.toml",
    ".flake8",
    "setup.cfg",
    "Dockerfile",
    "docker-compose.yml",
    "docker-compose.yaml",
    "Makefile",
    "justfile",
    "Taskfile.yml",
    ".github/dependabot.yml",
];

const INSTRUCTION_NAMES: &[&str] = &[
    "AGENTS.md",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "GEMINI.md",
    ".windsurfrules",
    ".github/copilot-instructions.md",
    ".cursorrules",
];

#[derive(Debug, Clone)]
pub struct InstructionDetection {
    pub files: Vec<InstructionFileInfo>,
}

#[derive(Debug, Clone)]
pub struct ProjectDetection {
    pub project: ProjectInfo,
    pub git: Option<GitInfo>,
    pub ecosystems: Vec<String>,
    pub languages: Vec<LanguageStat>,
    pub frameworks: Vec<Framework>,
    pub manifests: Vec<ManifestFile>,
    pub configuration_files: Vec<String>,
    pub documentation_files: Vec<String>,
    pub test_directories: Vec<String>,
    pub instructions: InstructionDetection,
    pub commands: Vec<CommandInfo>,
}

pub fn detect(
    root: &Path,
    files: &[crate::model::FileRecord],
    directories: &[String],
) -> ProjectDetection {
    let paths = files
        .iter()
        .map(|file| file.path.as_str())
        .collect::<BTreeSet<_>>();

    let root_manifests = MANIFESTS
        .iter()
        .filter(|spec| paths.contains(spec.name))
        .map(|spec| ManifestFile {
            path: spec.name.to_string(),
            kind: spec.ecosystem.to_string(),
            category: spec.category,
        })
        .collect::<Vec<_>>();

    let ecosystem_manifests = root_manifests
        .iter()
        .filter(|manifest| manifest.category == ManifestCategory::Project)
        .map(|manifest| manifest.kind.clone())
        .collect::<BTreeSet<_>>();
    let mut ecosystems = ecosystem_manifests.into_iter().collect::<Vec<_>>();
    if root.join(".git").is_dir() {
        ecosystems.push("Git".to_string());
    }
    if paths
        .iter()
        .any(|path| path.starts_with(".github/workflows/"))
    {
        ecosystems.push("GitHub Actions".to_string());
    }
    if paths.contains("Dockerfile") || paths.contains("docker-compose.yml") {
        ecosystems.push("Docker".to_string());
    }
    if paths.contains("Makefile") {
        ecosystems.push("Make".to_string());
    }
    ecosystems.sort();
    ecosystems.dedup();

    let project = detect_project(root, &paths);
    let frameworks = detect_frameworks(root, &paths);
    let languages = detect_languages(files);
    let commands = detect_commands(root, &paths, &root_manifests, directories);
    let configuration_files = detect_configuration_files(&paths);
    let documentation_files = detect_documentation(&paths);
    let test_directories = detect_test_directories(directories);
    let mut instructions = detect_instructions(&paths);
    let sizes = files
        .iter()
        .map(|file| (file.path.as_str(), file.size))
        .collect::<BTreeMap<_, _>>();
    for instruction in &mut instructions.files {
        instruction.bytes = sizes.get(instruction.path.as_str()).copied().unwrap_or(0);
    }

    ProjectDetection {
        project,
        git: detect_git(root),
        ecosystems,
        languages,
        frameworks,
        manifests: root_manifests,
        configuration_files,
        documentation_files,
        test_directories,
        instructions,
        commands,
    }
}

fn detect_project(root: &Path, paths: &BTreeSet<&str>) -> ProjectInfo {
    // A name read out of a file is displayed and indexed: keep it to something
    // that looks like a package name, otherwise a malformed manifest leaks
    // syntax into the report (`name: [unclosed`).
    let project = |name: &str, source: String| {
        let candidate = name.trim().trim_matches(['"', '\'']);
        let usable = !candidate.is_empty()
            && candidate.len() <= 80
            && candidate
                .chars()
                .all(|character| character.is_alphanumeric() || "@:/._-+ #".contains(character));
        ProjectInfo {
            name: if usable {
                safe_repo_text(candidate, 80, false)
            } else {
                safe_repo_text(&directory_name(root), 80, false)
            },
            name_source: if usable {
                source
            } else {
                "directory name".to_string()
            },
        }
    };
    if let Some(text) = read_manifest(root, paths, "Cargo.toml", 256 * 1024)
        && let Some(name) = manifest_name_from_toml(&text, &["package"])
    {
        return project(&name, "Cargo.toml".to_string());
    }
    if let Some(text) = read_manifest(root, paths, "package.json", 256 * 1024)
        && let Some(name) = manifest_name_from_json(&text)
    {
        return project(&name, "package.json".to_string());
    }
    for (file, table) in [
        ("pyproject.toml", "project"),
        ("pyproject.toml", "tool.poetry"),
    ] {
        if let Some(text) = read_manifest(root, paths, file, 256 * 1024)
            && let Some(name) = manifest_name_from_toml(&text, &[table])
        {
            return project(&name, format!("{file} ({table})"));
        }
    }
    if let Some(text) = read_manifest(root, paths, "go.mod", 64 * 1024)
        && let Some(name) = text.lines().find_map(|line| {
            let module = line.trim().strip_prefix("module ")?;
            module.trim().rsplit('/').next().map(str::to_string)
        })
    {
        return project(&name, "go.mod".to_string());
    }
    if let Some(text) = read_manifest(root, paths, "pubspec.yaml", 64 * 1024)
        && let Some(name) = yaml_scalar(&text, "name")
    {
        return project(&name, "pubspec.yaml".to_string());
    }
    if let Some(text) = read_manifest(root, paths, "composer.json", 256 * 1024)
        && let Some(name) = manifest_name_from_json(&text)
    {
        let short = name.rsplit('/').next().unwrap_or(&name);
        return project(short, "composer.json".to_string());
    }
    if let Some(text) = read_manifest(root, paths, "pom.xml", 512 * 1024)
        && let Some(name) = xml_tag(&text, "artifactId")
    {
        return project(&name, "pom.xml".to_string());
    }

    project(&directory_name(root), "directory name".to_string())
}

fn directory_name(root: &Path) -> String {
    root.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "repository".to_string())
}

fn read_manifest(root: &Path, paths: &BTreeSet<&str>, name: &str, limit: u64) -> Option<String> {
    if !paths.contains(name) {
        return None;
    }
    match crate::util::read_text_capped(&root.join(name), limit) {
        crate::util::TextRead::Text(text) => Some(text),
        _ => None,
    }
}

fn detect_languages(files: &[crate::model::FileRecord]) -> Vec<LanguageStat> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in files {
        if let Some(language) = file.language.as_deref() {
            *counts.entry(language).or_default() += 1;
        }
    }
    let mut languages = counts
        .into_iter()
        .map(|(name, files)| LanguageStat {
            name: name.to_string(),
            files,
        })
        .collect::<Vec<_>>();
    languages.sort_by(|left, right| {
        right
            .files
            .cmp(&left.files)
            .then_with(|| left.name.cmp(&right.name))
    });
    languages
}

fn detect_frameworks(root: &Path, paths: &BTreeSet<&str>) -> Vec<Framework> {
    let mut found: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut add = |name: &str, ecosystem: &str, evidence: &str| {
        found
            .entry((name.to_string(), ecosystem.to_string()))
            .or_insert_with(|| evidence.to_string());
    };

    const NODE_DEPENDENCIES: &[(&str, &str)] = &[
        ("react", "React"),
        ("react-dom", "React"),
        ("next", "Next.js"),
        ("vue", "Vue"),
        ("svelte", "Svelte"),
        ("@sveltejs/kit", "SvelteKit"),
        ("@angular/core", "Angular"),
        ("express", "Express"),
        ("fastify", "Fastify"),
        ("@nestjs/core", "NestJS"),
        ("vite", "Vite"),
        ("astro", "Astro"),
        ("nuxt", "Nuxt"),
        ("tailwindcss", "Tailwind CSS"),
        ("jest", "Jest"),
        ("vitest", "Vitest"),
        ("mocha", "Mocha"),
        ("@playwright/test", "Playwright"),
        ("cypress", "Cypress"),
        ("prisma", "Prisma"),
        ("electron", "Electron"),
        ("react-native", "React Native"),
        ("typescript", "TypeScript toolchain"),
    ];
    if let Some(json) = read_json(root, "package.json").filter(|_| paths.contains("package.json")) {
        for section in ["dependencies", "devDependencies", "peerDependencies"] {
            let Some(dependencies) = json.get(section).and_then(|value| value.as_object()) else {
                continue;
            };
            for (package, framework) in NODE_DEPENDENCIES {
                if dependencies.contains_key(*package) {
                    add(framework, "Node.js", &format!("package.json {section}"));
                }
            }
        }
    }

    const RUST_CRATES: &[(&str, &str)] = &[
        ("axum", "Axum"),
        ("actix-web", "Actix Web"),
        ("rocket", "Rocket"),
        ("warp", "Warp"),
        ("tokio", "Tokio"),
        ("clap", "Clap"),
        ("diesel", "Diesel"),
        ("sqlx", "SQLx"),
        ("bevy", "Bevy"),
        ("egui", "egui"),
        ("tauri", "Tauri"),
        ("leptos", "Leptos"),
        ("yew", "Yew"),
        ("ratatui", "Ratatui"),
    ];
    if let Some(toml) = read_toml(root, "Cargo.toml").filter(|_| paths.contains("Cargo.toml")) {
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            let Some(dependencies) = toml.get(section).and_then(|value| value.as_table()) else {
                continue;
            };
            for (package, framework) in RUST_CRATES {
                if dependencies.contains_key(*package) {
                    add(framework, "Rust", &format!("Cargo.toml {section}"));
                }
            }
        }
    }

    const PYTHON_DEPENDENCIES: &[(&str, &str)] = &[
        ("fastapi", "FastAPI"),
        ("django", "Django"),
        ("flask", "Flask"),
        ("pytest", "pytest"),
        ("sqlalchemy", "SQLAlchemy"),
        ("pydantic", "Pydantic"),
        ("torch", "PyTorch"),
        ("tensorflow", "TensorFlow"),
        ("numpy", "NumPy"),
        ("pandas", "pandas"),
        ("streamlit", "Streamlit"),
    ];
    let mut python_names = BTreeSet::new();
    if let Some(toml) = read_toml(root, "pyproject.toml") {
        if let Some(dependencies) = toml
            .get("project")
            .and_then(|project| project.get("dependencies"))
            .and_then(|value| value.as_array())
        {
            for dependency in dependencies {
                if let Some(name) = dependency.as_str().and_then(requirement_name) {
                    python_names.insert(name);
                }
            }
        }
        if let Some(dependencies) = toml
            .get("tool")
            .and_then(|tool| tool.get("poetry"))
            .and_then(|poetry| poetry.get("dependencies"))
            .and_then(|value| value.as_table())
        {
            for name in dependencies.keys() {
                if name != "python" {
                    python_names.insert(name.to_ascii_lowercase());
                }
            }
        }
        if toml
            .get("tool")
            .and_then(|tool| tool.get("pytest"))
            .is_some()
        {
            python_names.insert("pytest".to_string());
        }
    }
    for file in ["requirements.txt", "Pipfile"] {
        if let Some(text) = read_text(root, file) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                    continue;
                }
                if let Some(name) = requirement_name(line) {
                    python_names.insert(name);
                }
            }
        }
    }
    for (package, framework) in PYTHON_DEPENDENCIES {
        if python_names.contains(*package) {
            add(framework, "Python", "Python manifest dependency");
        }
    }

    if let Some(text) = read_text(root, "go.mod") {
        for (module, framework) in [
            ("github.com/gin-gonic/gin", "Gin"),
            ("github.com/labstack/echo", "Echo"),
            ("github.com/gofiber/fiber", "Fiber"),
            ("gorm.io/gorm", "GORM"),
        ] {
            if text.contains(module) {
                add(framework, "Go", "go.mod dependency");
            }
        }
    }

    if let Some(text) = read_text(root, "composer.json") {
        if text.contains("laravel/framework") {
            add("Laravel", "PHP", "composer.json dependency");
        } else if text.contains("symfony/") {
            add("Symfony", "PHP", "composer.json dependency");
        }
    }

    if let Some(text) = read_text(root, "Gemfile") {
        let lower = text.to_ascii_lowercase();
        if lower.contains("'rails'") || lower.contains("\"rails\"") {
            add("Ruby on Rails", "Ruby", "Gemfile dependency");
        }
        if lower.contains("rspec") {
            add("RSpec", "Ruby", "Gemfile dependency");
        }
    }

    if let Some(text) = read_text(root, "pubspec.yaml")
        && text.to_ascii_lowercase().contains("\n  flutter:")
    {
        add("Flutter", "Dart", "pubspec.yaml dependency");
    }

    let mut frameworks = found
        .into_iter()
        .map(|((name, ecosystem), evidence)| Framework {
            name,
            ecosystem,
            evidence,
        })
        .collect::<Vec<_>>();
    frameworks.sort_by(|left, right| left.name.cmp(&right.name));
    frameworks
}

fn detect_commands(
    root: &Path,
    paths: &BTreeSet<&str>,
    manifests: &[ManifestFile],
    directories: &[String],
) -> Vec<CommandInfo> {
    let mut commands: BTreeMap<(CommandPurpose, String), CommandInfo> = BTreeMap::new();
    let mut push = |purpose, command: String, confidence, source: &str| {
        commands
            .entry((purpose, command.clone()))
            .or_insert(CommandInfo {
                purpose,
                command,
                confidence,
                source: source.to_string(),
                executed: false,
            });
    };
    let has = |manifest: &str| manifests.iter().any(|candidate| candidate.path == manifest);

    if has("Cargo.toml") {
        push(
            CommandPurpose::Build,
            "cargo build".into(),
            Confidence::Inferred,
            "Cargo.toml",
        );
        push(
            CommandPurpose::Test,
            "cargo test".into(),
            Confidence::Inferred,
            "Cargo.toml",
        );
    }
    if has("package.json")
        && let Some(json) = read_json(root, "package.json")
    {
        let scripts = json.get("scripts").and_then(|value| value.as_object());
        let manager = if paths.contains("pnpm-lock.yaml") {
            "pnpm"
        } else if paths.contains("yarn.lock") {
            "yarn"
        } else if paths.contains("bun.lockb") {
            "bun"
        } else {
            "npm"
        };
        let run = |script: &str| match manager {
            "npm" => format!("npm run {script}"),
            "yarn" => format!("yarn {script}"),
            "pnpm" => format!("pnpm run {script}"),
            _ => format!("bun run {script}"),
        };
        if scripts.is_some_and(|scripts| scripts.contains_key("build")) {
            push(
                CommandPurpose::Build,
                run("build"),
                Confidence::Detected,
                "package.json scripts.build",
            );
        }
        if scripts.is_some_and(|scripts| scripts.contains_key("test")) {
            let command = if manager == "npm" {
                "npm test".to_string()
            } else {
                run("test")
            };
            push(
                CommandPurpose::Test,
                command,
                Confidence::Detected,
                "package.json scripts.test",
            );
        }
    }
    if has("go.mod") {
        push(
            CommandPurpose::Build,
            "go build ./...".into(),
            Confidence::Inferred,
            "go.mod",
        );
        push(
            CommandPurpose::Test,
            "go test ./...".into(),
            Confidence::Inferred,
            "go.mod",
        );
    }
    if has("pom.xml") {
        push(
            CommandPurpose::Build,
            "mvn package".into(),
            Confidence::Inferred,
            "pom.xml",
        );
        push(
            CommandPurpose::Test,
            "mvn test".into(),
            Confidence::Inferred,
            "pom.xml",
        );
        if paths.contains("mvnw") {
            push(
                CommandPurpose::Test,
                "./mvnw test".into(),
                Confidence::Detected,
                "Maven wrapper",
            );
        }
    }
    for manifest in ["build.gradle", "build.gradle.kts"] {
        if has(manifest) {
            let wrapper = paths.contains("gradlew");
            let (build, test) = if wrapper {
                ("./gradlew build", "./gradlew test")
            } else {
                ("gradle build", "gradle test")
            };
            push(
                CommandPurpose::Build,
                build.into(),
                Confidence::Inferred,
                manifest,
            );
            push(
                CommandPurpose::Test,
                test.into(),
                Confidence::Inferred,
                manifest,
            );
        }
    }
    if paths
        .iter()
        .any(|path| path.ends_with(".sln") || path.ends_with(".csproj"))
    {
        let source = paths
            .iter()
            .find(|path| path.ends_with(".sln") || path.ends_with(".csproj"))
            .copied()
            .unwrap_or(".NET project");
        push(
            CommandPurpose::Build,
            "dotnet build".into(),
            Confidence::Inferred,
            source,
        );
        push(
            CommandPurpose::Test,
            "dotnet test".into(),
            Confidence::Inferred,
            source,
        );
    }
    let python_manifest = has("pyproject.toml") || has("setup.py") || has("requirements.txt");
    if python_manifest {
        let declares_pytest = ["pyproject.toml", "requirements.txt", "Pipfile"]
            .iter()
            .any(|file| {
                read_text(root, file)
                    .is_some_and(|text| text.to_ascii_lowercase().contains("pytest"))
            });
        let has_test_directory = directories.iter().any(|directory| {
            matches!(
                basename(directory),
                "tests" | "test" | "spec" | "specs" | "__tests__"
            )
        });
        if declares_pytest {
            push(
                CommandPurpose::Test,
                "pytest".into(),
                Confidence::Detected,
                "declared pytest dependency",
            );
        } else if has_test_directory {
            push(
                CommandPurpose::Test,
                "pytest".into(),
                Confidence::Inferred,
                "conventional test directory",
            );
        }
        if has("pyproject.toml") {
            push(
                CommandPurpose::Build,
                "python -m build".into(),
                Confidence::Inferred,
                "pyproject.toml present",
            );
        }
    }
    if has("Gemfile")
        && let Some(text) = read_text(root, "Gemfile")
        && text.to_ascii_lowercase().contains("rspec")
    {
        push(
            CommandPurpose::Test,
            "bundle exec rspec".into(),
            Confidence::Detected,
            "Gemfile",
        );
    }
    if has("mix.exs") {
        push(
            CommandPurpose::Build,
            "mix compile".into(),
            Confidence::Inferred,
            "mix.exs",
        );
        push(
            CommandPurpose::Test,
            "mix test".into(),
            Confidence::Inferred,
            "mix.exs",
        );
    }
    if has("Package.swift") {
        push(
            CommandPurpose::Build,
            "swift build".into(),
            Confidence::Inferred,
            "Package.swift",
        );
        push(
            CommandPurpose::Test,
            "swift test".into(),
            Confidence::Inferred,
            "Package.swift",
        );
    }
    if has("pubspec.yaml") {
        push(
            CommandPurpose::Test,
            "dart test".into(),
            Confidence::Inferred,
            "pubspec.yaml",
        );
    }
    if has("CMakeLists.txt") {
        push(
            CommandPurpose::Build,
            "cmake -S . -B build".into(),
            Confidence::Inferred,
            "CMakeLists.txt present",
        );
    }
    if let Some(text) = read_text(root, "Makefile")
        && paths.contains("Makefile")
    {
        let targets = make_targets(&text);
        if targets.contains("build") {
            push(
                CommandPurpose::Build,
                "make build".into(),
                Confidence::Detected,
                "Makefile target",
            );
        } else if targets.contains("all") {
            push(
                CommandPurpose::Build,
                "make".into(),
                Confidence::Detected,
                "Makefile target",
            );
        }
        if targets.contains("test") {
            push(
                CommandPurpose::Test,
                "make test".into(),
                Confidence::Detected,
                "Makefile target",
            );
        }
    }

    let mut commands = commands.into_values().collect::<Vec<_>>();
    commands.sort_by(|left, right| {
        left.purpose
            .as_str()
            .cmp(right.purpose.as_str())
            .then_with(|| left.command.cmp(&right.command))
    });
    commands
}

fn read_text(root: &Path, name: &str) -> Option<String> {
    match crate::util::read_text_capped(&root.join(name), 256 * 1024) {
        crate::util::TextRead::Text(text) => Some(text),
        _ => None,
    }
}

fn read_json(root: &Path, name: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&read_text(root, name)?).ok()
}

fn read_toml(root: &Path, name: &str) -> Option<toml::Value> {
    toml::from_str(&read_text(root, name)?).ok()
}

fn detect_configuration_files(paths: &BTreeSet<&str>) -> Vec<String> {
    let mut files = paths
        .iter()
        .filter(|path| {
            let lower = path.to_ascii_lowercase();
            CONFIGURATION_FILES.iter().any(|configured| {
                **path == *configured
                    || (*configured).contains('/')
                        && lower.ends_with(&configured.to_ascii_lowercase())
                    || (!(*configured).contains('/') && basename(path) == *configured)
            }) || (lower.starts_with(".github/workflows/")
                && (lower.ends_with(".yml") || lower.ends_with(".yaml")))
        })
        .map(|path| path.to_string())
        .collect::<Vec<_>>();
    files.sort();
    files.truncate(50);
    files
}

fn detect_documentation(paths: &BTreeSet<&str>) -> Vec<String> {
    let mut documents = paths
        .iter()
        .filter(|path| {
            let lower = path.to_ascii_lowercase();
            if lower.starts_with(".github/") || lower.ends_with("contextor.md") {
                return false;
            }
            if lower.ends_with("agents.md")
                || lower.ends_with("claude.md")
                || lower.ends_with("gemini.md")
            {
                return false;
            }
            lower.ends_with(".md") || lower.ends_with(".mdx") || lower.ends_with(".rst")
        })
        .map(|path| path.to_string())
        .collect::<Vec<_>>();
    documents.sort_by(|left, right| {
        let rank = |path: &str| {
            let lower = path.to_ascii_lowercase();
            if lower.starts_with("docs/") {
                2
            } else if lower.contains('/') {
                1
            } else {
                0
            }
        };
        rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
    });
    documents.truncate(20);
    documents
}

fn detect_test_directories(directories: &[String]) -> Vec<String> {
    let mut tests = directories
        .iter()
        .filter(|directory| {
            let name = basename(directory);
            matches!(
                name,
                "test" | "tests" | "spec" | "specs" | "__tests__" | "e2e" | "integration-tests"
            ) || directory.starts_with("src/test/")
        })
        .cloned()
        .collect::<Vec<_>>();
    tests.sort_by(|left, right| {
        left.matches('/')
            .count()
            .cmp(&right.matches('/').count())
            .then_with(|| left.cmp(right))
    });
    tests.truncate(20);
    tests
}

fn detect_instructions(paths: &BTreeSet<&str>) -> InstructionDetection {
    let mut files = Vec::new();
    for path in paths {
        let nested = path.ends_with("/AGENTS.md") || path.ends_with("/CLAUDE.md");
        let cursor_rule =
            path.starts_with(".cursor/rules/") && (path.ends_with(".mdc") || path.ends_with(".md"));
        if INSTRUCTION_NAMES.contains(path) || nested || cursor_rule {
            files.push(InstructionFileInfo {
                path: (*path).to_string(),
                bytes: 0,
            });
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    InstructionDetection { files }
}

fn detect_git(root: &Path) -> Option<GitInfo> {
    let git_dir = root.join(".git");
    if !git_dir.is_dir() {
        return None;
    }
    let head = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref: ") {
        let reference = reference.trim();
        if !reference.starts_with("refs/heads/")
            || reference.contains("..")
            || reference.contains('\\')
            || reference.chars().any(|character| {
                character.is_control() || character.is_whitespace() || character == '~'
            })
        {
            return Some(GitInfo {
                branch: None,
                commit: None,
            });
        }
        let branch = reference
            .strip_prefix("refs/heads/")
            .map(|branch| one_line(branch).chars().take(120).collect::<String>());
        if let Ok(commit) = fs::read_to_string(git_dir.join(reference)) {
            let commit = commit.trim();
            if is_git_object_id(commit) {
                return Some(GitInfo {
                    branch,
                    commit: Some(commit.to_string()),
                });
            }
        }
        if let Ok(packed) = fs::read_to_string(git_dir.join("packed-refs")) {
            for line in packed.lines() {
                if line.starts_with('#') || line.starts_with('^') {
                    continue;
                }
                if let Some((commit, name)) = line.split_once(' ')
                    && name.trim() == reference
                    && is_git_object_id(commit.trim())
                {
                    return Some(GitInfo {
                        branch,
                        commit: Some(commit.trim().to_string()),
                    });
                }
            }
        }
        return Some(GitInfo {
            branch,
            commit: None,
        });
    }
    if is_git_object_id(head) {
        return Some(GitInfo {
            branch: None,
            commit: Some(head.to_string()),
        });
    }
    None
}

fn is_git_object_id(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn requirement_name(value: &str) -> Option<String> {
    let name = value
        .trim()
        .trim_start_matches(['"', '\''])
        .split(['<', '>', '=', '!', '~', ' ', ';', '[', ','])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    (!name.is_empty()).then_some(name)
}

fn manifest_name_from_toml(text: &str, tables: &[&str]) -> Option<String> {
    let value = toml::from_str::<toml::Value>(text).ok()?;
    for table in tables {
        let mut current = &value;
        for part in table.split('.') {
            current = current.get(part)?;
        }
        if let Some(name) = current.get("name").and_then(|name| name.as_str()) {
            return Some(name.to_string());
        }
    }
    None
}

fn manifest_name_from_json(text: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    value.get("name")?.as_str().map(str::to_string)
}

fn yaml_scalar(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        if let Some(value) = trimmed.strip_prefix(&format!("{key}:")) {
            let value = value.trim().trim_matches(['"', '\'']);
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn xml_tag(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    let value = text[start..end].trim();
    (!value.is_empty()).then(|| value.to_string())
}

pub(crate) fn make_targets(text: &str) -> BTreeSet<&str> {
    text.lines()
        .filter(|line| !line.starts_with(char::is_whitespace) && !line.starts_with('#'))
        .filter_map(|line| {
            let (targets, _) = line.split_once(':')?;
            Some(targets.trim())
        })
        .filter(|targets| !targets.contains('='))
        .flat_map(|targets| targets.split_whitespace())
        .collect()
}
