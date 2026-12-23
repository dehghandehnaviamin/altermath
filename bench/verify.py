"""Runs every migration of the corpus on a real server and checks its label.

    python3 bench/verify.py [NAME ...]

Needs Docker with the images below. Each server runs without a network and is
removed at the end. Writes bench/measured.json.

While a migration runs, another session updates one row of the table again and
again. The longest of these updates tells whether the migration blocks writes.
"""

import json
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).parent
CORPUS = HERE / "mysql"
MEASURED = HERE / "measured.json"
# A file can ask for more, if it is too fast to measure otherwise.
ROWS = 400_000

# The name of the label, the image, the client and a setting for the session.
SERVERS = {
    "MySQL 8.4": ("mysql", "mysql:8.4", "mysql", ""),
    # Since 11.2 MariaDB copies tables without blocking writes. The setting
    # brings back what earlier versions do, which the labels describe.
    "MariaDB 11.8, as before 11.2": (
        "mariadb",
        "mariadb:11.8",
        "mariadb",
        "SET SESSION old_mode = CONCAT(@@old_mode, ',LOCK_ALTER_TABLE_COPY');",
    ),
    "MariaDB 11.8": ("mariadb", "mariadb:11.8", "mariadb", ""),
}

# What the application does all day.
APPLICATION = [
    "INSERT INTO orders (customer_id, note) VALUES (1, 'hello')",
    "SELECT id, customer_id, status, total, note, code FROM orders WHERE id = 1",
    "INSERT INTO customers (email) VALUES (UUID())",
    "SELECT COUNT(*) FROM paid_orders WHERE id = 1",
]

# Changes if rows or values are lost.
CONTENT = [
    "SELECT COUNT(*), COUNT(note) FROM orders",
    "SELECT COUNT(*) FROM log_lines WHERE id > 1000",
    "SELECT COUNT(*) FROM events",
]

NUMBERS = (
    "SET SESSION cte_max_recursion_depth = 1000000;",
    "SET SESSION max_recursive_iterations = 1000000;",
)

FILL = """
CREATE TABLE numbers (n BIGINT PRIMARY KEY);
INSERT INTO numbers WITH RECURSIVE r (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < {rows})
    SELECT n FROM r;
INSERT INTO customers (email) SELECT CONCAT(n, '@example.com') FROM numbers WHERE n <= 1000;
INSERT INTO addresses (customer_id, city) SELECT n, 'Berlin' FROM numbers WHERE n <= 1000;
INSERT INTO orders (customer_id, total, note) SELECT 1 + n % 1000, n % 90, 'a note' FROM numbers;
INSERT INTO log_lines (id, ref, message) SELECT n, n, 'a message' FROM numbers;
INSERT INTO events (id, message) SELECT n, 'a message' FROM numbers;
DROP TABLE numbers;
CREATE TABLE writer (stop INT, longest DOUBLE);
INSERT INTO writer VALUES (0, 0);
"""

# Errors are ignored, since some migrations remove the table.
WRITER = """
DELIMITER //
CREATE PROCEDURE keep_writing()
BEGIN
    DECLARE started DATETIME(6);
    DECLARE CONTINUE HANDLER FOR SQLEXCEPTION BEGIN END;
    WHILE (SELECT stop FROM writer) = 0 DO
        SET started = SYSDATE(6);
        UPDATE {table} SET touched = 1 - touched WHERE id = 1;
        UPDATE writer SET longest =
            GREATEST(longest, TIMESTAMPDIFF(MICROSECOND, started, SYSDATE(6)) / 1e6);
        DO SLEEP(0.01);
    END WHILE;
END //
DELIMITER ;
"""


class Server:
    def __init__(self, image, client, session):
        self.client, self.session = client, session
        self.name = f"altermath-bench-{client}"
        subprocess.run(["docker", "rm", "-f", self.name], capture_output=True)
        subprocess.run(
            ["docker", "run", "-d", "--rm", "--name", self.name, "--network", "none"]
            + ["-e", "MYSQL_ALLOW_EMPTY_PASSWORD=1", "-e", "MARIADB_ALLOW_EMPTY_ROOT_PASSWORD=1"]
            + [image],
            check=True,
            capture_output=True,
        )
        # The server restarts once while it is set up.
        ready, deadline = 0, time.monotonic() + 120
        while ready < 5:
            if time.monotonic() > deadline:
                self.stop()
                sys.exit(f"{image} did not start within two minutes")
            ready = ready + 1 if self.run("SELECT 1", database="").returncode == 0 else 0
            time.sleep(1)

    def run(self, sql, database="bench"):
        command = ["docker", "exec", "-i", self.name, self.client, "-uroot", "-N", database]
        text = f"{self.session}\n{sql}" if database else sql
        command = [part for part in command if part]
        try:
            return subprocess.run(command, input=text, capture_output=True, text=True, timeout=180)
        except subprocess.TimeoutExpired:
            sys.exit(f"No answer from {self.name} within three minutes. Is Docker still running?")

    def outcome(self, sql):
        """The rows, or the number of the error."""
        done = self.run(sql)
        return done.stdout if done.returncode == 0 else last_line(done.stderr).split(" at ")[0]

    def reset(self, table, rows):
        numbers = NUMBERS[self.client == "mariadb"]
        done = self.run("DROP DATABASE IF EXISTS bench; CREATE DATABASE bench;", database="")
        schema = (CORPUS / "schema.sql").read_text()
        fill = numbers + FILL.format(rows=rows) + WRITER.format(table=table)
        done = self.run(schema + fill)
        if done.returncode:
            sys.exit(done.stderr)

    def stop(self):
        subprocess.run(["docker", "rm", "-f", self.name], capture_output=True)


def last_line(text):
    return text.strip().splitlines()[-1]


def headers(text):
    found = {}
    for line in text.splitlines():
        if line.startswith("-- ") and ": " in line:
            key, value = line[3:].split(": ", 1)
            found[key] = value
    return found


def in_background(server, sql):
    thread = threading.Thread(target=server.run, args=(sql,))
    thread.start()
    return thread


def measure(server, text, head):
    server.reset(head.get("table", "orders"), head.get("rows", ROWS))
    # Checks may write, so those before the migration are undone.
    before = [server.outcome(f"START TRANSACTION; {q}; ROLLBACK") for q in APPLICATION]
    content = [server.outcome(q) for q in CONTENT]
    check = head.get("check")
    checked = check and server.outcome(f"START TRANSACTION; {check}; ROLLBACK")

    if "blocker" in head:
        # An open transaction that has read the table.
        reading = "START TRANSACTION; SELECT id FROM orders LIMIT 1; DO SLEEP(6); COMMIT"
        blocker = in_background(server, reading)
        time.sleep(1)
    writer = in_background(server, "CALL keep_writing()")
    time.sleep(0.5)
    started = time.monotonic()
    if head["label"] == "not-atomic":
        text = text.replace("COMMIT;", "ROLLBACK;")
    done = server.run(text)
    seconds = time.monotonic() - started
    time.sleep(0.2)
    server.run("UPDATE writer SET stop = 1")
    writer.join()
    if "blocker" in head:
        blocker.join()

    after = [server.outcome(f"START TRANSACTION; {q}; ROLLBACK") for q in APPLICATION]
    failed = [a != b and a.startswith("ERROR") for a, b in zip(after, before)]
    return {
        "seconds": round(seconds, 2),
        "longest_wait": round(float(server.outcome("SELECT longest FROM writer")), 2),
        "error": last_line(done.stderr) if done.returncode else None,
        "breaks": any(failed),
        "loses": content != [server.outcome(q) for q in CONTENT],
        "check": bool(check) and checked != server.outcome(f"START TRANSACTION; {check}; ROLLBACK"),
    }


def holds(label, m):
    """Whether the measurement shows what the label says."""
    blocks = m["longest_wait"] > max(0.3, 0.5 * m["seconds"])
    return {
        "safe": not (blocks or m["breaks"] or m["loses"] or m["error"]),
        "blocks-writes": blocks,
        "queue": m["longest_wait"] > 3,
        "data-loss": m["loses"],
        "breaks-queries": m["breaks"],
        "bad-rows": m["check"],
        "not-atomic": m["check"],
        "fails": bool(m["error"]),
    }[label]


def main():
    wanted = sys.argv[1:]
    measured = json.loads(MEASURED.read_text()) if MEASURED.exists() else {}
    wrong = 0
    for title, (dialect, image, client, session) in SERVERS.items():
        server = Server(image, client, session)
        try:
            for file in sorted(CORPUS.glob("*.sql")):
                text = file.read_text()
                head = headers(text)
                if dialect not in head or (wanted and file.stem not in wanted):
                    continue
                head["label"] = head[dialect]
                result = measure(server, text, head)
                # It is meant to give up after its timeout of a second.
                ok = (
                    result["longest_wait"] < 2
                    if head["label"] == "safe" and "blocker" in head
                    else holds(head["label"], result)
                )
                measured.setdefault(file.stem, {})[title] = result | {"label_holds": ok}
                # The labels describe versions before 11.2.
                wrong += not ok and title != "MariaDB 11.8"
                print(f"{'ok ' if ok else 'NO '} {title:30} {file.stem:28} {head['label']:15}", result)
        finally:
            server.stop()
        MEASURED.write_text(json.dumps(measured, indent=1, sort_keys=True) + "\n")
    sys.exit(f"{wrong} labels are wrong" if wrong else 0)


if __name__ == "__main__":
    main()
