#!/usr/bin/env python3
"""Usage: scripts/preview-stats.py <folder> <port> [year month day]
Writes two made-up years of listening for previews of Your stats and the yearly recap
(`--preview-stats <folder>`). The covers are those in tests/fixtures, served at that port."""
import datetime, json, pathlib, random, sys
folder, port = pathlib.Path(sys.argv[1]), sys.argv[2]
end = datetime.date(*map(int, sys.argv[3:6])) if len(sys.argv) > 5 else datetime.date.today()
folder.mkdir(parents=True, exist_ok=True)
# The covers in tests/fixtures/covers are drawn for this, and so are the names.
songs = [("Eclipse Season", "Lumen Park", 0), ("Taillights", "Nova Brandt", 2), ("Saltwater Sun", "The Paper Tides", 3), ("तेरी यादें", "Meera & Aarav", 13), ("Everything I Never Said to You", "Nova Brandt", 23),
         ("Velvet Strata", "Lumen Park", 9), ("Marrow", "Ikigai", 4), ("Northern Line", "Saltwater Choir", 5), ("Low Tide", "The Paper Tides", 6), ("Kilometres", "Ikigai", 21), ("Halogen", "Lumen Park", 16), ("Paper Moons", "Odd Weather", 8),
         ("Quicksilver", "Mono Arcade", 10), ("Ridgeline", "Hollow Coast", 7), ("Static Hearts", "Mono Arcade", 15), ("Red Planet", "Juno Vale", 12), ("Pulse 919", "Quiet Machines", 11), ("Deep End", "Juno Vale", 14), ("Afterburn", "Hollow Coast", 19),
         ("Gold Leaf", "Odd Weather", 17), ("Emerald City", "Quiet Machines", 18), ("Ink & Foam", "Amara Sol", 22), ("Bokeh", "Amara Sol", 1), ("Grey Moon", "Cinder Lane", 20)]
songs += [(f"{a} {b}", f"{c}", (i * 7) % 24) for i, (a, b, c) in enumerate((a, b, c) for a, c in [("Slow", "Cinder Lane"), ("Electric", "Parallel Youth"), ("Silent", "The Night Ferry"), ("Golden", "Ada Winter"), ("Broken", "Kite Theory")] for b in ["Motion", "Garden", "Rooms", "Weather", "Language", "Summer", "Signals"])]
dice = random.Random(7)
hours = [6, 3, 1, 0, 0, 0, 1, 3, 5, 4, 3, 3, 4, 3, 3, 4, 5, 7, 8, 8, 9, 12, 14, 11]
day, files = datetime.date(end.year - 1, 1, 1), {}
while day <= end:
    busy = 0.5 + 0.5 * ((day.timetuple().tm_yday % 90) / 90)
    for _ in range(0 if dice.random() < 0.22 else int(dice.expovariate(1 / (14 * busy))) + 2):
        n = min(int(dice.expovariate(1 / 9)), len(songs) - 1)
        at = datetime.datetime(day.year, day.month, day.day, dice.choices(range(24), hours)[0], dice.randrange(60), tzinfo=datetime.timezone.utc)
        play = dice.random() < 0.88
        files.setdefault(day.year, []).append(json.dumps({"at": int(at.timestamp()) - 330 * 60, "zone": 330, "seconds": dice.randrange(150, 260) if play else dice.randrange(6, 60), "play": play,
            "track": {"id": f"fx{n:03}", "title": songs[n][0], "artist": songs[n][1], "image": f"http://127.0.0.1:{port}/covers/{songs[n][2]}.jpg", "album": "", "seconds": 214}}))
    day += datetime.timedelta(1)
for year, lines in files.items(): (folder / f"{year}.jsonl").write_text("\n" + "\n".join(lines))
