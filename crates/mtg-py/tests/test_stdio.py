"""The stdio example and the stdio bot of `mtg-sim`, both speaking the line protocol."""

import json
import random
import subprocess
import sys
from pathlib import Path

EXAMPLE = Path(__file__).resolve().parents[1] / "examples" / "stdio_bot.py"


def lines(*messages):
    return "".join(json.dumps(m) + "\n" for m in messages)


def test_the_stdio_example_answers_decision_requests():
    priority = {
        "kind": "priority",
        "seat": 1,
        "actions": [
            {"kind": "castSpell", "groupId": 7},
            {"kind": "playLand", "groupId": 3},
        ],
    }
    view = {"viewerSeat": 1}
    mulligan = {"kind": "mulligan", "mulliganCount": 0}
    result = subprocess.run(
        [sys.executable, str(EXAMPLE)],
        input=lines(
            {"type": "hello", "protocolVersion": 1, "seat": 1, "playerCount": 2},
            {"type": "seatView", "view": view, "decisionRequest": priority},
            {"type": "seatView", "view": view, "decisionRequest": {**mulligan, "seat": 0}},
            {"type": "seatView", "view": view, "decisionRequest": {**mulligan, "seat": 1}},
        ),
        capture_output=True,
        text=True,
        check=True,
        timeout=60,
    )
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    assert replies == [
        {"type": "decision", "decision": {"action": "playLand", "groupId": 3}},
        {"type": "decision", "decision": {"action": "keep"}},
    ]


def test_the_mtg_sim_stdio_bot_speaks_the_same_protocol(mtg_sim, make_env):
    """The hidden `mtg-sim stdio-bot` answers every request of a game that Python hosts."""
    env = make_env(players=3, max_turns=15)
    env.reset(seed=12)
    bot = subprocess.Popen(
        [str(mtg_sim), "stdio-bot", "--bot", "heuristic"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    )
    rng = random.Random(2)
    asked = 0
    try:
        bot.stdin.write(lines({"type": "hello", "protocolVersion": 1, "seat": 0, "playerCount": 3}))
        while env.agent_selection is not None:
            agent = env.agent_selection
            if agent == "seat_0":
                _, _, _, _, info = env.last(agent)
                message = {
                    "type": "seatView",
                    "view": env.observe(agent),
                    "decisionRequest": info["decision_request"],
                }
                bot.stdin.write(lines(message))
                bot.stdin.flush()
                reply = json.loads(bot.stdout.readline())
                assert reply["type"] == "decision"
                asked += 1
                try:
                    env.step(reply["decision"])
                except ValueError:
                    # The engine refuses a bad answer, and the host plays a legal one instead.
                    env.step(rng.choice(env.legal_actions(agent)))
            else:
                env.step(rng.choice(env.legal_actions(agent)))
    finally:
        bot.stdin.close()
        assert bot.wait(timeout=30) == 0
    assert asked > 5
