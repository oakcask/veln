use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const MAX_BYTES: usize = 4096;
const MAX_OPENERS: usize = 48;
const CASE_TIMEOUT: Duration = Duration::from_secs(2);
const CORPUS: &[&[u8]] = &[
    include_bytes!("../corpus/generic.veln"),
    include_bytes!("../corpus/aliases.veln"),
    include_bytes!("../corpus/record.veln"),
    include_bytes!("../corpus/recovery.veln"),
    include_bytes!("../corpus/unicode.veln"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Parser,
    Sema,
}
impl Target {
    fn parse(text: &str) -> Result<Self, String> {
        match text {
            "parser" => Ok(Self::Parser),
            "sema" => Ok(Self::Sema),
            _ => Err("target must be parser or sema".into()),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Parser => "parser",
            Self::Sema => "sema",
        }
    }
}

// A deliberately conservative campaign exclusion, not a compiler depth rule.
// Count structural openers even in strings/comments: false exclusions are
// acceptable for this small smoke corpus, silently accepting a crash is not.
fn in_scope(input: &[u8]) -> bool {
    if input.len() > MAX_BYTES {
        return false;
    }
    let text = String::from_utf8_lossy(input);
    let punctuation = text
        .bytes()
        .filter(|b| matches!(b, b'(' | b'[' | b'{' | b'<'))
        .count();
    let blocks = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|token| matches!(*token, "fn" | "begin" | "if" | "match" | "type" | "handler"))
        .count();
    punctuation + blocks <= MAX_OPENERS
}

fn check(target: Target, input: &[u8]) -> &'static str {
    if !in_scope(input) {
        return "excluded-depth-or-size";
    }
    // The parser accepts source text, not arbitrary bytes. Lossy UTF-8 decoding
    // keeps every mutation deterministic and still exercises Unicode lexing.
    let source =
        veln_source::SourceFile::new("fuzz.veln", String::from_utf8_lossy(input).into_owned());
    let parsed = veln_syntax::parse(&source);
    if !parsed.diagnostics.is_empty() {
        return "parse-rejected";
    }
    if target == Target::Parser {
        return "parsed";
    }
    let module = veln_ast::lower_surface_ast(&parsed.tree);
    // This publication path runs the WS3 verifier before returning accepted IR.
    // Diagnostics are normal; a panic or failed verifier must escape the worker.
    let lowered = veln_sema::lower_checked_surface_module(&module);
    if lowered.ir.is_some() {
        // Do not run the closed-program oracle here: sema can legitimately
        // retain references to standard providers emitted only at link time.
        "lowered"
    } else {
        "sema-rejected"
    }
}

struct Random(u64);
impl Random {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 as usize
    }
}

fn mutate(random: &mut Random, original: &[u8]) -> Vec<u8> {
    let mut input = original.to_vec();
    const FRAGMENTS: &[&[u8]] = &[
        b"Int",
        b"String",
        b"()",
        b"end\n",
        b"identity<Int>(1)",
        b"identity<Int>(\"bad\")",
        b"{left: 1, right: true}",
        b" let f = identity\n",
        b"\xff",
        "日本語".as_bytes(),
    ];
    let at = random.next() % (input.len() + 1);
    match random.next() % 4 {
        0 => {
            let fragment = FRAGMENTS[random.next() % FRAGMENTS.len()];
            input.splice(at..at, fragment.iter().copied());
        }
        1 if at < input.len() => {
            let end = (at + 1 + random.next() % 16).min(input.len());
            input.drain(at..end);
        }
        2 if at < input.len() => {
            input[at] = random.next() as u8;
        }
        _ => {
            let other = CORPUS[random.next() % CORPUS.len()];
            let end = random.next() % (other.len() + 1);
            input.extend_from_slice(&other[..end]);
        }
    }
    input.truncate(MAX_BYTES);
    input
}

fn wait(child: &mut Child, limit: Duration) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("worker failed: {status}"))
                };
            }
            Ok(None) if start.elapsed() < limit => std::thread::sleep(Duration::from_millis(2)),
            Ok(None) => {
                let killed = child.kill();
                let reaped = child.wait();
                return Err(format!(
                    "worker exceeded {limit:?}; kill={killed:?}; wait={reaped:?}"
                ));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("cannot observe worker: {error}"));
            }
        }
    }
}

fn save_failure(
    directory: &Path,
    target: Target,
    seed: u64,
    iteration: usize,
    input: &[u8],
    reason: &str,
    stderr: &Path,
) -> io::Result<String> {
    // Never overwrite an earlier reproducer from the same deterministic seed.
    for collision in 0.. {
        let stem = format!("{}-{seed}-{iteration}-{collision}", target.name());
        let path = directory.join(format!("{stem}.input"));
        let mut file = match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        file.write_all(input)?;
        fs::write(
            directory.join(format!("{stem}.txt")),
            format!(
                "target={}\nseed={seed}\niteration={iteration}\n{reason}\n",
                target.name()
            ),
        )?;
        fs::rename(stderr, directory.join(format!("{stem}.stderr")))?;
        return Ok(stem);
    }
    unreachable!()
}

fn smoke(target: Target, budget: Duration, seed: u64, directory: &Path) -> Result<(), String> {
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let stderr_path = directory.join(format!(".worker-{}.stderr", std::process::id()));
    let mut random = Random(seed);
    let start = Instant::now();
    let mut iteration = 0;
    let mut excluded = 0;
    while start.elapsed() < budget {
        let input = if iteration < CORPUS.len() {
            CORPUS[iteration].to_vec()
        } else {
            let original = CORPUS[random.next() % CORPUS.len()];
            mutate(&mut random, original)
        };
        iteration += 1;
        if !in_scope(&input) {
            excluded += 1;
            continue;
        }
        let stderr = File::create(&stderr_path).map_err(|e| e.to_string())?;
        let mut child = Command::new(&executable)
            .args(["worker", target.name()])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .map_err(|e| e.to_string())?;
        let written = child.stdin.take().unwrap().write_all(&input);
        let result = wait(&mut child, CASE_TIMEOUT);
        if let Err(reason) =
            result.and_then(|()| written.map_err(|e| format!("cannot send input: {e}")))
        {
            let stem = save_failure(
                directory,
                target,
                seed,
                iteration - 1,
                &input,
                &reason,
                &stderr_path,
            )
            .map_err(|e| format!("{reason}; cannot save reproducer: {e}"))?;
            return Err(format!(
                "{reason}; saved {stem}.input and metadata in {}; replay with worker {} using the saved input on stdin",
                directory.display(),
                target.name()
            ));
        }
        fs::remove_file(&stderr_path).map_err(|e| e.to_string())?;
    }
    if iteration <= excluded {
        return Err("no in-scope input executed; increase the smoke duration".into());
    }
    println!(
        "target={} seed={seed} executed={} excluded={excluded} elapsed_ms={}",
        target.name(),
        iteration - excluded,
        start.elapsed().as_millis()
    );
    Ok(())
}

fn run(arguments: &[String]) -> Result<(), String> {
    match arguments {
        [mode, target] if mode == "worker" => {
            let target = Target::parse(target)?;
            let mut input = Vec::new();
            io::stdin().take((MAX_BYTES + 1) as u64).read_to_end(&mut input).map_err(|e| e.to_string())?;
            println!("{}", check(target, &input));
            Ok(())
        }
        [mode, target, millis, seed, directory] if mode == "smoke" => {
            let target = Target::parse(target)?;
            let millis: u64 = millis.parse().map_err(|_| "duration must be 1..=60000 milliseconds")?;
            if !(1..=60_000).contains(&millis) { return Err("duration must be 1..=60000 milliseconds".into()); }
            let seed: u64 = seed.parse().map_err(|_| "seed must be a nonzero u64")?;
            if seed == 0 { return Err("seed must be a nonzero u64".into()); }
            smoke(target, Duration::from_millis(millis), seed, Path::new(directory))
        }
        _ => Err("usage: veln-repo-fuzz worker <parser|sema> (stdin input), or smoke <parser|sema> <milliseconds:1..60000> <nonzero-seed> <reproducer-directory>".into()),
    }
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seeds_reach_real_parser_and_verified_semantic_publication() {
        let mut lowered = 0;
        for seed in CORPUS {
            assert!(in_scope(seed));
            let parsed = check(Target::Parser, seed);
            assert!(matches!(parsed, "parsed" | "parse-rejected"));
            if check(Target::Sema, seed) == "lowered" {
                lowered += 1;
            }
        }
        assert!(
            lowered >= 3,
            "the corpus must exercise accepted IR, not only diagnostic recovery"
        );
        assert_eq!(
            check(Target::Sema, b"fn broken() -> Int\n \"wrong\"\nend\n"),
            "sema-rejected"
        );
        assert_eq!(check(Target::Parser, b"fn {"), "parse-rejected");
    }
    #[test]
    fn mutation_is_seeded_bounded_and_varied() {
        let mut a = Random(17);
        let mut b = Random(17);
        let mut distinct = std::collections::BTreeSet::new();
        for index in 0..256 {
            let input = mutate(&mut a, CORPUS[index % CORPUS.len()]);
            assert_eq!(input, mutate(&mut b, CORPUS[index % CORPUS.len()]));
            assert!(input.len() <= MAX_BYTES);
            distinct.insert(input);
        }
        assert!(distinct.len() > 128);
        assert!(!in_scope(&[b'('; MAX_OPENERS + 1]));
        assert!(!in_scope(&vec![b'x'; MAX_BYTES + 1]));
        assert_eq!(
            check(Target::Sema, &[b'('; MAX_OPENERS + 1]),
            "excluded-depth-or-size"
        );
    }
    #[test]
    fn reproducers_preserve_exact_bytes_reason_and_previous_failures() {
        let directory =
            std::env::temp_dir().join(format!("veln-fuzz-repro-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let stderr = directory.join("worker.stderr");
        let mut stems = Vec::new();
        for _ in 0..2 {
            fs::write(&stderr, b"panic detail").unwrap();
            let stem = save_failure(
                &directory,
                Target::Sema,
                17,
                3,
                b"\xffexact\n",
                "worker failed",
                &stderr,
            )
            .unwrap();
            assert_eq!(
                fs::read(directory.join(format!("{stem}.input"))).unwrap(),
                b"\xffexact\n"
            );
            assert!(
                fs::read_to_string(directory.join(format!("{stem}.txt")))
                    .unwrap()
                    .contains("seed=17\niteration=3\nworker failed")
            );
            assert_eq!(
                fs::read(directory.join(format!("{stem}.stderr"))).unwrap(),
                b"panic detail"
            );
            stems.push(stem);
        }
        assert_ne!(stems[0], stems[1]);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn invalid_campaign_arguments_do_not_start_workers() {
        for args in [
            vec!["smoke", "sema", "0", "1", "unused"],
            vec!["smoke", "sema", "1", "0", "unused"],
            vec!["worker", "other"],
        ] {
            assert!(run(&args.into_iter().map(str::to_owned).collect::<Vec<_>>()).is_err());
        }
    }
    #[cfg(unix)]
    #[test]
    fn worker_failures_and_deadlines_are_not_successful_diagnostics() {
        let mut failed = Command::new("sh").args(["-c", "exit 42"]).spawn().unwrap();
        assert!(
            wait(&mut failed, Duration::from_secs(1))
                .unwrap_err()
                .contains("42")
        );
        let mut slow = Command::new("sh")
            .args(["-c", "exec sleep 5"])
            .spawn()
            .unwrap();
        assert!(
            wait(&mut slow, Duration::from_millis(10))
                .unwrap_err()
                .contains("exceeded")
        );
        assert!(slow.try_wait().unwrap().is_some());
    }
}
