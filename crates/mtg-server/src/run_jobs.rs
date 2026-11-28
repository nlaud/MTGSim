//! Runs of the simulator that the server starts, stops and deletes.
//!
//! A run started here writes the same run folder as `mtg-sim run --out`, in the server's runs
//! directory. One run plays at a time, on every core but one, so the server stays responsive.

use crate::runs::{RUN_PACK_FILE, valid_run_name};
use crate::{AppState, error_response};
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use mtg_cards::deck_store::is_valid_slug;
use mtg_sim::cli::RunArgs;
use mtg_sim::output::{RunReport, SUMMARY_FILE};
use mtg_sim::run::{RunControl, prepare};
use mtg_sim::stdio_bot::BUILTIN_BOTS;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

/// The most games one run started from the server may play.
pub const MAX_RUN_GAMES: u64 = 10_000_000;

/// A request to start a run.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StartRunRequest {
    /// The run folder name: letters, digits, `-`, `_`, `.` and spaces, starting and ending with a
    /// letter or digit.
    pub name: String,
    /// Deck slugs of the deck store. A pool with more decks than seats plays every pod.
    pub decks: Vec<String>,
    /// A built-in bot for every deck, or one bot for all decks.
    pub bots: Vec<String>,
    pub players: usize,
    pub format: String,
    #[ts(type = "number")]
    pub games: u64,
    #[ts(type = "number")]
    pub seed: u64,
    /// The keep policy of the replays: `all`, `none`, `sample:<n>` or `filter:<terms>`.
    pub keep: String,
}

/// A request to rename a run folder.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct RenameRunRequest {
    /// The new folder name, with the rules of a new run name.
    pub name: String,
}

/// How far a run that the server plays has come.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RunProgress {
    #[ts(type = "number")]
    pub done: u64,
    #[ts(type = "number")]
    pub total: u64,
    pub games_per_second: f64,
    /// A stop was asked for: the games already started are finishing.
    pub stopping: bool,
}

/// The state of one run: its summary when it finished, or its progress while it plays.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RunStatus {
    /// The `summary.json` of a finished or stopped run.
    pub report: Option<RunReport>,
    /// Set while the server plays the run.
    pub progress: Option<RunProgress>,
    /// Why the run failed when the server played it, or why its summary is not readable.
    pub error: Option<String>,
}

/// The facts of a run that the server plays, for the run list.
#[derive(Debug, Clone)]
pub struct ActiveRun {
    pub started_at: SystemTime,
    pub decks: usize,
    pub players: usize,
    pub bots: Vec<String>,
    pub progress: RunProgress,
}

struct Job {
    control: Arc<RunControl>,
    total: u64,
    started: Instant,
    started_at: SystemTime,
    decks: usize,
    players: usize,
    bots: Vec<String>,
    /// Set when the run failed. A failed job stays until its run is deleted or started again.
    error: Option<String>,
}

impl Job {
    fn is_running(&self) -> bool {
        self.error.is_none()
    }

    fn progress(&self) -> RunProgress {
        let done = self.control.games_done();
        let seconds = self.started.elapsed().as_secs_f64();
        RunProgress {
            done,
            total: self.total,
            games_per_second: if seconds > 0.0 {
                done as f64 / seconds
            } else {
                0.0
            },
            stopping: self.control.is_stopped(),
        }
    }
}

/// The runs that the server plays or that failed, by run name.
#[derive(Clone, Default)]
pub struct RunJobs {
    jobs: Arc<Mutex<HashMap<String, Job>>>,
}

impl RunJobs {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The run of this name while the server plays it.
    pub fn active(&self, name: &str) -> Option<ActiveRun> {
        let jobs = self.lock();
        let job = jobs.get(name).filter(|j| j.is_running())?;
        Some(ActiveRun {
            started_at: job.started_at,
            decks: job.decks,
            players: job.players,
            bots: job.bots.clone(),
            progress: job.progress(),
        })
    }

    /// Every run that the server plays now, by name.
    pub fn active_names(&self) -> Vec<String> {
        self.lock()
            .iter()
            .filter(|(_, j)| j.is_running())
            .map(|(n, _)| n.clone())
            .collect()
    }

    fn status(&self, name: &str) -> (Option<RunProgress>, Option<String>) {
        let jobs = self.lock();
        match jobs.get(name) {
            Some(job) if job.is_running() => (Some(job.progress()), None),
            Some(job) => (None, job.error.clone()),
            None => (None, None),
        }
    }
}

/// Whether a new run folder name is safe on every file system: a valid run name that starts and
/// ends with a letter or digit (Windows drops a trailing dot or space).
fn valid_new_run_name(name: &str) -> bool {
    valid_run_name(name)
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name.ends_with(|c: char| c.is_ascii_alphanumeric())
}

/// Why a name is not a valid new run name.
const RUN_NAME_RULE: &str = "Run names use letters, digits, '-', '_', '.' and spaces, and start and end with a letter or digit";

fn check_request(req: &StartRunRequest) -> Result<(), String> {
    if !valid_new_run_name(&req.name) {
        return Err(RUN_NAME_RULE.to_string());
    }
    if req.decks.is_empty() {
        return Err("Choose at least one deck".to_string());
    }
    if let Some(bad) = req.decks.iter().find(|d| !is_valid_slug(d)) {
        return Err(format!("Invalid deck slug '{bad}'"));
    }
    if req.bots.is_empty() {
        return Err("Choose a bot".to_string());
    }
    if let Some(bad) = req
        .bots
        .iter()
        .find(|b| !BUILTIN_BOTS.contains(&b.as_str()))
    {
        return Err(format!(
            "Unknown bot '{bad}', expected one of: {}",
            BUILTIN_BOTS.join(", ")
        ));
    }
    if !(1..=MAX_RUN_GAMES).contains(&req.games) {
        return Err(format!("A run plays 1 to {MAX_RUN_GAMES} games"));
    }
    Ok(())
}

fn run_args(req: &StartRunRequest, state: &AppState, out: PathBuf) -> RunArgs {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    RunArgs {
        deck: req.decks.clone(),
        bot: req.bots.clone(),
        players: req.players,
        format: req.format.clone(),
        games: req.games,
        seed: req.seed,
        threads: Some(cores.saturating_sub(1).max(1)),
        max_turns: 60,
        max_decisions: 20_000,
        max_step_decisions: 200,
        keep: Some(req.keep.clone()),
        out: Some(out),
        output: "json".to_string(),
        cache_dir: state.options.cache_dir.clone(),
        data_dir: state.options.data_dir.clone(),
        server_url: String::new(),
    }
}

/// `POST /api/runs`: starts a run in the runs directory. Answers 201 with the run's status.
pub async fn handle_run_start(
    State(state): State<AppState>,
    Json(req): Json<StartRunRequest>,
) -> Response {
    if let Err(e) = check_request(&req) {
        return error_response(StatusCode::BAD_REQUEST, &e);
    }
    let worker = state.clone();
    match tokio::task::spawn_blocking(move || start_run(&worker, req)).await {
        Ok(Ok(status)) => (StatusCode::CREATED, Json(status)).into_response(),
        Ok(Err((code, e))) => error_response(code, &e),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Starting the run failed"),
    }
}

fn start_run(state: &AppState, req: StartRunRequest) -> Result<RunStatus, (StatusCode, String)> {
    let conflict = |e: &str| (StatusCode::CONFLICT, e.to_string());
    let runs_dir = &state.options.runs_dir;
    let dir = runs_dir.join(&req.name);
    if dir.exists() {
        return Err(conflict("A run with this name already exists"));
    }
    if !state.run_jobs.active_names().is_empty() {
        return Err(conflict(
            "Another run is playing. Stop it or wait for it to finish",
        ));
    }
    for slug in &req.decks {
        match state.deck_store.get(slug) {
            Ok(Some(_)) => {}
            Ok(None) => {
                return Err((StatusCode::BAD_REQUEST, format!("Deck '{slug}' not found")));
            }
            Err(e) => return Err((StatusCode::INTERNAL_SERVER_ERROR, e)),
        }
    }
    let prepared =
        prepare(run_args(&req, state, dir.clone())).map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let mut jobs = state.run_jobs.lock();
    if jobs.values().any(Job::is_running) {
        return Err(conflict(
            "Another run is playing. Stop it or wait for it to finish",
        ));
    }
    std::fs::create_dir_all(runs_dir)
        .and_then(|()| std::fs::create_dir(&dir))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => conflict("A run with this name already exists"),
            _ => (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Cannot create the run folder: {e}"),
            ),
        })?;
    let control = Arc::new(RunControl::new());
    let job = Job {
        control: Arc::clone(&control),
        total: req.games,
        started: Instant::now(),
        started_at: SystemTime::now(),
        decks: prepared.deck_slugs().len(),
        players: req.players,
        bots: prepared.bot_names(),
        error: None,
    };
    let progress = job.progress();
    jobs.insert(req.name.clone(), job);
    drop(jobs);

    let run_jobs = state.run_jobs.clone();
    let name = req.name.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("run {name}"))
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mtg_sim::run::execute(prepared, &control, |_, _| {})
            }))
            .unwrap_or_else(|_| Err("The run stopped on an internal error".to_string()));
            let mut jobs = run_jobs.lock();
            match result {
                Ok(_) => {
                    jobs.remove(&name);
                }
                Err(e) => {
                    if let Some(job) = jobs.get_mut(&name) {
                        job.error = Some(format!("The run failed: {e}"));
                    }
                }
            }
        });
    if let Err(e) = spawned {
        state.run_jobs.lock().remove(&req.name);
        let _ = std::fs::remove_dir(&dir);
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Cannot start the run: {e}"),
        ));
    }
    Ok(RunStatus {
        report: None,
        progress: Some(progress),
        error: None,
    })
}

/// The folder of a run, when the name is valid and the folder is a run inside the runs directory.
fn run_dir(runs_dir: &Path, name: &str) -> Result<PathBuf, Box<Response>> {
    if !valid_run_name(name) {
        return Err(Box::new(error_response(
            StatusCode::BAD_REQUEST,
            "Invalid run name",
        )));
    }
    let dir = runs_dir.join(name);
    let inside = match (dir.canonicalize(), runs_dir.canonicalize()) {
        (Ok(d), Ok(root)) => d.starts_with(&root) && d != root,
        _ => false,
    };
    if !inside || !dir.is_dir() {
        return Err(Box::new(error_response(
            StatusCode::NOT_FOUND,
            "Run not found",
        )));
    }
    Ok(dir)
}

/// `GET /api/runs/{run}/status`: the summary of a finished run, or the progress of a playing one.
pub async fn handle_run_status(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
) -> Response {
    let dir = match run_dir(&state.options.runs_dir, &run) {
        Ok(dir) => dir,
        Err(r) => return *r,
    };
    let (progress, mut error) = state.run_jobs.status(&run);
    let read = tokio::task::spawn_blocking(move || {
        if dir.join(SUMMARY_FILE).is_file() {
            RunReport::read(&dir).map(Some)
        } else {
            Ok(None)
        }
    })
    .await;
    let report = match read {
        Ok(Ok(report)) => report,
        // The games of a run stay readable when its summary is not, for example a summary of an
        // older version.
        Ok(Err(e)) => {
            error = Some(format!("The summary of this run is not readable: {e}"));
            None
        }
        Err(_) => {
            return error_response(StatusCode::INTERNAL_SERVER_ERROR, "Reading the run failed");
        }
    };
    Json(RunStatus {
        report,
        progress,
        error,
    })
    .into_response()
}

/// `POST /api/runs/{run}/stop`: asks a playing run to stop. The games already started finish,
/// and the run folder then holds the games played.
pub async fn handle_run_stop(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
) -> Response {
    let jobs = state.run_jobs.lock();
    match jobs.get(&run).filter(|j| j.is_running()) {
        Some(job) => {
            job.control.stop();
            (StatusCode::ACCEPTED, Json(job.progress())).into_response()
        }
        None => error_response(StatusCode::NOT_FOUND, "This run is not playing"),
    }
}

/// `DELETE /api/runs/{run}`: deletes a run folder with its replays and statistics.
pub async fn handle_run_delete(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
) -> Response {
    let dir = match run_dir(&state.options.runs_dir, &run) {
        Ok(dir) => dir,
        Err(r) => return *r,
    };
    {
        let mut jobs = state.run_jobs.lock();
        if jobs.get(&run).is_some_and(Job::is_running) {
            return error_response(
                StatusCode::CONFLICT,
                "This run is playing. Stop it before you delete it",
            );
        }
        // A failed run may have left a folder with no files in it.
        let failed = jobs.remove(&run).is_some();
        if !failed && !dir.join(RUN_PACK_FILE).is_file() && !dir.join(SUMMARY_FILE).is_file() {
            return error_response(StatusCode::NOT_FOUND, "Run not found");
        }
    }
    state.packs.forget_run(&run);
    match tokio::task::spawn_blocking(move || std::fs::remove_dir_all(&dir)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err(e)) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Cannot delete the run: {e}"),
        ),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Deleting the run failed"),
    }
}

/// `PATCH /api/runs/{run}`: renames a run folder. A run that plays keeps its name until it ends.
pub async fn handle_run_rename(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
    Json(req): Json<RenameRunRequest>,
) -> Response {
    let dir = match run_dir(&state.options.runs_dir, &run) {
        Ok(dir) => dir,
        Err(r) => return *r,
    };
    if !valid_new_run_name(&req.name) {
        return error_response(StatusCode::BAD_REQUEST, RUN_NAME_RULE);
    }
    if req.name == run {
        return StatusCode::NO_CONTENT.into_response();
    }
    match tokio::task::spawn_blocking(move || rename_run(&state, &run, &dir, &req.name)).await {
        Ok(Ok(())) => StatusCode::NO_CONTENT.into_response(),
        Ok(Err((code, e))) => error_response(code, &e),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Renaming the run failed"),
    }
}

fn rename_run(
    state: &AppState,
    run: &str,
    dir: &Path,
    name: &str,
) -> Result<(), (StatusCode, String)> {
    let target = state.options.runs_dir.join(name);
    // The lock keeps a run from starting with the new name while the folder moves.
    let mut jobs = state.run_jobs.lock();
    if jobs.get(run).is_some_and(Job::is_running) {
        return Err((
            StatusCode::CONFLICT,
            "This run is playing. Stop it or wait for it to finish before you rename it"
                .to_string(),
        ));
    }
    // A name that changes only in case is the same folder on a file system that ignores case.
    let same_folder = target.canonicalize().ok() == dir.canonicalize().ok();
    if target.exists() && !same_folder {
        return Err((
            StatusCode::CONFLICT,
            "A run with this name already exists".to_string(),
        ));
    }
    // The open pack holds the file, and Windows cannot move a folder with an open file in it.
    state.packs.forget_run(run);
    std::fs::rename(dir, &target).map_err(|e| {
        // Windows cannot move a folder while another program, such as a second server on the
        // same runs folder, has a file of it open.
        let hint = if e.kind() == std::io::ErrorKind::PermissionDenied {
            ". Another program may have a file of this run open"
        } else {
            ""
        };
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Cannot rename the run: {e}{hint}"),
        )
    })?;
    // A failed run keeps its error under the new name.
    if let Some(job) = jobs.remove(run) {
        jobs.insert(name.to_string(), job);
    }
    Ok(())
}
