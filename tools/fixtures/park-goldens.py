"""Reproduce the handover test vectors independently before a protocol bump.

Run with the previous and proposed versions, e.g. python3 tools/fixtures/park-goldens.py 120 121.
The first calculation must reproduce all three current vectors. This only prints
hashes for the fixed test fixture. It does not open a save, sign or edit code.
"""

import argparse
from hashlib import sha256
import re
from pathlib import Path
import subprocess


def generator_x():
    """The fixture uses scalar one, so its public point is the curve generator."""
    params = subprocess.check_output(
        ["openssl", "ecparam", "-name", "secp256k1", "-param_enc", "explicit", "-text", "-noout"],
        text=True,
    )
    point = bytes.fromhex(params.split("Generator (uncompressed):")[1].split("Order:")[0].replace(":", ""))
    if len(point) != 65 or point[0] != 4:
        raise ValueError("Unexpected curve parameters")
    return point[1:33]


def vectors(version, key, authority, local, imported):
    transfer, nonce = bytes([0x44]) * 16, bytes([0x55]) * 16
    fields = version.to_bytes(4, "little") + transfer + nonce
    generation = (7).to_bytes(4, "little")
    freeze = sha256(b"AxeNStax:handover:freeze:v1\0" + fields + authority + key + key + generation).digest()
    parked = b"AxeNStax:handover:parked:v1\0" + fields + freeze
    return [freeze, *(sha256(parked + attachment + key + key).digest() for attachment in (local, imported))]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=int)
    parser.add_argument("proposed", type=int)
    args = parser.parse_args()
    test = Path(__file__).resolve().parents[2] / "game/engine/src/handover/live/park/tests.rs"
    text = test.read_text().split("fn ordered_park_canonical_domains_match_independent_fixed_layout_goldens()")[1].split("\n}")[0]
    authority, freeze, local, message, imported, other = (
        bytes.fromhex(h) for h in re.findall(r'"([0-9a-f]{64})"', text)
    )
    fixture = (generator_x(), authority, local, imported)
    if vectors(args.previous, *fixture) != [freeze, message, other]:
        parser.error("Existing fence and messages do not match the previous protocol. Check the fixture and layouts.")
    for field, value in zip(("fence", "local", "imported"), vectors(args.proposed, *fixture)):
        print(field, value.hex())


if __name__ == "__main__":
    main()
