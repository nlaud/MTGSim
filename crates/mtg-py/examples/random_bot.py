"""Plays random games through the environment loop.

Run from the repository root with the card database and a deck at hand:

    uv run --project crates/mtg-py python crates/mtg-py/examples/random_bot.py my-deck
"""

import random
import sys

from mtgsim import MtgEnv


def play_game(env: MtgEnv, rng: random.Random, seed: int) -> dict:
    env.reset(seed=seed)
    while env.agent_selection is not None:
        agent = env.agent_selection
        actions = env.legal_actions(agent)
        env.step(rng.choice(actions))
    return env.infos["seat_0"]


def main() -> None:
    deck = sys.argv[1] if len(sys.argv) > 1 else "synthetic-balanced"
    players = int(sys.argv[2]) if len(sys.argv) > 2 else 2
    games = int(sys.argv[3]) if len(sys.argv) > 3 else 5
    env = MtgEnv([deck], players=players)
    rng = random.Random(1)
    for game in range(games):
        info = play_game(env, rng, seed=game)
        print(f"game {game}: turn {info['turn']}, winner {info.get('winner')}, rewards {env.rewards}")


if __name__ == "__main__":
    main()
