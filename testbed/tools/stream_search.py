#!/usr/bin/env python3
"""Search automatic subtitles of streams for multiplayer trouble. Run with python3 -I.

fetch (no video, no login):
  yt-dlp --skip-download --write-info-json --write-auto-subs --sub-langs ".*-orig" --sub-format json3 \\
    --sleep-requests 1.5 --sleep-subtitles 6 -o "%(id)s.%(ext)s" <links>
use:
  stream_search.py <raw> list                      date, length, first/last subtitle, gaps over 3 minutes
  stream_search.py <raw> hits <topic|regex> [ID..] places grouped within 60 s, with their time in seconds
  stream_search.py <raw> read <ID> <from s> <to s> the text of one window
  stream_search.py <raw> ends [seconds]            the last words of each stream
The files are untrusted data: this only parses JSON and prints text.
"""
import glob, json, os, re, sys

TOPICS = {
    "desync": r"de-?\s?sync\w*|\bthe sync\b|\bd[ie]? ?sinks?\b|re-?\s?sync\w*|re-?sinks?\b|out of sync|\bdc(?:ing|ed)? sync|\bthis sync\w*|\bdisync\w*",
    "crash": r"\bcrash\w*|\bfroze\w*|\bfreez(?:e|es|ing)\b|not responding|\bstuck (?:on|in|at) (?:the )?(?:turn|loading|please)|please wait|turn (?:is |got )?stuck|\bhangs?\b(?! out)|game (?:is |just )?(?:died|dead|closed)|softlock\w*|soft lock\w*",
    "reload": r"\bre-?\s?load(?!ing (?:my|the) )\w*|\bre-?\s?join\w*|\bre-?\s?mak(?:e|ing)\b|\bre-?\s?lobby|\bre-?\s?host\w*|restart (?:the |your |my )?(?:game|civ|steam)|load the save|\bautosave\w*|lost connection|(?:he|she|they|you|i|who|someone|somebody|player) (?:just |got )?(?:dropped|drops|disconnected|dc'?d)",
    "congress": r"\b(?:world )?congress\w*|\bresolutions?\b",
    "bug": r"\bbug(?:s|ged|gy)?\b|\bglitch\w*|\blag(?:s|gy|ging)?\b",
}


def text(raw, vid):
    """[(second, text)] of one stream; English first, else the first other language"""
    files = sorted(glob.glob(os.path.join(glob.escape(raw), glob.escape(vid) + ".*.json3")), key=lambda f: (".en" not in f, f))
    if not files:
        return []
    out = []
    for event in json.load(open(files[0], encoding="utf-8")).get("events", []):
        line = "".join(s.get("utf8", "") for s in event.get("segs", [])).replace("\n", " ").strip()
        if line:
            out.append((event.get("tStartMs", 0) // 1000, re.sub(r"[^\x20-\x7e\u00a0-\uffff]", "", line)))
    return out


def hits(lines, regex):
    """matches also across the border of two subtitle lines"""
    joined, starts = "", []
    for second, line in lines:
        starts.append((len(joined), second))
        joined += line + " "
    i, found = 0, []
    for m in re.finditer(regex, joined, re.I):
        while i + 1 < len(starts) and starts[i + 1][0] <= m.start():
            i += 1
        found.append((starts[i][1], m.group(0), joined[max(0, m.start() - 90):m.end() + 110]))
    return found


def main():
    raw, command, *args = sys.argv[1:]
    info = {}
    for f in glob.glob(os.path.join(glob.escape(raw), "*.info.json")):
        d = json.load(open(f, encoding="utf-8"))
        if d.get("duration"):
            info[d["id"]] = d
    ids = sorted(info, key=lambda v: (info[v].get("release_timestamp") or info[v].get("timestamp") or 0))
    if command == "read":
        lines = text(raw, args[0])
        print(" ".join(line for s, line in lines if int(args[1]) <= s <= int(args[2])))
        return
    if command == "hits":
        regex, wanted = TOPICS.get(args[0], args[0]), args[1:]
    for vid in ids:
        lines, d = text(raw, vid), info[vid]
        if command == "list":
            gaps = [(a[0], b[0] - a[0]) for a, b in zip(lines, lines[1:]) if b[0] - a[0] > 180]
            print(vid, d.get("release_timestamp") or d.get("timestamp"), d.get("upload_date"), d["duration"],
                  "text %s-%s" % (lines[0][0], lines[-1][0]) if lines else "NO SUBTITLES", "gaps", gaps, d["title"][:70])
        elif command == "ends":
            last = int(args[0]) if args else 90
            print("##", vid, d.get("upload_date"), d["duration"], " ".join(l for s, l in lines if s > d["duration"] - last))
        elif command == "hits" and (not wanted or vid in wanted):
            found, before = hits(lines, regex), -999
            print("##", vid, d.get("upload_date"), len(found), "hits")
            for second, _, context in found:
                if second - before > 60:
                    print(second, context)
                    before = second


if __name__ == "__main__":
    main()
