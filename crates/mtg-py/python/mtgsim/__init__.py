"""Python bindings for the MTGSim engine.

``MtgEnv`` is a turn based multi-agent environment in the shape of PettingZoo's AEC API.
"""

from ._native import ENGINE_VERSION, LegalActions, MtgEnv, update_cards

__all__ = ["ENGINE_VERSION", "LegalActions", "MtgEnv", "update_cards"]
