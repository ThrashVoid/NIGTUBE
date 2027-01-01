#!/usr/bin/env python3
"""Makes assets/headphones/presets.bin, the headphone settings SkewPlay offers.

Usage: python3 -I scripts/headphones.py <database_v1.jsonl> <out.bin>

The input is dist/database_v1.jsonl of https://github.com/opra-project/OPRA (data under
CC BY-SA 4.0; so is the output, see assets/headphones/README.md). One curve is kept for each
model and variant (earpads, noise cancelling...), from the source that measures most carefully.

The file: "SKHP", version 1; the number of sources (u8) and their names (u8 length, UTF-8);
then the models by name: name and variant (u8 length, UTF-8), source (u8), level in 0.01 dB (i16), number
of filters (u8), and for each filter its kind (u8: 0 bell, 1 low shelf, 2 high shelf), its
frequency in Hz (u16), gain in 0.01 dB (i16) and Q in 0.01 (u16). Little-endian.
"""
import json, re, struct, sys

MOST = 10
KINDS = {"peak_dip": 0, "low_shelf": 1, "high_shelf": 2}
# Best first. oratory1990's own curves come before those AutoEQ computed.
SOURCES = ["oratory1990", "crinacle", "Rtings", "Innerfidelity", "Super Review", "HypetheSonics", "Kuulokenurkka", "ToneDeafMonk", "Jaytiss"]


def read(eq):
    """The credit, the variant (earpads, noise cancelling...) and how good the source is."""
    author, details = eq["author"], eq.get("details", "").strip()
    if author == "oratory1990":
        target, _, variant = details.partition(" • ")
        return "oratory1990", variant.strip(), (0, 0 if target.startswith("Harman") else 1, target)
    if m := re.fullmatch(r"Measured by (.*?)(?: \((.*)\))?", details):
        source, variant = m[1], m[2] or ""
        place = next((i for i, s in enumerate(SOURCES) if source == s), len(SOURCES))
        return f"AutoEQ, measured by {source}", variant.strip(), (1 + place, 0, source)
    # Rtings' other targets, such as SoundGuys': only where there is nothing else.
    return "AutoEQ, measured by Rtings", "", (100, 0, details)


def usable(eq):
    bands = eq["parameters"]["bands"]
    return eq["type"] == "parametric_eq" and 0 < len(bands) <= MOST and all(b["type"] in KINDS for b in bands) and "Graphic EQ" not in eq.get("details", "")


def text(s):
    b = s.encode()
    assert len(b) < 256, s
    return bytes([len(b)]) + b


def main(source, out):
    vendors, products, curves = {}, {}, {}
    with open(source, encoding="utf8") as f:
        for line in f:
            row = json.loads(line)
            data = row["data"]
            if row["type"] == "vendor":
                vendors[row["id"]] = data["name"].strip()
            elif row["type"] == "product":
                products[row["id"]] = data
            elif usable(data):
                curves.setdefault(data["product_id"], []).append(data)
    models = {}
    for id, options in curves.items():
        product = products[id]
        vendor, name = vendors[product["vendor_id"]], product["name"].strip()
        full = name if name.lower().startswith(vendor.lower()) else f"{vendor} {name}"
        for eq in options:
            by, variant, rank = read(eq)
            # Other targets are only for models that have no curve of the usual kind.
            if rank[0] == 100 and len(options) > 1 and any(read(o)[2][0] < 100 for o in options):
                continue
            # Some models have their variant in the name, and so are there twice.
            model = full
            if not variant and (m := re.fullmatch(r"(.+?) \((.+)\)", full)):
                model, variant = m[1], m[2]
            # How one reacts to the volume, measured step by step: of no use in a list.
            if re.match(r"\d+ ?dB", variant):
                continue
            key = (model, variant[:1].upper() + variant[1:])
            if key not in models or rank < models[key][0]:
                models[key] = (rank, by, eq)
    credits = sorted({by for _, by, _ in models.values()})
    body = b"SKHP\x01" + bytes([len(credits)]) + b"".join(map(text, credits))
    for key in sorted(models, key=lambda k: (k[0].lower(), k)):
        _, by, eq = models[key]
        bands = [b for b in eq["parameters"]["bands"] if round(b["gain_db"] * 100)]
        body += text(key[0]) + text(key[1]) + bytes([credits.index(by)]) + struct.pack("<hB", round(eq["parameters"]["gain_db"] * 100), len(bands))
        for b in bands:
            body += struct.pack("<BHhH", KINDS[b["type"]], round(b["frequency"]), round(b["gain_db"] * 100), round(b["q"] * 100))
    with open(out, "wb") as f:
        f.write(body)
    print(f"{len({n for n, _ in models})} models, {len(models)} curves, {len(credits)} sources, {len(body)} bytes; without a usable curve: {len(products) - len(curves)}")


main(*sys.argv[1:3])
