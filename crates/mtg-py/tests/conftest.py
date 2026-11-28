"""Fixtures: a card database imported from the invented cards of fake-scryfall."""

import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

import mtgsim

REPO = Path(__file__).resolve().parents[3]
EXE = ".exe" if sys.platform == "win32" else ""

DECK = """\
8 Synthetic Forest
8 Synthetic Mountain
5 Synthetic Trampler
5 Synthetic Bear
6 Synthetic Goblin
8 Synthetic Bolt
"""


def build(package: str) -> Path:
    """Builds a workspace binary with cargo and returns its path."""
    target = Path(os.environ.get("CARGO_TARGET_DIR", REPO / "target"))
    subprocess.run(["cargo", "build", "-p", package], cwd=REPO, check=True)
    return target / "debug" / f"{package}{EXE}"


@pytest.fixture(scope="session")
def mtg_sim() -> Path:
    return build("mtg-sim")


@pytest.fixture(scope="session")
def env_files(tmp_path_factory):
    """Imports the invented cards and writes one deck; returns the database and data folders."""
    fake = build("fake-scryfall")
    root = tmp_path_factory.mktemp("mtgsim")
    server = subprocess.Popen([str(fake), "--port", "0"], stdout=subprocess.PIPE, text=True)
    try:
        line = server.stdout.readline()
        match = re.search(r"http://127\.0\.0\.1:(\d+)", line)
        assert match, f"fake-scryfall did not start: {line!r}"
        mtgsim.update_cards(
            str(root / "cards.sqlite"),
            str(root / "cache"),
            f"http://127.0.0.1:{match.group(1)}",
        )
    finally:
        server.terminate()
        server.wait()
    decks = root / "data" / "decks"
    decks.mkdir(parents=True)
    (decks / "synthetic-balanced.txt").write_text("Deck\n" + DECK)
    return {"card_db": str(root / "cards.sqlite"), "data_dir": str(root / "data")}


@pytest.fixture
def make_env(env_files):
    def make(players=2, **kwargs):
        return mtgsim.MtgEnv(["synthetic-balanced"], players=players, **env_files, **kwargs)

    return make
