import copy
import random

import mtgsim
import pytest


def play(env, rng, seed=None):
    env.reset(seed=seed)
    steps = 0
    while env.agent_selection is not None:
        agent = env.agent_selection
        actions = env.legal_actions(agent)
        assert actions, "a pending request always has a legal action"
        env.step(rng.choice(actions))
        steps += 1
        assert steps < 20000, "the game never ended"
    return steps


@pytest.mark.parametrize("players", [2, 3, 4])
def test_a_full_game_for_every_seat_count(make_env, players):
    env = make_env(players=players, max_turns=40)
    assert env.agents == []
    play(env, random.Random(players), seed=100 + players)
    assert env.agents == []
    assert env.possible_agents == [f"seat_{n}" for n in range(players)]
    assert set(env.rewards) == set(env.possible_agents)
    if all(env.terminations.values()):
        assert not any(env.truncations.values())
        assert max(env.rewards.values()) in (0.0, 1.0)
    else:
        assert all(env.truncations.values())
        assert all(r == 0.0 for r in env.rewards.values())
    obs, _reward, termination, truncation, info = env.last("seat_0")
    assert obs["viewerSeat"] == 0
    assert termination != truncation
    assert "turn" in info


def test_the_same_seed_gives_the_same_game(make_env):
    first = make_env(max_turns=30)
    second = make_env(max_turns=30)
    play(first, random.Random(7), seed=55)
    play(second, random.Random(7), seed=55)
    assert first.replay() == second.replay()
    assert first.game_seed == 55


def test_environment_seed_derives_game_seeds(make_env):
    seeds = []
    for _ in range(2):
        env = make_env(seed=9, max_turns=10)
        env.reset()
        first = env.game_seed
        env.reset()
        seeds.append((first, env.game_seed))
    assert seeds[0] == seeds[1]
    assert seeds[0][0] != seeds[0][1]


def test_observe_hides_other_seats(make_env):
    env = make_env(players=3)
    env.reset(seed=3)
    for me in range(3):
        view = env.observe(f"seat_{me}")
        assert view["viewerSeat"] == me
        for seat, player in enumerate(view["players"]):
            assert int(player["handCount"]) == 7
            if seat == me:
                assert player["hand"], "a seat sees its own hand"
            else:
                # Other seats show how many cards they hold, never which.
                assert player["hand"] is None


def test_legal_actions_are_accepted_and_all_legal_actions_is_lazy(make_env):
    env = make_env()
    env.reset(seed=11)
    agent = env.agent_selection
    candidates = env.legal_actions(agent)
    everything = env.all_legal_actions(agent)
    first = next(everything)
    total = [first, *everything]
    for action in candidates:
        assert action in total
    other = "seat_1" if agent == "seat_0" else "seat_0"
    assert env.legal_actions(other) == []
    assert list(env.all_legal_actions(other)) == []
    env.step(candidates[0])


def test_a_refused_action_raises_and_keeps_the_game(make_env):
    env = make_env()
    env.reset(seed=2)
    before = env.replay()
    with pytest.raises(ValueError):
        env.step({"action": "chooseFace", "choiceIndex": 99})
    with pytest.raises(ValueError):
        env.step({"nonsense": True})
    with pytest.raises(ValueError):
        env.step({"action": "setLife", "seat": 0, "life": 100})
    assert env.replay() == before


def test_replay_round_trips(make_env):
    env = make_env(max_turns=10)
    play(env, random.Random(1), seed=4)
    replay = env.replay()
    assert replay["seed"] == 4
    assert replay["config"]["playerCount"] == 2
    assert len(replay["decks"]) == 2
    assert copy.deepcopy(replay) == replay


def test_stepping_a_finished_game_raises(make_env):
    env = make_env(max_turns=2)
    play(env, random.Random(1), seed=6)
    with pytest.raises(RuntimeError):
        env.step({"action": "passPriority"})


def test_bad_arguments(make_env, env_files):
    # The format sets how many players a game can have: Freeform up to 8, Modern up to 6.
    with pytest.raises(ValueError):
        mtgsim.MtgEnv(["synthetic-balanced"], players=9, **env_files)
    with pytest.raises(ValueError):
        mtgsim.MtgEnv(["synthetic-balanced"], players=7, format="modern", **env_files)
    with pytest.raises(ValueError):
        mtgsim.MtgEnv(["synthetic-balanced"], format="no-such-format", **env_files)
    with pytest.raises(ValueError):
        mtgsim.MtgEnv(["synthetic-balanced", "synthetic-balanced"], players=3, **env_files)
    with pytest.raises(ValueError):
        mtgsim.MtgEnv(["no-such-deck"], **env_files)
    env = make_env()
    env.reset(seed=1)
    with pytest.raises(KeyError):
        env.observe("seat_9")
