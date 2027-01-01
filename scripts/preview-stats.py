#!/usr/bin/env python3
"""Usage: scripts/preview-stats.py <folder> <port> [year month day]
Writes two made-up years of listening for previews of Your stats and the yearly recap
(`--preview-stats <folder>`). The covers are those that render-previews.sh serves."""
import datetime, json, pathlib, random, sys
folder, port = pathlib.Path(sys.argv[1]), sys.argv[2]
end = datetime.date(*map(int, sys.argv[3:6])) if len(sys.argv) > 5 else datetime.date.today()
folder.mkdir(parents=True, exist_ok=True)
songs = [("Golden Hours", "Lumen Park"), ("Distant Signals", "Nova Brandt"), ("Glass Rivers", "The Paper Tides"), ("तेरी यादें", "Meera & Aarav"), ("Everything I Never Said to You Before the Long Winter", "Nova Brandt"),
         ("Undertow", "Lumen Park, Nova Brandt"), ("Night Bus", "Ikigai"), ("Saltwater", "Saltwater Choir"), ("Low Tide", "The Paper Tides"), ("Kilometres", "Ikigai"), ("Halogen", "Lumen Park"), ("Paper Moons", "Odd Weather")]
songs += [(f"Song {i}", f"Band {i % 23}") for i in range(60)]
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
            "track": {"id": f"fx{n:03}", "title": songs[n][0], "artist": songs[n][1], "image": f"http://127.0.0.1:{port}/art/{n % 11 + 1}.png", "album": "", "seconds": 214}}))
    day += datetime.timedelta(1)
for year, lines in files.items(): (folder / f"{year}.jsonl").write_text("\n" + "\n".join(lines))
