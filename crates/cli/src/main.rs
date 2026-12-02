//! Command line for the colony simulation: loads the data files, runs, and prints a summary.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use clap::{Parser, Subcommand, ValueEnum};
use colony_core::{
    Census, Thresholds, chronicle, parse_thresholds, report_text, ACTION_NAMES, AgentId, Catalogue, ObjectTypeId, Scenario, life_history, map_legend, station_map, AnyBrain, BrainKind, DAY, DecisionRecord, Event, Minutes, Simulation, Sink, Summary, event_json, mean_dissatisfaction,
    parse_catalogue, parse_scenario, parse_settings, scenario_catalogue,
};

#[derive(Parser)]
#[command(name = "colony", about = "Headless space colony simulation")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the simulation and print a summary.
    Run(RunArgs),
    /// Print one agent's life history from an event file.
    Story(StoryArgs),
    /// Print the station map of a saved run.
    Map(MapArgs),
    /// Print the report (labels, exchange, verdict) for an event file.
    Report(ReportArgs),
    /// Run many seeds and settings side by side and print how each came out.
    Sweep(SweepArgs),
}

#[derive(clap::Args)]
struct SweepArgs {
    #[arg(long)]
    scenario: PathBuf,
    #[arg(long, default_value = "data/settings.toml")]
    settings: PathBuf,
    /// The catalogue; by default the one the scenario names, else data/catalogue.toml.
    #[arg(long)]
    catalogue: Option<PathBuf>,
    #[arg(long, default_value = "data/thresholds.toml")]
    thresholds: PathBuf,
    #[arg(long)]
    days: u64,
    /// The seeds to run, as FIRST-LAST or one number.
    #[arg(long)]
    seeds: String,
    /// A setting and the values to try, as key=v1,v2,... May be given several times: every combination is run.
    #[arg(long = "set")]
    sets: Vec<String>,
    /// How many runs at a time; by default as many as the machine has cores.
    #[arg(long)]
    jobs: Option<usize>,
    /// Write one JSON object per run here instead of to the screen.
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(clap::Args)]
struct ReportArgs {
    /// An event file written by `colony run --events`.
    #[arg(long)]
    events: PathBuf,
    /// The scenario the run started from: its founders and what each started with.
    #[arg(long)]
    scenario: PathBuf,
    /// The catalogue; by default the one the scenario names, else data/catalogue.toml.
    #[arg(long)]
    catalogue: Option<PathBuf>,
    #[arg(long, default_value = "data/thresholds.toml")]
    thresholds: PathBuf,
    /// Also print one line per death, agreement, broken term, grid failure and arrival.
    #[arg(long)]
    chronicle: bool,
}

#[derive(clap::Args)]
struct StoryArgs {
    /// An event file written by `colony run --events`.
    #[arg(long)]
    events: PathBuf,
    #[arg(long)]
    agent: u32,
    #[arg(long, default_value_t = 0)]
    from_day: u64,
    #[arg(long)]
    to_day: Option<u64>,
    /// The scenario the run started from, so that objects can be named.
    #[arg(long, default_value = "scenarios/station.toml")]
    scenario: PathBuf,
    /// The catalogue; by default the one the scenario names, else data/catalogue.toml.
    #[arg(long)]
    catalogue: Option<PathBuf>,
}

#[derive(clap::Args)]
struct MapArgs {
    /// A state saved by `colony run --save`.
    #[arg(long)]
    resume: PathBuf,
}

#[derive(Clone, Copy, ValueEnum)]
enum BrainArg {
    Readable,
    Random,
}

#[derive(clap::Args)]
struct RunArgs {
    #[arg(long, default_value = "data/settings.toml")]
    settings: PathBuf,
    /// The catalogue to load; by default the one the scenario names, else data/catalogue.toml.
    #[arg(long)]
    catalogue: Option<PathBuf>,
    #[arg(long, default_value = "scenarios/harness.toml")]
    scenario: PathBuf,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Days to simulate, counted from the start or from where a resumed run left off.
    #[arg(long, default_value_t = 365)]
    days: u64,
    #[arg(long, value_enum, default_value = "readable")]
    brain: BrainArg,
    /// Write every event as one JSON object per line.
    #[arg(long)]
    events: Option<PathBuf>,
    /// Write every decision (what the brain saw, its options, its choice) as one JSON object per line.
    #[arg(long)]
    decisions: Option<PathBuf>,
    /// Save the whole state here when the run ends.
    #[arg(long)]
    save: Option<PathBuf>,
    /// Continue from a saved state instead of starting fresh. The data files and seed are then ignored.
    #[arg(long)]
    resume: Option<PathBuf>,
    /// Print the station map every this many days during the run.
    #[arg(long)]
    map_every: Option<u64>,
    /// What the report counts as roles, money and a living population.
    #[arg(long, default_value = "data/thresholds.toml")]
    thresholds: PathBuf,
}

/// Keeps the running summary and writes the optional line files.
struct Output {
    summary: Summary,
    census: Census,
    events: Option<BufWriter<File>>,
    decisions: Option<BufWriter<File>>,
    write_error: Option<std::io::Error>,
}

impl Output {
    fn note(&mut self, result: std::io::Result<()>) {
        if let Err(e) = result {
            self.write_error.get_or_insert(e);
        }
    }
}

impl Sink for Output {
    fn event(&mut self, e: &Event) {
        self.summary.event(e);
        self.census.event(e);
        if let Some(file) = &mut self.events {
            let result = writeln!(file, "{}", event_json(e));
            self.note(result);
        }
    }

    fn decision(&mut self, d: &DecisionRecord) {
        self.summary.decision(d);
        if let Some(file) = &mut self.decisions {
            let result = serde_json::to_writer(&mut *file, d).map_err(std::io::Error::from).and_then(|()| writeln!(file));
            self.note(result);
        }
    }

    fn wants_deeds(&self) -> bool {
        self.decisions.is_some()
    }
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn create(path: &Option<PathBuf>) -> Result<Option<BufWriter<File>>, String> {
    match path {
        Some(p) => File::create(p).map(|f| Some(BufWriter::new(f))).map_err(|e| format!("cannot write {}: {e}", p.display())),
        None => Ok(None),
    }
}

fn build(args: &RunArgs) -> Result<Simulation, String> {
    if let Some(path) = &args.resume {
        let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        return Simulation::load(&bytes).map_err(|e| format!("{} is not a saved run: {e}", path.display()));
    }
    let settings = parse_settings(&read(&args.settings)?).map_err(|e| format!("{} ({})", e, args.settings.display()))?;
    let (catalogue, scenario) = load_scenario(&args.scenario, &args.catalogue)?;
    let brain = match args.brain {
        BrainArg::Readable => BrainKind::Readable,
        BrainArg::Random => BrainKind::Random,
    };
    Ok(Simulation::new(settings, catalogue, &scenario, args.seed, brain))
}

/// Reads a scenario and the catalogue it needs: the one given, else the one it names, else the default.
fn load_scenario(path: &Path, catalogue: &Option<PathBuf>) -> Result<(Catalogue, Scenario), String> {
    let text = read(path)?;
    let catalogue_path = catalogue.clone().or_else(|| scenario_catalogue(&text).map(PathBuf::from)).unwrap_or_else(|| PathBuf::from("data/catalogue.toml"));
    let cat = parse_catalogue(&read(&catalogue_path)?).map_err(|e| format!("{} ({})", e, catalogue_path.display()))?;
    let scenario = parse_scenario(&text, &cat).map_err(|e| format!("{} ({})", e, path.display()))?;
    Ok((cat, scenario))
}

fn print_map(sim: &Simulation) {
    println!("day {}", sim.world.now.0 / DAY);
    print!("{}", station_map(sim, sim.world.now));
    for line in map_legend(&sim.world.catalogue) {
        println!("{line}");
    }
    println!("@  one agent, 2-9  several on one tile, #  wall, .  floor, D  door");
}

fn story(args: &StoryArgs) -> Result<(), String> {
    let (cat, scenario) = load_scenario(&args.scenario, &args.catalogue)?;
    let kinds: Vec<ObjectTypeId> = scenario.objects.iter().map(|o| o.kind).collect();
    let text = read(&args.events)?;
    let mut events = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        events.push(serde_json::from_str::<Event>(line).map_err(|e| format!("{} line {}: {e}", args.events.display(), n + 1))?);
    }
    let to = args.to_day.map_or(Minutes(u64::MAX), |d| Minutes(d.saturating_add(1).saturating_mul(DAY)));
    for line in life_history(&events, AgentId(args.agent), &cat, &kinds, Minutes(args.from_day.saturating_mul(DAY)), to) {
        println!("{line}");
    }
    Ok(())
}

fn map(args: &MapArgs) -> Result<(), String> {
    let bytes = fs::read(&args.resume).map_err(|e| format!("cannot read {}: {e}", args.resume.display()))?;
    let sim = Simulation::load(&bytes).map_err(|e| format!("{} is not a saved run: {e}", args.resume.display()))?;
    print_map(&sim);
    Ok(())
}

fn thresholds(path: &Path) -> Result<Thresholds, String> {
    parse_thresholds(&read(path)?).map_err(|e| format!("{} ({})", e, path.display()))
}

fn report(args: &ReportArgs) -> Result<(), String> {
    let (cat, scenario) = load_scenario(&args.scenario, &args.catalogue)?;
    let limits = thresholds(&args.thresholds)?;
    let text = read(&args.events)?;
    let mut census = Census::new(&cat, scenario.agents);
    for agent in 0..scenario.agents {
        for (good, qty) in &scenario.endowment {
            census.start_with(AgentId(agent), *good, *qty);
        }
    }
    let mut events = Vec::new();
    let mut now = Minutes(0);
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let e = serde_json::from_str::<Event>(line).map_err(|e| format!("{} line {}: {e}", args.events.display(), n + 1))?;
        census.event(&e);
        now = now.max(e.at);
        if args.chronicle {
            events.push(e);
        }
    }
    println!("report at day {}", now.0 / DAY);
    for line in report_text(&census.report(now, &limits), &cat) {
        println!("{line}");
    }
    if args.chronicle {
        println!("chronicle");
        for line in chronicle(&events, &cat) {
            println!("  {line}");
        }
    }
    Ok(())
}

/// What the events cannot show, read from the world as it stands: who holds how much, how full
/// the needs are, and the state of what everyone shares.
fn print_world(sim: &Simulation) {
    let w = &sim.world;
    let mut held: Vec<f64> = w.agents.iter().filter(|a| a.alive).map(|a| a.holdings.iter().map(|q| q.as_f64()).sum()).collect();
    held.sort_by(f64::total_cmp);
    if held.is_empty() {
        println!("holdings         nobody is alive");
    } else {
        let at = |share: f64| held[((held.len() - 1) as f64 * share).round() as usize];
        println!("holdings         units held per living agent: least {:.1}, quarter {:.1}, median {:.1}, three quarters {:.1}, most {:.1}", at(0.0), at(0.25), at(0.5), at(0.75), at(1.0));
        // As each agent feels them: reserves and security are worked out, not stored.
        let felt: Vec<Vec<f64>> = w.agents.iter().filter(|a| a.alive).map(|a| colony_core::observe(w, a.id).needs).collect();
        let fills: Vec<String> = w
            .catalogue
            .needs
            .iter()
            .enumerate()
            .map(|(n, def)| format!("{} {:.2}", def.key, felt.iter().map(|needs| needs[n]).sum::<f64>() / held.len() as f64))
            .collect();
        println!("needs            mean fill of the living: {}", fills.join(", "));
    }
    if !w.objects.is_empty() {
        let air: Vec<String> = w.air.iter().enumerate().filter(|(_, q)| q.as_f64() > 0.0).map(|(g, q)| format!("{} {:.1}", w.catalogue.goods[g].key, q.as_f64())).collect();
        let worst = w.objects.iter().filter(|o| !w.catalogue.objects[o.kind.index()].processes.is_empty()).map(|o| o.condition).fold(f64::INFINITY, f64::min);
        let worst = if worst.is_finite() { format!("{worst:.2}") } else { "no machines".to_string() };
        println!("shared           air: {}; grid {}; lowest machine condition {worst}", if air.is_empty() { "empty".to_string() } else { air.join(", ") }, if w.grid_up { "up" } else { "down" });
    }
}

fn run(args: &RunArgs) -> Result<(), String> {
    let mut sim = build(args)?;
    let limits = thresholds(&args.thresholds)?;
    // What everyone holds now is what they start with, as far as the census is concerned.
    let mut census = Census::new(&sim.world.catalogue, sim.world.agents.len() as u32);
    for agent in &sim.world.agents {
        for (g, qty) in agent.holdings.iter().enumerate() {
            census.start_with(agent.id, colony_core::GoodId(g as u16), *qty);
        }
    }
    let mut out = Output { summary: Summary::default(), census, events: create(&args.events)?, decisions: create(&args.decisions)?, write_error: None };

    let from = sim.world.now;
    let until = Minutes(from.0.saturating_add(args.days.saturating_mul(DAY)));
    let clock = Instant::now();
    match args.map_every.filter(|d| *d > 0) {
        Some(every) => {
            let mut at = from;
            while at < until {
                at = Minutes(at.0.saturating_add(every.saturating_mul(DAY)).min(until.0));
                sim.run_until(at, &mut out);
                print_map(&sim);
            }
        }
        None => sim.run_until(until, &mut out),
    }
    let seconds = clock.elapsed().as_secs_f64();

    let flushed = [out.events.as_mut().map(|f| f.flush()), out.decisions.as_mut().map(|f| f.flush())];
    for result in flushed.into_iter().flatten() {
        out.note(result);
    }
    if let Some(e) = out.write_error {
        return Err(format!("writing output failed: {e}"));
    }
    if let Some(path) = &args.save {
        fs::write(path, sim.save()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }

    print_summary(&sim, &out.summary, args, from, seconds);
    print_world(&sim);
    println!("report");
    for line in report_text(&out.census.report(sim.world.now, &limits), &sim.world.catalogue) {
        println!("  {line}");
    }
    // A run whose goods do not add up is a failed run, so that sweeps can tell by the exit status.
    sim.world.check_conservation().map_err(|e| format!("goods are not conserved: {e}"))
}

fn print_summary(sim: &Simulation, sum: &Summary, args: &RunArgs, from: Minutes, seconds: f64) {
    let w = &sim.world;
    match &args.resume {
        Some(path) => println!("resumed from     {} (day {})", path.display(), from.0 / DAY),
        None => println!("seed             {}", args.seed),
    }
    println!("simulated        {} days, now day {}", (w.now.0 - from.0) / DAY, w.now.0 / DAY);
    println!("alive            {} of {}", sim.alive(), w.agents.len());
    for (agent, at, cause) in &sum.deaths {
        let cause = cause.map_or("unknown", |n| w.catalogue.needs[n.index()].key.as_str());
        println!("  death          agent {} on day {} of {}", agent.0, at.0 / DAY, cause);
    }
    let shares = sum.action_shares();
    let shares: Vec<String> = ACTION_NAMES.iter().zip(shares).map(|(name, share)| format!("{name} {:.1}%", share * 100.0)).collect();
    println!("time spent       {}", shares.join(", "));
    println!("dissatisfaction  {:.3} (mean of the living; 0 is content)", mean_dissatisfaction(sim));
    let routines: Vec<usize> = w
        .agents
        .iter()
        .filter(|a| a.alive)
        .filter_map(|a| match sim.brain(a.id) {
            AnyBrain::Readable(b) => Some(b.routines.len()),
            _ => None,
        })
        .collect();
    if !routines.is_empty() {
        println!("routines         {:.1} per living agent", routines.iter().sum::<usize>() as f64 / routines.len() as f64);
    }
    let mut made = [0u64; 5];
    for agent in w.agents.iter() {
        if let AnyBrain::Readable(b) = sim.brain(agent.id) {
            for (total, n) in made.iter_mut().zip([b.made.habit, b.made.known, b.made.searched, b.made.experiment, b.made.idle]) {
                *total += n;
            }
        }
    }
    let all: u64 = made.iter().sum();
    if all > 0 {
        let share = |n: u64| n as f64 * 100.0 / all as f64;
        println!("decided by       habit {:.1}%, known routine {:.1}%, fresh search {:.1}%, experiment {:.1}%, nothing worth doing {:.1}%", share(made[0]), share(made[1]), share(made[2]), share(made[3]), share(made[4]));
    }
    println!("events           {}", sum.events);
    println!("decisions        {}", sum.decisions);
    println!("event hash       {:016x}", sum.hash);
    println!("wall clock       {seconds:.2} s");
    match w.check_conservation() {
        Ok(()) => println!("conservation: ok"),
        Err(e) => println!("conservation: FAILED: {e}"),
    }
}

/// Feeds the census and the fingerprint, and keeps nothing else.
struct Tally {
    census: Census,
    hash: colony_core::HashSink,
}

impl Sink for Tally {
    fn event(&mut self, e: &Event) {
        self.census.event(e);
        self.hash.event(e);
    }
    fn decision(&mut self, _: &DecisionRecord) {}
}

/// One run of a sweep: the settings changed, the seed, and what came of it.
struct SweepRun {
    changed: Vec<(String, String)>,
    seed: u64,
}

fn seeds_of(text: &str) -> Result<Vec<u64>, String> {
    let bad = || format!("--seeds wants FIRST-LAST or one number, not {text:?}");
    let (first, last) = match text.split_once('-') {
        Some((a, b)) => (a.trim().parse::<u64>().map_err(|_| bad())?, b.trim().parse::<u64>().map_err(|_| bad())?),
        None => {
            let one = text.trim().parse::<u64>().map_err(|_| bad())?;
            (one, one)
        }
    };
    if first > last { Err(bad()) } else { Ok((first..=last).collect()) }
}

/// The settings text with some entries replaced. A key the settings do not have is refused.
fn settings_with(base: &toml::Table, changed: &[(String, String)]) -> Result<String, String> {
    let mut table = base.clone();
    for (key, value) in changed {
        if !table.contains_key(key) {
            return Err(format!("the settings have no key {key:?}"));
        }
        let parsed: toml::Table = toml::from_str(&format!("x = {value}")).map_err(|e| format!("{key}={value} is not a value: {e}"))?;
        table.insert(key.clone(), parsed["x"].clone());
    }
    toml::to_string(&table).map_err(|e| e.to_string())
}

fn sweep_one(run: &SweepRun, args: &SweepArgs, base: &toml::Table, limits: &Thresholds) -> serde_json::Value {
    let clock = Instant::now();
    let changed: serde_json::Map<String, serde_json::Value> = run.changed.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect();
    let result = (|| -> Result<(colony_core::Report, u64), String> {
        let settings = parse_settings(&settings_with(base, &run.changed)?).map_err(|e| e.to_string())?;
        let (catalogue, scenario) = load_scenario(&args.scenario, &args.catalogue)?;
        let mut sim = Simulation::new(settings, catalogue, &scenario, run.seed, BrainKind::Readable);
        let mut census = Census::new(&sim.world.catalogue, sim.world.agents.len() as u32);
        for agent in &sim.world.agents {
            for (g, qty) in agent.holdings.iter().enumerate() {
                census.start_with(agent.id, colony_core::GoodId(g as u16), *qty);
            }
        }
        let mut tally = Tally { census, hash: Default::default() };
        // Conservation is checked every simulated year and at the end.
        let mut day = 0;
        while day < args.days {
            day = (day + 365).min(args.days);
            sim.run_until(Minutes(day.saturating_mul(DAY)), &mut tally);
            sim.world.check_conservation().map_err(|e| format!("goods are not conserved on day {day}: {e}"))?;
        }
        Ok((tally.census.report(sim.world.now, limits), tally.hash.hash))
    })();
    let seconds = (clock.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    match result {
        Ok((report, hash)) => serde_json::json!({ "set": changed, "seed": run.seed, "report": report, "hash": format!("{hash:016x}"), "seconds": seconds, "error": null }),
        Err(error) => serde_json::json!({ "set": changed, "seed": run.seed, "report": null, "hash": null, "seconds": null, "error": error }),
    }
}

fn sweep(args: &SweepArgs) -> Result<(), String> {
    let seeds = seeds_of(&args.seeds)?;
    let base: toml::Table = toml::from_str(&read(&args.settings)?).map_err(|e| format!("{} ({})", e, args.settings.display()))?;
    let limits = thresholds(&args.thresholds)?;
    load_scenario(&args.scenario, &args.catalogue)?;
    // Every combination of the values given, the first setting varying slowest.
    let mut combos: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for set in &args.sets {
        let (key, values) = set.split_once('=').ok_or_else(|| format!("--set wants key=v1,v2,..., not {set:?}"))?;
        if !base.contains_key(key.trim()) {
            return Err(format!("the settings have no key {:?}", key.trim()));
        }
        let values: Vec<&str> = values.split(',').map(str::trim).filter(|v| !v.is_empty()).collect();
        if values.is_empty() {
            return Err(format!("--set {set:?} names no value"));
        }
        combos = combos.iter().flat_map(|c| values.iter().map(move |v| [c.clone(), vec![(key.trim().to_string(), v.to_string())]].concat())).collect();
    }
    let runs: Vec<SweepRun> = combos.iter().flat_map(|c| seeds.iter().map(move |seed| SweepRun { changed: c.clone(), seed: *seed })).collect();

    let jobs = args.jobs.unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get())).clamp(1, runs.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let finished = std::sync::atomic::AtomicUsize::new(0);
    let out: Box<dyn Write + Send> = match &args.out {
        Some(path) => Box::new(BufWriter::new(File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?)),
        None => Box::new(std::io::stdout()),
    };
    // How many lines are written, where to, and the first error in writing.
    let written = std::sync::Mutex::new((0usize, out, None::<std::io::Error>));
    let results: Vec<std::sync::Mutex<Option<serde_json::Value>>> = runs.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let Some(run) = runs.get(i) else { break };
                    // A run that panics fails by itself: the others, and what is already done, stand.
                    let line = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sweep_one(run, args, &base, &limits))).unwrap_or_else(|_| {
                        let changed: serde_json::Map<String, serde_json::Value> = run.changed.iter().map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone()))).collect();
                        serde_json::json!({ "set": changed, "seed": run.seed, "report": null, "hash": null, "seconds": null, "error": "the run panicked" })
                    });
                    // A sign of life for runs that take hours: to the error stream, so that the
                    // lines of results stay as they are.
                    let done = finished.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    let what = if run.changed.is_empty() { String::new() } else { format!(" {}", run.changed.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ")) };
                    let how = if line["error"].is_null() { format!("{} s", line["seconds"]) } else { "failed".to_string() };
                    eprintln!("run {done} of {}: seed {}{what}, {how}", runs.len(), run.seed);
                    *results[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(line);
                    // Every line whose earlier runs are all done is written now, in run order,
                    // so that a sweep cut short keeps what it had.
                    let mut out = written.lock().unwrap_or_else(|e| e.into_inner());
                    while out.0 < results.len() {
                        let ready = results[out.0].lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let Some(line) = ready else { break };
                        if let Err(e) = writeln!(out.1, "{line}").and_then(|()| out.1.flush()) {
                            out.2.get_or_insert(e);
                        }
                        out.0 += 1;
                    }
                }
            });
        }
    });
    let lines: Vec<serde_json::Value> = results.into_iter().map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner()).unwrap_or(serde_json::Value::Null)).collect();
    if let Some(e) = written.into_inner().unwrap_or_else(|e| e.into_inner()).2 {
        return Err(format!("writing output failed: {e}"));
    }

    // How many seeds said yes to each point, per combination of settings.
    let mut table = String::from("settings | runs | failed | roles | money | population | all three\n");
    for (c, combo) in combos.iter().enumerate() {
        let mine = &lines[c * seeds.len()..(c + 1) * seeds.len()];
        let said = |point: &str| mine.iter().filter(|l| l["report"]["verdict"][point] == true).count();
        let all = mine.iter().filter(|l| ["roles", "money", "population"].iter().all(|p| l["report"]["verdict"][*p] == true)).count();
        let failed = mine.iter().filter(|l| !l["error"].is_null()).count();
        let name = if combo.is_empty() { "as shipped".to_string() } else { combo.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ") };
        table += &format!("{name} | {} | {failed} | {} | {} | {} | {all}\n", mine.len(), said("roles"), said("money"), said("population"));
    }
    // The table goes to the screen when the lines went to a file, and to the error stream otherwise,
    // so that the lines alone can be piped on.
    if args.out.is_some() { print!("{table}") } else { eprint!("{table}") }
    Ok(())
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Run(args) => run(&args),
        Command::Story(args) => story(&args),
        Command::Map(args) => map(&args),
        Command::Report(args) => report(&args),
        Command::Sweep(args) => sweep(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}
