"""Runs Altermath on the corpus and writes the table in bench/README.md.

    cargo build --release && python3 bench/run.py
"""

import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CORPUS = HERE / "mysql"
README = HERE / "README.md"
TOOL = HERE.parent / "target/release/altermath"
START, END = "<!-- results -->\n", "<!-- end of results -->\n"

LABELS = {
    "safe": "safe",
    "blocks-writes": "blocks writes",
    "queue": "blocks while it waits",
    "data-loss": "loses rows or values",
    "breaks-queries": "breaks running code",
    "bad-rows": "lets in bad rows",
    "not-atomic": "half done after a failure",
    "fails": "fails",
}
SERVERS = {"mysql": "MySQL 8.4", "mariadb": "MariaDB 11.8, as before 11.2"}


def findings(file, dialect):
    command = [TOOL, "--dialect", dialect, "analyze", file.name, "--format", "json"]
    done = subprocess.run(command, cwd=CORPUS, capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        sys.exit(done.stderr)
    return [(f["severity"], f["rule_id"]) for f in json.loads(done.stdout)["findings"]]


def describe(found):
    return "<br>".join(f"`{rule}` {severity.capitalize()}" for severity, rule in found) or "nothing"


def main():
    measured = json.loads((HERE / "measured.json").read_text(encoding="utf-8"))
    rows = {"dangerous": [], "safe": []}
    counts = {dialect: dict.fromkeys(("dangerous", "found", "stopped", "safe", "alarms"), 0) for dialect in SERVERS}

    for file in sorted(CORPUS.glob("*.sql")):
        if file.stem == "schema":
            continue
        text = file.read_text(encoding="utf-8")
        about = text.splitlines()[0].removeprefix("-- ")
        labels, results = {}, {}
        for dialect, server in SERVERS.items():
            label = re.search(rf"^-- {dialect}: (.+)$", text, re.M)
            if not label:
                continue
            found = findings(file, dialect)
            serious = any(severity != "LOW" for severity, _ in found)
            stopped = any(severity in ("HIGH", "CRITICAL") for severity, _ in found)
            count = counts[dialect]
            if label[1] == "safe":
                count["safe"] += 1
                count["alarms"] += serious
            else:
                count["dangerous"] += 1
                count["found"] += bool(found)
                count["stopped"] += stopped
            wait = measured[file.stem][server]["longest_wait"]
            shown = f" ({wait:.1f} s)" if label[1] in ("blocks-writes", "queue") else ""
            labels[dialect] = LABELS[label[1]] + shown
            wrong = serious if label[1] == "safe" else not found
            results[dialect] = describe(found) + (" ✗" if wrong else "")
        same = len(set(results.values())) == 1
        result = next(iter(results.values())) if same else "<br>".join(
            f"{'MySQL' if d == 'mysql' else 'MariaDB'}: {r}" for d, r in results.items()
        )
        dangerous = any(label != "safe" for label in labels.values())
        rows["dangerous" if dangerous else "safe"].append(
            f"| [{file.stem}](mysql/{file.name}) | {about} | {labels.get('mysql', '–')} "
            f"| {labels.get('mariadb', '–')} | {result} |"
        )

    out = ["| | MySQL | MariaDB |", "|---|---|---|"]
    for title, part, whole in (
        ("Dangerous migrations with a finding", "found", "dangerous"),
        ("Dangerous migrations that `ci` stops by default", "stopped", "dangerous"),
        ("Safe migrations with a finding of Medium or higher", "alarms", "safe"),
    ):
        cells = " | ".join(f"{counts[d][part]} of {counts[d][whole]}" for d in SERVERS)
        out.append(f"| {title} | {cells} |")
    for title, key in (("Dangerous", "dangerous"), ("Safe", "safe")):
        out += ["", f"### {title}", "", "| Migration | What it does | MySQL | MariaDB | Altermath |", "|---|---|---|---|---|"]
        out += rows[key]

    text = README.read_text(encoding="utf-8")
    before, rest = text.split(START)
    after = rest.split(END)[1]
    README.write_text(before + START + "\n" + "\n".join(out) + "\n\n" + END + after, encoding="utf-8")
    print("\n".join(out[:5]))


if __name__ == "__main__":
    main()
