use diffloom_core::{
    bitap_match, count_units, match_main, patch_apply, patch_from_text, patch_make, patch_to_text,
    profile_len, CleanupMode, CompatProfile, DiffEngine, DiffMode, DiffOptions, MatchOptions,
    Operation, ResourcePolicy, SequenceModel,
};
use std::env;
use std::fs;
use std::process::ExitCode;

fn usage() {
    println!(
        "Diffloom

Commands:
  diff OLD_FILE NEW_FILE [--mode=native|dmp|exact] [--cleanup=none|merge|semantic|lossless|efficiency] [--format=text|json]
  patch make OLD_FILE NEW_FILE [--format=text|json]
  patch apply PATCH_FILE INPUT_FILE OUTPUT_FILE
  patch inspect PATCH_FILE [--format=text|json]
  match TEXT PATTERN [LOCATION] [--bitap|--levenshtein]
  units TEXT [--model=scalar|utf16|bytes] [--profile=canonical|dmp-python|dmp-js|dmp-java|dmp-cpp]
  compat [--format=text|json]
  version"
    );
}

fn escape_json(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn diffs_json(diffs: &[diffloom_core::Diff]) -> String {
    let mut o = String::from("[");
    for (i, d) in diffs.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        let op = match d.operation {
            Operation::Delete => -1,
            Operation::Insert => 1,
            Operation::Equal => 0,
        };
        o.push_str(&format!(
            "{{\"op\":{op},\"text\":\"{}\"}}",
            escape_json(&d.text)
        ));
    }
    o.push(']');
    o
}

fn patches_json(patches: &[diffloom_core::Patch]) -> String {
    let mut o = String::from("[");
    for (i, p) in patches.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str(&format!(
            "{{\"old_start\":{},\"old_len\":{},\"new_start\":{},\"new_len\":{},\"diffs\":{}}}",
            p.old_start,
            p.old_len,
            p.new_start,
            p.new_len,
            diffs_json(&p.diffs)
        ));
    }
    o.push(']');
    o
}

fn parse_kv(args: &[String], key: &str) -> Option<String> {
    args.iter().find_map(|a| {
        let (k, v) = a.split_once('=')?;
        if k == key {
            Some(v.to_string())
        } else {
            None
        }
    })
}

fn parse_mode(args: &[String]) -> Result<DiffMode, String> {
    match parse_kv(args, "--mode").as_deref().unwrap_or("native") {
        "native" => Ok(DiffMode::Native),
        "dmp" | "dmp-compatible" => Ok(DiffMode::DmpCompatible),
        "exact" => Ok(DiffMode::Exact),
        other => Err(format!("unknown --mode={other}")),
    }
}

fn parse_cleanup(args: &[String]) -> Result<CleanupMode, String> {
    match parse_kv(args, "--cleanup").as_deref().unwrap_or("semantic") {
        "none" => Ok(CleanupMode::None),
        "merge" => Ok(CleanupMode::Merge),
        "semantic" => Ok(CleanupMode::Semantic),
        "lossless" => Ok(CleanupMode::SemanticLossless),
        "efficiency" => Ok(CleanupMode::Efficiency),
        other => Err(format!("unknown --cleanup={other}")),
    }
}

fn parse_profile(args: &[String]) -> Result<CompatProfile, String> {
    match parse_kv(args, "--profile")
        .as_deref()
        .unwrap_or("canonical")
    {
        "canonical" | "canonical-diffloom" => Ok(CompatProfile::CanonicalDiffloom),
        "dmp-python" => Ok(CompatProfile::DmpPython),
        "dmp-js" | "dmp-javascript" => Ok(CompatProfile::DmpJavaScript),
        "dmp-java" => Ok(CompatProfile::DmpJava),
        "dmp-cpp" => Ok(CompatProfile::DmpCpp),
        other => Err(format!("unknown --profile={other}")),
    }
}

fn parse_policy(args: &[String]) -> Result<ResourcePolicy, String> {
    match parse_kv(args, "--policy").as_deref().unwrap_or("bounded") {
        "unlimited" => Ok(ResourcePolicy::Unlimited),
        "bounded" => Ok(ResourcePolicy::Bounded),
        "strict" => Ok(ResourcePolicy::Strict),
        other => Err(format!("unknown --policy={other}")),
    }
}

fn parse_format(args: &[String]) -> Result<String, diffloom_core::ErrorKind> {
    match parse_kv(args, "--format").as_deref().unwrap_or("text") {
        "text" => Ok("text".to_string()),
        "json" => Ok("json".to_string()),
        _ => Err(diffloom_core::ErrorKind::InvalidInput),
    }
}

#[derive(Debug)]
enum CliError {
    Usage(String),
    Input(String),
    Patch(diffloom_core::ErrorKind),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(message) | Self::Input(message) => write!(f, "{message}"),
            Self::Patch(kind) => write!(f, "{kind}"),
        }
    }
}

fn parse_map_err(message: String) -> CliError {
    if message.starts_with("unknown --") || message.starts_with("missing ") {
        CliError::Usage(message)
    } else {
        CliError::Input(message)
    }
}

fn print_diffs(diffs: &[diffloom_core::Diff]) {
    if diffs.is_empty() {
        println!("(no changes)");
        return;
    }

    for diff in diffs {
        let prefix = match diff.operation {
            Operation::Delete => '-',
            Operation::Insert => '+',
            Operation::Equal => ' ',
        };
        println!("{prefix}{}", diff.text);
    }
}

fn run() -> Result<(), CliError> {
    let mut args = env::args().skip(1);
    let command = match args.next() {
        Some(value) => value,
        None => {
            usage();
            return Ok(());
        }
    };

    match command.as_str() {
        "diff" => {
            let old_path = args
                .next()
                .ok_or_else(|| CliError::Usage("missing OLD_FILE".to_string()))?;
            let new_path = args
                .next()
                .ok_or_else(|| CliError::Usage("missing NEW_FILE".to_string()))?;
            let extra: Vec<String> = args.collect();
            let old = fs::read_to_string(&old_path)
                .map_err(|e| CliError::Input(format!("{old_path}: {e}")))?;
            let new = fs::read_to_string(&new_path)
                .map_err(|e| CliError::Input(format!("{new_path}: {e}")))?;
            let mode = parse_mode(&extra).map_err(parse_map_err)?;
            let cleanup = parse_cleanup(&extra).map_err(parse_map_err)?;
            let profile = parse_profile(&extra).map_err(parse_map_err)?;
            let policy = parse_policy(&extra).map_err(parse_map_err)?;
            let format = parse_format(&extra)
                .map_err(|_| CliError::Usage("unknown --format".to_string()))?;
            let opts = DiffOptions {
                mode,
                cleanup,
                profile,
                policy,
                ..DiffOptions::default()
            };
            let result = DiffEngine::new(opts).diff_with_status(&old, &new);
            if format == "json" {
                println!("{}", diffs_json(&result.diffs));
            } else {
                print_diffs(&result.diffs);
            }
            if result.limited.is_some() {
                eprintln!(
                    "diffloom: {}",
                    diffloom_core::ErrorKind::ResourceLimitExceeded
                );
            }
            Ok(())
        }
        "patch" => match args.next().as_deref() {
            Some("make") => {
                let old_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing OLD_FILE".to_string()))?;
                let new_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing NEW_FILE".to_string()))?;
                let extra: Vec<String> = args.collect();
                let old = fs::read_to_string(&old_path)
                    .map_err(|e| CliError::Input(format!("{old_path}: {e}")))?;
                let new = fs::read_to_string(&new_path)
                    .map_err(|e| CliError::Input(format!("{new_path}: {e}")))?;
                let patches = patch_make(&old, &new, DiffOptions::default());
                if parse_format(&extra)
                    .map_err(|_| CliError::Usage("unknown --format".to_string()))?
                    == "json"
                {
                    println!("{}", patches_json(&patches));
                } else {
                    print!("{}", patch_to_text(&patches));
                }
                Ok(())
            }
            Some("apply") => {
                let patch_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing PATCH_FILE".to_string()))?;
                let input_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing INPUT_FILE".to_string()))?;
                let output_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing OUTPUT_FILE".to_string()))?;
                let patch = fs::read_to_string(&patch_path)
                    .map_err(|e| CliError::Input(format!("{patch_path}: {e}")))?;
                let input = fs::read_to_string(&input_path)
                    .map_err(|e| CliError::Input(format!("{input_path}: {e}")))?;
                let parsed = patch_from_text(&patch)
                    .map_err(|_| CliError::Patch(diffloom_core::ErrorKind::InvalidPatch))?;
                let result = patch_apply(&parsed, &input, MatchOptions::default())
                    .map_err(|_| CliError::Patch(diffloom_core::ErrorKind::InvalidPatch))?;
                if result.applied.iter().any(|value| !value) {
                    return Err(CliError::Patch(
                        diffloom_core::ErrorKind::CompatibilityError,
                    ));
                }
                fs::write(&output_path, result.text)
                    .map_err(|e| CliError::Input(format!("{output_path}: {e}")))?;
                Ok(())
            }
            Some("inspect") => {
                let patch_path = args
                    .next()
                    .ok_or_else(|| CliError::Usage("missing PATCH_FILE".to_string()))?;
                let extra: Vec<String> = args.collect();
                let patch = fs::read_to_string(&patch_path)
                    .map_err(|e| CliError::Input(format!("{patch_path}: {e}")))?;
                let parsed = patch_from_text(&patch)
                    .map_err(|_| CliError::Patch(diffloom_core::ErrorKind::InvalidPatch))?;
                if parse_format(&extra)
                    .map_err(|_| CliError::Usage("unknown --format".to_string()))?
                    == "json"
                {
                    println!("{}", patches_json(&parsed));
                } else {
                    println!("patches: {}", parsed.len());
                    for (i, p) in parsed.iter().enumerate() {
                        println!(
                            "#{i}: old {}+{} new {}+{}",
                            p.old_start, p.old_len, p.new_start, p.new_len
                        );
                    }
                }
                Ok(())
            }
            _ => Err(CliError::Usage(
                "expected patch make|apply|inspect".to_string(),
            )),
        },
        "match" => {
            let text = args
                .next()
                .ok_or_else(|| CliError::Usage("missing TEXT".to_string()))?;
            let pattern = args
                .next()
                .ok_or_else(|| CliError::Usage("missing PATTERN".to_string()))?;
            let mut location = 0usize;
            let mut use_bitap = false;
            let mut extra = Vec::new();
            for a in args {
                if a == "--bitap" {
                    use_bitap = true;
                } else if a == "--levenshtein" {
                    use_bitap = false;
                } else if a.starts_with("--") {
                    extra.push(a);
                } else if let Ok(v) = a.parse::<usize>() {
                    location = v;
                } else {
                    return Err(CliError::Usage(format!("unexpected match arg: {a}")));
                }
            }
            let profile = parse_profile(&extra).map_err(parse_map_err)?;
            let policy = parse_policy(&extra).map_err(parse_map_err)?;
            let mopts = MatchOptions {
                profile,
                policy,
                ..MatchOptions::default()
            };
            let found = if use_bitap {
                bitap_match(&text, &pattern, location, mopts)
            } else {
                match_main(&text, &pattern, location, mopts)
            };
            match found {
                Some(position) => println!("{position}"),
                None => println!("-1"),
            }
            Ok(())
        }
        "units" => {
            let text = args
                .next()
                .ok_or_else(|| CliError::Usage("missing TEXT".to_string()))?;
            let extra: Vec<String> = args.collect();
            let profile = match parse_kv(&extra, "--profile")
                .as_deref()
                .unwrap_or("canonical")
            {
                "canonical" => CompatProfile::CanonicalDiffloom,
                "dmp-python" => CompatProfile::DmpPython,
                "dmp-js" | "dmp-javascript" => CompatProfile::DmpJavaScript,
                "dmp-java" => CompatProfile::DmpJava,
                "dmp-cpp" => CompatProfile::DmpCpp,
                other => return Err(CliError::Usage(format!("unknown --profile={other}"))),
            };
            let model = match parse_kv(&extra, "--model").as_deref() {
                Some("scalar") => SequenceModel::Scalar,
                Some("utf16") => SequenceModel::Utf16,
                Some("bytes") => SequenceModel::Bytes,
                Some(other) => return Err(CliError::Usage(format!("unknown --model={other}"))),
                None => profile.sequence_model(),
            };
            println!("{}", count_units(&text, model));
            println!("profile_len={}", profile_len(&text, profile));
            Ok(())
        }
        "compat" => {
            println!("contract DMP-COMPATIBILITY-V1");
            println!("patch_format compatible (ASCII+BMP)");
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("diffloom {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "--help" | "-h" => {
            usage();
            Ok(())
        }
        _ => Err(CliError::Usage(format!("unknown command: {command}"))),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Usage(error)) => {
            eprintln!("diffloom: {error}");
            eprintln!("run `diffloom help` for usage");
            ExitCode::from(2)
        }
        Err(error) => {
            eprintln!("diffloom: {error}");
            ExitCode::from(1)
        }
    }
}
