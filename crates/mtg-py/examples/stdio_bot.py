"""A bot for the MTGSim stdio protocol (see docs/bot-protocol.md).

``mtg-sim`` starts the process, sends one JSON message a line on stdin and reads one decision
line on stdout.
The bot plays a land when it can, otherwise a spell, and otherwise passes.
It ends when stdin closes, which is when the game is over.
"""

import json
import sys


def choose(request: dict) -> dict:
    kind = request["kind"]
    if kind == "mulligan":
        return {"action": "keep"}
    if kind == "londonMulliganBottom":
        return {"action": "londonMulliganBottom", "cardIds": (request["cards"] * request["count"])[: request["count"]]}
    if kind == "discardToHandSize":
        return {"action": "discard", "cardIds": (request["cards"] * request["count"])[: request["count"]]}
    if kind == "priority":
        actions = [a for a in request["actions"] if a["kind"] != "activateAbility"]
        for wanted in ("playLand", "castSpell"):
            for action in actions:
                if action["kind"] == wanted:
                    return {"action": wanted, "groupId": action["groupId"]}
        return {"action": "passPriority"}
    if kind == "chooseTargets":
        return {"action": "chooseTargets", "targets": [choices[0] for choices in request["legalChoices"]]}
    if kind == "payMana":
        return {"action": "payMana", "auto": True}
    if kind == "declareAttackers":
        return {"action": "declareAttackers", "attacks": []}
    if kind == "declareBlockers":
        return {"action": "declareBlockers", "blocks": []}
    # Anything else gets a pass; the engine refuses it and plays a legal decision instead.
    return {"action": "passPriority"}


def main() -> None:
    seat = None
    for line in sys.stdin:
        message = json.loads(line)
        if message["type"] == "hello":
            seat = message["seat"]
        elif message["type"] == "seatView":
            request = message.get("decisionRequest")
            if request and request.get("seat") == seat:
                reply = {"type": "decision", "decision": choose(request)}
                print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    main()
