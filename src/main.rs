#![forbid(unsafe_code)]

//! sigmaos-qos — CLI front-end for the QoS engine.
//!
//! Subcommands:
//!   police    — token-bucket simulation over timestamped events
//!   schedule  — strict-priority / DRR dequeue simulation
//!
//! Event input is line-based: `time_ms size` for `police`,
//! `time_ms class size` for `schedule`. `--json` emits JSON lines.

use sigmaos_qos_lib::bucket::{TokenBucket, Verdict};
use sigmaos_qos_lib::queue::DropPolicy;
use sigmaos_qos_lib::scheduler::{DrrScheduler, Scheduler, StrictPriority};
use std::env;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "\
sigmaos-qos — token-bucket policer and packet schedulers

USAGE:
    sigmaos-qos police   --rate <B/s> --burst <B> [--drop head|tail] [--json] [FILE]
    sigmaos-qos schedule --algo sp|drr --classes <N> --quantum <B>
                         --queue-bytes <B> --queue-packets <N>
                         [--drop head|tail] [--json] [FILE]

EVENT FORMAT (stdin or FILE):
    police:   <time_ms> <size_bytes>
    schedule: <time_ms> <class_id> <size_bytes>

With no FILE, events are read from stdin.";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("police") => run_police(&args[1..]),
        Some("schedule") => run_schedule(&args[1..]),
        Some("-h") | Some("--help") | Some("help") | None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown subcommand: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

struct Opts {
    kv: Vec<(String, String)>,
    positional: Vec<String>,
    json: bool,
}

fn parse_opts(args: &[String]) -> Result<Opts, String> {
    let mut kv = Vec::new();
    let mut positional = Vec::new();
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if let Some(rest) = a.strip_prefix("--") {
            let (k, v) = rest
                .split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| format!("missing value for --{rest}"))?;
            kv.push((k, v));
        } else {
            positional.push(a.clone());
        }
        i += 1;
    }
    Ok(Opts {
        kv,
        positional,
        json,
    })
}

impl Opts {
    fn get(&self, key: &str) -> Option<&str> {
        self.kv
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
    fn req_u64(&self, key: &str) -> Result<u64, String> {
        self.get(key)
            .ok_or_else(|| format!("missing --{key}"))?
            .parse()
            .map_err(|_| format!("invalid --{key}: not a number"))
    }
    fn req_usize(&self, key: &str) -> Result<usize, String> {
        self.get(key)
            .ok_or_else(|| format!("missing --{key}"))?
            .parse()
            .map_err(|_| format!("invalid --{key}: not a number"))
    }
}

fn drop_policy(o: &Opts) -> Result<DropPolicy, String> {
    match o.get("drop").unwrap_or("tail") {
        "tail" => Ok(DropPolicy::TailDrop),
        "head" => Ok(DropPolicy::HeadDrop),
        other => Err(format!("invalid --drop: {other}")),
    }
}

fn input_lines(path: Option<&String>) -> Result<Vec<String>, String> {
    match path {
        Some(p) => {
            let f = std::fs::File::open(p).map_err(|e| format!("{p}: {e}"))?;
            Ok(io::BufReader::new(f)
                .lines()
                .map_while(Result::ok)
                .collect())
        }
        None => Ok(io::stdin().lock().lines().map_while(Result::ok).collect()),
    }
}

fn run_police(args: &[String]) -> ExitCode {
    let o = match parse_opts(args) {
        Ok(o) => o,
        Err(e) => return fail(&e),
    };
    let (rate, burst) = match (o.req_u64("rate"), o.req_u64("burst")) {
        (Ok(r), Ok(b)) => (r, b),
        (Err(e), _) | (_, Err(e)) => return fail(&e),
    };
    let mut bucket = TokenBucket::new(rate, burst);
    let lines = match input_lines(o.positional.first()) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut conform = 0u64;
    let mut exceed = 0u64;
    for (lineno, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut it = line.split_whitespace();
        let (t, size) = match (it.next(), it.next(), it.next()) {
            (Some(t), Some(s), None) => (t, s),
            _ => {
                eprintln!("line {}: expected '<time_ms> <size>'", lineno + 1);
                return ExitCode::from(2);
            }
        };
        let (Ok(ms), Ok(sz)) = (t.parse::<u64>(), size.parse::<u64>()) else {
            eprintln!("line {}: bad numbers", lineno + 1);
            return ExitCode::from(2);
        };
        let now = Duration::from_millis(ms);
        let verdict = bucket.allow(sz, now);
        match verdict {
            Verdict::Conform => conform += 1,
            Verdict::Exceed => exceed += 1,
        }
        if o.json {
            writeln!(
                out,
                "{{\"time_ms\":{ms},\"size\":{sz},\"verdict\":\"{}\"}}",
                if verdict == Verdict::Conform {
                    "conform"
                } else {
                    "exceed"
                }
            )
            .ok();
        } else {
            writeln!(
                out,
                "{ms:>10}  {sz:>8}  {}",
                if verdict == Verdict::Conform {
                    "CONFORM"
                } else {
                    "EXCEED "
                }
            )
            .ok();
        }
    }
    let _ = out.flush();
    eprintln!(
        "policed {} packets: {} conform, {} exceed",
        conform + exceed,
        conform,
        exceed
    );
    ExitCode::SUCCESS
}

fn run_schedule(args: &[String]) -> ExitCode {
    let o = match parse_opts(args) {
        Ok(o) => o,
        Err(e) => return fail(&e),
    };
    let algo = o.get("algo").unwrap_or("drr");
    let classes = match o.req_usize("classes") {
        Ok(c) if c > 0 => c,
        Ok(_) => return fail("--classes must be > 0"),
        Err(e) => return fail(&e),
    };
    let quantum = match o.req_u64("quantum") {
        Ok(q) => q,
        Err(e) => return fail(&e),
    };
    let queue_bytes = match o.req_u64("queue-bytes") {
        Ok(q) => q,
        Err(e) => return fail(&e),
    };
    let queue_packets = match o.req_usize("queue-packets") {
        Ok(q) if q > 0 => q,
        _ => return fail("--queue-packets must be > 0"),
    };
    let policy = match drop_policy(&o) {
        Ok(p) => p,
        Err(e) => return fail(&e),
    };
    let lines = match input_lines(o.positional.first()) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };

    // Collect events; simulation runs in two phases so dequeue order is
    // deterministic regardless of input ordering: all enqueues happen at
    // their timestamps, then the scheduler drains greedily per event.
    // For simplicity we process events in input order, enqueuing then
    // draining the whole backlog — equivalent to a busy link.
    let mut sched: Box<dyn Scheduler> = match algo {
        "sp" => Box::new(StrictPriority::new(
            classes,
            queue_bytes,
            queue_packets,
            policy,
        )),
        "drr" => Box::new(DrrScheduler::new(
            classes,
            quantum,
            queue_bytes,
            queue_packets,
            policy,
        )),
        other => return fail(&format!("invalid --algo: {other}")),
    };

    struct Ev {
        t: u64,
        class: usize,
        size: u64,
    }
    let mut events = Vec::new();
    for (lineno, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 3 {
            eprintln!("line {}: expected '<time_ms> <class> <size>'", lineno + 1);
            return ExitCode::from(2);
        }
        let (Ok(t), Ok(c), Ok(s)) = (
            f[0].parse::<u64>(),
            f[1].parse::<usize>(),
            f[2].parse::<u64>(),
        ) else {
            eprintln!("line {}: bad numbers", lineno + 1);
            return ExitCode::from(2);
        };
        events.push(Ev {
            t,
            class: c,
            size: s,
        });
    }
    events.sort_by_key(|e| e.t);

    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut tx_packets = 0u64;
    let mut tx_bytes = 0u64;
    let mut drops = 0u64;
    // Group events by timestamp: enqueue the whole batch, then drain.
    // This keeps same-instant arrivals competing under the scheduler's
    // policy instead of transmitting one-by-one in input order.
    let mut i = 0;
    while i < events.len() {
        let t = events[i].t;
        while i < events.len() && events[i].t == t {
            let ev = &events[i];
            if !sched.enqueue(ev.class, ev.size) {
                drops += 1;
            }
            i += 1;
        }
        while let Some(p) = sched.dequeue() {
            tx_packets += 1;
            tx_bytes += p.size;
            if o.json {
                writeln!(
                    out,
                    "{{\"time_ms\":{t},\"class\":{},\"size\":{}}}",
                    p.class, p.size
                )
                .ok();
            } else {
                writeln!(out, "{t:>10}  class={:<3} {:>8}", p.class, p.size).ok();
            }
        }
    }
    drops += sched.dropped();
    let _ = out.flush();
    eprintln!(
        "scheduled {tx_packets} packets ({tx_bytes} bytes), {drops} dropped, backlog={:?}",
        sched.backlog()
    );
    ExitCode::SUCCESS
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(2)
}
