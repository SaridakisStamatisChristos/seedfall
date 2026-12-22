//! `seedfall`: read histories without leaving the terminal.

use seedfall_engine::link::{rule, Edict, YEARS};
use seedfall_engine::{Genesis, World};
use std::io::Write;
use std::process::ExitCode;
use std::time::Instant;

const HELP: &str = "\
seedfall — one word in, twelve hundred years of history out

  seedfall tell <word|link> [--all]   print the chronicle
  seedfall hash <word|link>           print the final history hash
  seedfall fork <link with f=...>     compare a world with its fork, year by year
  seedfall survey [n]                 statistics over n seeds (default 40)
  seedfall golden [n]                 seed and hash lines for tests/golden.txt
  seedfall json <word|link>           everything the page receives, as JSON
";

fn genesis(arg: &str) -> Result<Genesis, String> {
    if arg.contains('=') {
        Genesis::parse(arg)
    } else {
        Genesis::new(arg)
    }
}

fn run(g: Genesis) -> World {
    let mut w = World::new(g);
    w.run();
    w
}

/// Share of land held differently, in thousandths, comparing realms by key.
fn difference(a: &World, b: &World, year: i32) -> usize {
    let (ma, mb) = (a.owner_at(year), b.owner_at(year));
    let key = |w: &World, r: u16| w.realms.get(r as usize).map(|r| r.key);
    let (mut held, mut differ) = (0, 0);
    for (&x, &y) in ma.iter().zip(&mb) {
        if x != u16::MAX || y != u16::MAX {
            held += 1;
            differ += usize::from(key(a, x) != key(b, y));
        }
    }
    differ * 1000 / held.max(1)
}

/// Print long output, and stop quietly if the reader (`head`, a pager) has left.
fn print_all(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn first_split(a: &World, b: &World) -> Option<usize> {
    a.hashes.iter().zip(&b.hashes).position(|(x, y)| x != y)
}

fn fork(g: Genesis) -> Result<(), String> {
    if g.fork.is_empty() {
        return Err("This link has no fork (f=...).".into());
    }
    let twin = run(g.forked());
    let base = run(Genesis { fork: vec![], ..g });
    match first_split(&base, &twin) {
        None => println!("The two histories never part."),
        Some(y) => {
            println!("The histories part in year {y}.");
            for year in (y as i32..=YEARS).step_by(50) {
                let d = difference(&base, &twin, year);
                println!("{year:>5}  {:>3}%  {}", d / 10, "#".repeat(d / 20));
            }
        }
    }
    Ok(())
}

fn survey(n: usize) {
    println!("seed          towns realms alive peak   widest  wars  fever   events  w3  w2 ideas  ms  butterfly");
    for i in 0..n {
        let g = Genesis { seed: format!("survey-{i}"), ..Genesis::new("x").expect("valid") };
        let t = Instant::now();
        let w = run(g.clone());
        let ms = t.elapsed().as_millis();
        let twin = run(Genesis { edicts: vec![Edict { year: 300, rule: rule::BUTTERFLY, level: 0 }], ..g });
        let count = |k: u8| w.events.iter().filter(|e| e.weight == k).count();
        let top = w.realms.iter().filter(|r| r.alive()).map(|r| r.ideas.len()).max().unwrap_or(0);
        println!(
            "{:<13} {:>5} {:>6} {:>5} {:>7} {:>6} {:>5} {:>7} {:>6} {:>3} {:>3} {:>5} {:>4}  {:?}",
            w.genesis.seed,
            w.towns.iter().filter(|t| t.alive()).count(),
            w.realms.len(),
            w.realms.iter().filter(|r| r.alive()).count(),
            w.world_pop.iter().max().unwrap_or(&0),
            w.widest.0,
            w.wars_fought,
            w.fever_dead,
            w.events.len(),
            count(3),
            count(2),
            top,
            ms,
            [310, 400, 600, 900, 1200].map(|y| difference(&w, &twin, y) / 10),
        );
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = args.get(1).map(String::as_str);
    let number = |d: usize| arg.and_then(|a| a.parse().ok()).unwrap_or(d);
    let world = || arg.ok_or("Which world? Give a word or a link.".to_string()).and_then(genesis);
    let result = match args.first().map(String::as_str) {
        Some("tell") => world().map(|g| {
            let w = run(g);
            let least = if args.iter().any(|a| a == "--all") { 1 } else { 2 };
            let lines = w.events.iter().filter(|e| e.weight >= least).map(|e| format!("{:>5}  {}\n", e.year, e.text));
            print_all(&lines.collect::<String>());
        }),
        Some("hash") => world().map(|g| println!("{:016x}", run(g).final_hash())),
        Some("json") => world().map(|g| print_all(&(run(g).to_json() + "\n"))),
        Some("fork") => world().and_then(fork),
        Some("survey") => {
            survey(number(40));
            Ok(())
        }
        Some("golden") => {
            for i in 0..number(100) {
                let g = Genesis::new(&format!("golden-{i}")).expect("valid seed");
                let link = g.format();
                println!("{link} {:016x}", run(g).final_hash());
            }
            Ok(())
        }
        _ => {
            print!("{HELP}");
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
