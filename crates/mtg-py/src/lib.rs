//! Python bindings for MTGSim: a turn based multi agent environment.
//!
//! The environment follows the shape of PettingZoo's AEC API without depending on it.
//! Agents are named `seat_0`, `seat_1` and so on.
//! Observations, actions and the replay are plain Python dicts and lists in the JSON shape of the
//! protocol in `docs/bot-protocol.md`.

use mtg_cards::BulkImporter;
use mtg_cards::db::CardDatabase;
use mtg_cards::scryfall::ScryfallClient;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::replay::FormatConfig;
use mtg_sim::bot::{all_legal_decisions, candidate_decisions};
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::splitmix64;
use pyo3::exceptions::{PyKeyError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple};
use pythonize::{depythonize, pythonize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

type BoxedDecisions<'a> = Box<dyn Iterator<Item = Decision> + 'a>;

self_cell::self_cell!(
    struct LegalDecisions {
        owner: Game,
        #[not_covariant]
        dependent: BoxedDecisions,
    }
);

/// A lazy iterator over every legal action of one agent.
/// It works on its own copy of the game, so stepping the environment does not disturb it.
#[pyclass(unsendable)]
struct LegalActions {
    inner: LegalDecisions,
}

#[pymethods]
impl LegalActions {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__<'py>(&mut self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        let next = self
            .inner
            .with_dependent_mut(|_, iter: &mut BoxedDecisions<'_>| iter.next());
        next.map(|decision| to_py(py, &decision)).transpose()
    }
}

fn to_py<'py, T: serde::Serialize>(py: Python<'py>, value: &T) -> PyResult<Bound<'py, PyAny>> {
    pythonize(py, value).map_err(|e| PyValueError::new_err(e.to_string()))
}

fn is_sandbox(decision: &Decision) -> bool {
    matches!(
        decision,
        Decision::CreateTokens { .. }
            | Decision::MoveObjects { .. }
            | Decision::SetLife { .. }
            | Decision::StartRecording
            | Decision::StopRecording
            | Decision::RepeatRecorded { .. }
    )
}

fn agent_name(seat: usize) -> String {
    format!("seat_{seat}")
}

fn now_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    // Below 2^53 so the seed survives a round trip through JSON and JavaScript.
    splitmix64(nanos as u64, 0) & ((1u64 << 53) - 1)
}

/// How a finished game ended.
#[derive(Clone, Debug, PartialEq)]
enum Ending {
    Running,
    Won(Option<usize>, String),
    Truncated,
}

/// A game of Magic for as many agents as its format allows, played one decision at a time.
#[pyclass(unsendable)]
struct MtgEnv {
    config: FormatConfig,
    decks: Vec<mtg_core::SeatDeck>,
    catalog: Arc<dyn mtg_core::catalog::CardCatalog>,
    max_turns: u32,
    seed: Option<u64>,
    resets: u64,
    game: Option<Game>,
    ending: Ending,
    last_seed: u64,
}

impl MtgEnv {
    fn game(&self) -> PyResult<&Game> {
        self.game
            .as_ref()
            .ok_or_else(|| PyRuntimeError::new_err("call reset() before using the environment"))
    }

    fn seat_of(&self, agent: &Bound<'_, PyAny>) -> PyResult<usize> {
        let seats = self.config.player_count;
        let seat = if let Ok(n) = agent.extract::<usize>() {
            Some(n)
        } else if let Ok(name) = agent.extract::<String>() {
            name.strip_prefix("seat_").and_then(|n| n.parse().ok())
        } else {
            None
        };
        match seat {
            Some(seat) if seat < seats => Ok(seat),
            _ => Err(PyKeyError::new_err(format!("unknown agent {agent}"))),
        }
    }

    fn deciding_seat(&self) -> Option<usize> {
        if self.ending != Ending::Running {
            return None;
        }
        self.game.as_ref()?.pending_request.as_ref()?.seat()
    }

    fn reward(&self, seat: usize) -> f64 {
        match &self.ending {
            Ending::Won(Some(winner), _) => {
                if *winner == seat {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => 0.0,
        }
    }

    fn settle(&mut self) {
        let Some(game) = &self.game else { return };
        if let Some(DecisionRequest::GameOver(over)) = &game.pending_request {
            self.ending = Ending::Won(over.winner, over.reason.clone());
        } else if game.turn_number > self.max_turns {
            self.ending = Ending::Truncated;
        }
    }

    fn info<'py>(&self, py: Python<'py>, seat: usize) -> PyResult<Bound<'py, PyDict>> {
        let game = self.game()?;
        let info = PyDict::new(py);
        info.set_item("turn", game.turn_number)?;
        info.set_item("decision_index", game.seat_view(seat).decision_index)?;
        match &self.ending {
            Ending::Running => {
                if let Some(request) = &game.pending_request
                    && request.seat() == Some(seat)
                {
                    info.set_item("decision_request", to_py(py, request)?)?;
                }
            }
            Ending::Won(winner, reason) => {
                info.set_item("winner", winner.map(agent_name))?;
                info.set_item("reason", reason)?;
            }
            Ending::Truncated => info.set_item("reason", "turn limit")?,
        }
        Ok(info)
    }

    fn per_agent<'py, T: IntoPyObject<'py>>(
        &self,
        py: Python<'py>,
        value: impl Fn(usize) -> T,
    ) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for seat in 0..self.config.player_count {
            dict.set_item(agent_name(seat), value(seat))?;
        }
        Ok(dict)
    }
}

#[pymethods]
impl MtgEnv {
    #[new]
    #[pyo3(signature = (
        decks,
        players = 2,
        seed = None,
        card_db = ".cache/cards.sqlite".to_string(),
        data_dir = "data".to_string(),
        max_turns = 60,
        format = "freeform".to_string(),
    ))]
    fn new(
        decks: Vec<String>,
        players: usize,
        seed: Option<u64>,
        card_db: String,
        data_dir: String,
        max_turns: u32,
        format: String,
    ) -> PyResult<Self> {
        let format_key = mtg_cards::FormatKey::from_str_key(&format)
            .ok_or_else(|| PyValueError::new_err(format!("unknown format '{format}'")))?;
        let preset = format_key.format(players);
        if !preset.players.contains(&players) || players < 2 {
            return Err(PyValueError::new_err(format!(
                "players must be {} to {} for {}",
                (*preset.players.start()).max(2),
                preset.players.end(),
                format_key.display_name()
            )));
        }
        if decks.len() != players && decks.len() != 1 {
            return Err(PyValueError::new_err(format!(
                "give one deck per player ({players}) or a single deck for every seat"
            )));
        }
        let db = CardDatabase::open(&PathBuf::from(&card_db))
            .map_err(|e| PyRuntimeError::new_err(format!("cannot open {card_db}: {e}")))?;
        let data_dir = PathBuf::from(data_dir);
        let loaded = decks
            .iter()
            .map(|source| load_deck(source, &data_dir, &db))
            .collect::<Result<Vec<_>, _>>()
            .map_err(PyValueError::new_err)?;
        let catalog = build_catalog_for_decks(&db, &loaded).map_err(PyRuntimeError::new_err)?;
        let decks = (0..players)
            .map(|seat| loaded[seat.min(loaded.len() - 1)].seat_deck())
            .collect();
        Ok(Self {
            config: preset.game,
            decks,
            catalog,
            max_turns,
            seed,
            resets: 0,
            game: None,
            ending: Ending::Running,
            last_seed: 0,
        })
    }

    /// Starts a new game.
    /// Without a seed, the environment seed (or the clock) decides; the same seeds give the same games.
    #[pyo3(signature = (seed = None))]
    fn reset(&mut self, seed: Option<u64>) -> PyResult<()> {
        let seed = match (seed, self.seed) {
            (Some(seed), _) => seed,
            (None, Some(base)) => splitmix64(base, self.resets),
            (None, None) => now_seed(),
        };
        self.resets += 1;
        let mut game = Game::new(
            self.config.clone(),
            self.decks.clone(),
            seed,
            self.catalog.clone(),
        )
        .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        game.advance();
        self.game = Some(game);
        self.ending = Ending::Running;
        self.last_seed = seed;
        self.settle();
        Ok(())
    }

    /// The seed of the current game.
    #[getter]
    fn game_seed(&self) -> u64 {
        self.last_seed
    }

    #[getter]
    fn possible_agents(&self) -> Vec<String> {
        (0..self.config.player_count).map(agent_name).collect()
    }

    /// The agents still playing; empty before `reset()` and once the game is over.
    #[getter]
    fn agents(&self) -> Vec<String> {
        if self.game.is_some() && self.ending == Ending::Running {
            self.possible_agents()
        } else {
            Vec::new()
        }
    }

    /// The agent that has to decide now, or `None` before `reset()` and after the game is over.
    #[getter]
    fn agent_selection(&self) -> Option<String> {
        self.deciding_seat().map(agent_name)
    }

    /// What the agent can see: its seat view as a dict.
    /// Cards that the agent cannot see are hidden.
    fn observe<'py>(
        &self,
        py: Python<'py>,
        agent: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let seat = self.seat_of(agent)?;
        to_py(py, &self.game()?.seat_view(seat))
    }

    /// A bounded list of legal actions, as dicts, for the deciding agent.
    /// The list is empty for an agent that does not decide now.
    fn legal_actions<'py>(
        &self,
        py: Python<'py>,
        agent: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyList>> {
        let seat = self.seat_of(agent)?;
        let list = PyList::empty(py);
        if self.deciding_seat() == Some(seat) {
            for decision in candidate_decisions(self.game()?) {
                list.append(to_py(py, &decision)?)?;
            }
        }
        Ok(list)
    }

    /// A lazy iterator over every legal action, which can be huge for counted piles.
    fn all_legal_actions(&self, agent: &Bound<'_, PyAny>) -> PyResult<LegalActions> {
        let seat = self.seat_of(agent)?;
        let mut game = self.game()?.clone();
        if self.deciding_seat() != Some(seat) {
            game.pending_request = None;
        }
        Ok(LegalActions {
            inner: LegalDecisions::new(game, |game| Box::new(all_legal_decisions(game))),
        })
    }

    /// Plays one action for the deciding agent.
    /// An action that the engine refuses raises `ValueError` and leaves the game unchanged.
    fn step(&mut self, action: &Bound<'_, PyAny>) -> PyResult<()> {
        if self.ending != Ending::Running {
            return Err(PyRuntimeError::new_err(
                "the game is over; call reset() to start a new one",
            ));
        }
        let decision: Decision = depythonize(action)
            .map_err(|e| PyValueError::new_err(format!("not a decision: {e}")))?;
        if is_sandbox(&decision) {
            return Err(PyValueError::new_err(
                "sandbox decisions are not allowed in an environment",
            ));
        }
        let game = self
            .game
            .as_mut()
            .ok_or_else(|| PyRuntimeError::new_err("call reset() before step()"))?;
        game.submit(decision)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        game.advance();
        self.settle();
        Ok(())
    }

    /// `(observation, reward, termination, truncation, info)` for an agent, by default the one
    /// that decides now (or `seat_0` when the game is over).
    #[pyo3(signature = (agent = None))]
    fn last<'py>(
        &self,
        py: Python<'py>,
        agent: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let seat = match agent {
            Some(agent) => self.seat_of(agent)?,
            None => self.deciding_seat().unwrap_or(0),
        };
        let observation = to_py(py, &self.game()?.seat_view(seat))?;
        let over = matches!(self.ending, Ending::Won(..));
        let truncated = self.ending == Ending::Truncated;
        let info = self.info(py, seat)?;
        PyTuple::new(
            py,
            [
                observation,
                self.reward(seat).into_pyobject(py)?.into_any(),
                pyo3::types::PyBool::new(py, over).to_owned().into_any(),
                pyo3::types::PyBool::new(py, truncated)
                    .to_owned()
                    .into_any(),
                info.into_any(),
            ],
        )
    }

    /// Reward of each agent: 1 for the winner and -1 for the others at the end, otherwise 0.
    #[getter]
    fn rewards<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.per_agent(py, |seat| self.reward(seat))
    }

    #[getter]
    fn terminations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let over = matches!(self.ending, Ending::Won(..));
        self.per_agent(py, |_| over)
    }

    #[getter]
    fn truncations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let truncated = self.ending == Ending::Truncated;
        self.per_agent(py, |_| truncated)
    }

    #[getter]
    fn infos<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let infos = PyDict::new(py);
        for seat in 0..self.config.player_count {
            infos.set_item(agent_name(seat), self.info(py, seat)?)?;
        }
        Ok(infos)
    }

    /// The game so far as a replay file dict, which `mtg-sim` and the replay viewer can open.
    fn replay<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        to_py(py, &self.game()?.to_replay_file())
    }
}

/// Downloads or refreshes the card database, as `cargo xtask cards-update` does.
/// `api_base` points at another Scryfall compatible server, such as the fake one used in tests.
#[pyfunction]
#[pyo3(signature = (card_db, cache_dir, api_base = None))]
fn update_cards(card_db: &str, cache_dir: &str, api_base: Option<&str>) -> PyResult<()> {
    let db = CardDatabase::open(&PathBuf::from(card_db))
        .map_err(|e| PyRuntimeError::new_err(format!("cannot open {card_db}: {e}")))?;
    let client = ScryfallClient::new(api_base);
    BulkImporter::new(&client, &db, &PathBuf::from(cache_dir))
        .update(|_| {})
        .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
    Ok(())
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<MtgEnv>()?;
    m.add_class::<LegalActions>()?;
    m.add_function(wrap_pyfunction!(update_cards, m)?)?;
    m.add("ENGINE_VERSION", mtg_core::ENGINE_VERSION)?;
    Ok(())
}
