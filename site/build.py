#!/usr/bin/env python3
"""Build the website from docs/rules.md and site/rules.toml.

    cargo build --release && python3 site/build.py

The pages are written to target/site. Every SQL example is checked with
altermath, so a page cannot show a result that the tool does not give.
Needs Python 3.11 or newer and no other packages.
"""

import argparse
import html
import json
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
REPO = "https://github.com/dehghandehnaviamin/altermath"
BASE = "https://altermath.bitcave.cloud/"

GROUPS = {
    "data": ("Data loss", "Rows are deleted or overwritten, and only a backup brings them back."),
    "app": ("Breaks the running application", "Old and new versions run side by side during a deployment, and one of them stops working."),
    "lock": ("Long locks", "Queries wait while the database reads or writes the whole table."),
    "fail": ("Fails or needs a look", "The statement is rejected, cannot be repeated or undone, or cannot be checked."),
}

DIALECTS = {"postgresql": "PostgreSQL", "mysql": "MySQL", "mariadb": "MariaDB", "sqlite": "SQLite"}

# What other queries on the table can do, by the lock that the tool reports.
# "blocked" lasts as long as the statement, "brief" only for a moment.
ACCESS = {
    "ACCESS EXCLUSIVE, brief once running queries finish": ("brief", "brief"),
    "Exclusive metadata lock, brief once running queries finish": ("brief", "brief"),
    "ACCESS EXCLUSIVE while the table is processed: reads and writes blocked": ("blocked", "blocked"),
    "SHARE ROW EXCLUSIVE on both tables: writes blocked": ("open", "blocked"),
    "SHARE for the whole build: writes blocked": ("open", "blocked"),
    "Row locks on the whole table until commit": ("open", "blocked"),
    "Database write lock": ("open", "blocked"),
    "Locks of earlier statements, held until COMMIT": ("blocked", "blocked"),
    "Locks of all statements, held until COMMIT": ("blocked", "blocked"),
    "SHARE ROW EXCLUSIVE, brief: writes wait": ("open", "brief"),
    "Does not block reads or writes": ("open", "open"),
    "Held for the whole command": ("blocked", "blocked"),
    "Same as the index build": None,
    "Brief": None,
    "None beyond the DROP itself": None,
    "None beyond the statement itself": None,
    "None, the statement fails": None,
    "None": None,
    "Unknown": None,
}
ACCESS_TEXT = {"open": "continue", "brief": "wait for a moment", "blocked": "wait until it is done"}

ROLLBACK = {
    "AUTOMATIC": "Simple, with one statement",
    "MANUAL": "By hand",
    "PARTIAL": "Only in part",
    "IMPOSSIBLE": "Only from a backup",
}

# The examples are about other things than the timeout, except on its own page.
NO_TIMEOUT = "[rules]\nrequire_lock_timeout = false\n"

KEYWORDS = set(
    """ADD AFTER ALTER AND AS ATTACH BEGIN BETWEEN BY CASCADE CHECK COLUMN COMMIT CONCURRENTLY CONSTRAINT
    COUNT CREATE DEFAULT DELETE DETACH DISABLE DISTINCT DO DROP ENABLE END EXCHANGE EXISTS FOREIGN FROM FUNCTION GROUP HAVING
    IF IN INDEX INSERT INTERVAL INTO IS JOIN KEY LANGUAGE LEFT LIKE LIMIT MATERIALIZED NOT NULL OFF ON OR ORDER PARTITION
    PARTITIONING PRAGMA PRIMARY REFERENCES REFRESH REINDEX REMOVE RENAME REPLACE RESTRICT RETURNS SCHEMA SELECT
    SET STABLE START TABLE THEN TO TRANSACTION TRIGGER TRUNCATE TYPE UNIQUE UPDATE USING VALID VALIDATE VALUE VALUES VIEW WHERE WITH""".split()
)
TOKENS = re.compile(r"(?P<comment>--[^\n]*)|(?P<string>'(?:[^']|'')*')|(?P<word>[A-Za-z_]\w*)|(?P<number>\b\d+\b)|(?P<other>.)", re.S)


def fail(message):
    sys.exit(f"error: {message}")


def esc(text):
    return html.escape(text, quote=True)


def inline(text, rules=(), up=""):
    """Escape text and render `code`. Known rule IDs become links."""

    def code(match):
        name = match.group(1)
        tag = f"<code>{esc(html.unescape(name))}</code>"
        return f'<a href="{up}rules/{name}/">{tag}</a>' if name in rules else tag

    return re.sub(r"`([^`]+)`", code, esc(text))


def sql_block(sql, label=None):
    out = []
    for match in TOKENS.finditer(sql.strip("\n")):
        kind, text = match.lastgroup, esc(match.group())
        if kind == "word":
            kind = "keyword" if match.group().upper() in KEYWORDS else None
        elif kind == "other":
            kind = None
        out.append(f'<span class="{kind}">{text}</span>' if kind else text)
    aria = f' aria-label="{esc(label)}"' if label else ""
    return f'<pre class="sql" tabindex="0"{aria}><code>{"".join(out)}</code></pre>'


def shell_block(text, label):
    return f'<pre class="shell" tabindex="0" aria-label="{esc(label)}"><code>{esc(text.strip())}</code></pre>'


class Tool:
    def __init__(self, path, version):
        self.path = path
        if not path.exists():
            fail(f"{path} not found. Run `cargo build --release` first")
        found = self.run(["--version"], None).strip().split()[-1]
        if found != version:
            fail(f"{path} is version {found}, but the workspace is {version}. Run `cargo build --release`")

    def run(self, args, folder):
        result = subprocess.run([self.path, *args], cwd=folder, capture_output=True, text=True, encoding="utf-8")
        if result.returncode != 0:
            fail(f"{' '.join(map(str, args))}: {result.stderr.strip()}")
        return result.stdout

    def findings(self, args, files, config=NO_TIMEOUT):
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "altermath.toml").write_text(config, encoding="utf-8")
            for name, text in files.items():
                Path(folder, name).write_text(text.strip("\n") + "\n", encoding="utf-8")
            return json.loads(self.run([*args, "--format", "json", *files], folder))["findings"]

    def analyze(self, sql, dialect, rule=None):
        config = "" if rule == "missing-lock-timeout" else NO_TIMEOUT
        return self.findings(["--dialect", dialect, "analyze"], {"migration.sql": sql}, config)


def read_docs():
    """Return the rules of docs/rules.md as {id: {summary, severity, notes}}, per section."""
    sections, rules, rule = {}, None, None
    for line in (ROOT / "docs/rules.md").read_text(encoding="utf-8").splitlines():
        if line.startswith("## "):
            rules = sections[line[3:]] = {}
            rule = None
        elif line.startswith("### "):
            rule = rules[line[4:].strip()] = {"summary": None, "severity": None, "notes": []}
        elif rule is None or not line.strip():
            continue
        elif line.startswith("**Severity:**"):
            rule["severity"] = line.removeprefix("**Severity:**").strip()
        elif rule["summary"] is None:
            rule["summary"] = line
        else:
            rule["notes"].append(line)
    return sections["Statement rules"], sections["Schema diff rules"]


def check(tool, pages, docs):
    """Run every example and return the finding that each risky one produces."""
    if missing := sorted(docs.keys() ^ pages.keys()):
        fail(f"must be in both docs/rules.md and site/rules.toml: {', '.join(missing)}")
    problems, results = [], {}
    for name, page in pages.items():
        if len(page["title"]) > 60:
            problems.append(f"{name}: the title has more than 60 characters")
        if len(page["description"]) > 160:
            problems.append(f"{name}: the description has more than 160 characters")
        problems += [f"{name}: unknown related rule {other}" for other in page["related"] if other not in pages]
        if page["group"] not in GROUPS:
            problems.append(f"{name}: unknown group {page['group']}")

        found = [f for f in tool.analyze(page["risky"], page["dialect"], name) if f["rule_id"] == name]
        if not found:
            problems.append(f"{name}: the risky example is not reported")
            continue
        results[name] = found[0]
        if found[0]["estimated_lock"] not in ACCESS:
            problems.append(f"{name}: add the lock {found[0]['estimated_lock']!r} to ACCESS in build.py")

        for number, step in enumerate(page["steps"], 1):
            if "sql" not in step:
                continue
            reported = tool.analyze(step["sql"], page["dialect"], name)
            step["others"] = sorted({f["rule_id"] for f in reported} - {name})
            actual = [f["severity"] for f in reported if f["rule_id"] == name]
            expected = [step["reported"]] if "reported" in step else []
            if actual != expected:
                problems.append(f"{name}: step {number} is reported as {actual}, expected {expected}")
    if problems:
        fail("\n  ".join(["the examples do not match", *problems]))
    return results


ICON = (
    "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E"
    "%3Crect width='32' height='32' rx='7' fill='%232447d8'/%3E"
    "%3Cpath d='M7 12h18M7 20h5M20 20h5' stroke='white' stroke-width='4' stroke-linecap='round'/%3E%3C/svg%3E"
)


def layout(path, title, description, body, up, data=None):
    url = BASE + path
    structured = f'<script type="application/ld+json">{json.dumps(data)}</script>' if data else ""
    return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{esc(title)}</title>
<meta name="description" content="{esc(description)}">
<link rel="canonical" href="{url}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Altermath">
<meta property="og:title" content="{esc(title)}">
<meta property="og:description" content="{esc(description)}">
<meta property="og:url" content="{url}">
<meta name="twitter:card" content="summary">
<meta name="color-scheme" content="light dark">
<link rel="icon" href="{ICON}">
<link rel="stylesheet" href="{up}style.css">
{structured}
</head>
<body>
<a class="skip" href="#main">Skip to the content</a>
<header class="top">
<a class="brand" href="{up or './'}">Altermath</a>
<nav aria-label="Main">
<a href="{up}#rules">Rules</a>
<a href="{up}#install">Install</a>
<a href="{up}guides/django/">Django</a>
<a href="{up}comparison/">Comparison</a>
<a href="{REPO}">GitHub</a>
</nav>
</header>
<main id="main">
{body}
</main>
<footer>
<p>Altermath is open source under the MIT license. Found a mistake on this page? <a href="{REPO}/issues">Open an issue</a>.</p>
</footer>
</body>
</html>
"""


def severity(value):
    return f'<span class="severity {value.lower()}">{value.capitalize()}</span>'


def finding_block(finding, location):
    return f"""<div class="finding">
<p class="finding-title">{severity(finding["severity"])} <strong>{esc(finding["title"])}</strong></p>
<p>{inline(finding["description"])}</p>
<p class="where"><code>{location} · {finding["rule_id"]}</code></p>
</div>"""


def lanes(access):
    rows = []
    for name, state in zip(("Reads", "Writes"), access):
        rows.append(
            f'<div class="lane"><span class="lane-name">{name}</span>'
            f'<span class="track {state}" aria-hidden="true"><span></span></span>'
            f'<span class="lane-state {state}">{ACCESS_TEXT[state]}</span></div>'
        )
    axis = "<span>statement starts</span><span>ends</span>" if "blocked" in access else "<span>statement runs</span>"
    return f"""<div class="lanes">
{"".join(rows)}
<div class="lane axis" aria-hidden="true"><span class="ticks">{axis}</span></div>
</div>"""


def rule_page(name, page, doc, finding, pages, version):
    up = "../../"
    link = lambda text: inline(text, pages.keys() - {name}, up)
    dialect = DIALECTS[page["dialect"]]
    access = ACCESS[finding["estimated_lock"]]

    steps = []
    for step in page["steps"]:
        note = ""
        if "sql" in step:
            if "reported" in step:
                note = f'<p class="note">Still reported as {severity(step["reported"])}</p>'
            elif step["others"]:
                names = ", ".join(f"`{other}`" for other in step["others"])
                note = f'<p class="note">Not reported by this rule, but by {link(names)}</p>'
        steps.append(f'<li><p>{link(step["text"])}</p>{sql_block(step["sql"]) if "sql" in step else ""}{note}</li>')

    facts = [
        ("Lock", finding["estimated_lock"]),
        ("Duration", finding["estimated_runtime"]),
        ("Undo", ROLLBACK[finding["rollback_difficulty"]]),
    ]
    # Texts such as "Unknown" make sense in a report, but not on a page.
    skip = ("Unknown", "None ", "sql parser error")
    explanation, *impact = (
        "" if finding[key].startswith(skip) else finding[key]
        for key in ("technical_explanation", "operational_impact", "production_impact")
    )
    effects = "".join(f"<p>{link(text)}</p>" for text in (explanation, " ".join(filter(None, impact))) if text)
    notes = "".join(f"<p>{link(note)}</p>" for note in doc["notes"])
    source = ""
    if finding["documentation_url"]:
        source = f'<p><a href="{esc(finding["documentation_url"])}">{dialect} documentation for this statement</a></p>'
    related = "".join(
        f'<li><a href="{up}rules/{other}/">{esc(pages[other]["title"])}</a></li>' for other in page["related"]
    )
    group = GROUPS[page["group"]][0]
    dialect_option = "" if page["dialect"] == "postgresql" else f"--dialect {page['dialect']} "

    body = f"""<article>
<p class="crumbs"><a href="{up}#rules">Rules</a> / <a href="{up}#{page["group"]}">{group}</a></p>
<h1>{esc(page["title"])}</h1>
<p class="lead">{link(page["lead"])}</p>

<section>
<h2>The risky statement</h2>
<div class="example">
{sql_block(page["risky"], "Risky SQL")}
{finding_block(finding, f"migration.sql:{finding['line']}")}
</div>
<p class="caption">What this rule reports for {dialect}.</p>
</section>

<section>
<h2>What happens</h2>
{f'<p>Other queries on the table while the statement runs:</p>{lanes(access)}' if access else ""}
{effects}
<dl>{"".join(f"<div><dt>{key}</dt><dd>{esc(value)}</dd></div>" for key, value in facts)}</dl>
</section>

<section>
<h2>The safer way</h2>
<ol class="steps">{"".join(steps)}</ol>
</section>

<section>
<h2>The rule <code>{name}</code></h2>
<p>{link(doc["summary"])}</p>
<p>Severity: {link(doc["severity"])}.</p>
{notes}
{source}
</section>

<section>
<h2>Check your own migrations</h2>
<p>Altermath reads the SQL files and never connects to a database.</p>
{shell_block(f"altermath {dialect_option}analyze migrations/", "Command")}
<p><a href="{up}#install">Install it or add it to GitHub Actions</a>. To accept one finding, <a href="{up}#ignore">put a comment before the statement</a>. If the rule does not suit your project, turn it off in <code>altermath.toml</code>:</p>
{shell_block(f'[rules]{chr(10)}ignore_rules = ["{name}"]', "Configuration")}
</section>

<nav class="related" aria-label="Related rules">
<h2>Related</h2>
<ul>{related}</ul>
</nav>
</article>"""
    data = {
        "@context": "https://schema.org",
        "@type": "BreadcrumbList",
        "itemListElement": [
            {"@type": "ListItem", "position": 1, "name": "Altermath", "item": BASE},
            {"@type": "ListItem", "position": 2, "name": page["title"], "item": f"{BASE}rules/{name}/"},
        ],
    }
    return layout(f"rules/{name}/", page["title"], page["description"], body, up, data)


def diff_page(tool, docs):
    up = "../../"
    files = {name: (SITE / "schema-diff" / name).read_text(encoding="utf-8") for name in ("before.sql", "after.sql")}
    findings = tool.findings(["compare"], files)
    if not findings:
        fail("schema-diff: the comparison reports nothing")
    shown = "".join(finding_block(f, "after.sql") for f in findings)
    rows = "".join(
        f'<tr id="{name}"><td><code>{name}</code></td><td>{inline(rule["summary"])}</td><td>{severity(rule["severity"].upper())}</td></tr>'
        for name, rule in docs.items()
    )
    body = f"""<article>
<p class="crumbs"><a href="{up}#rules">Rules</a></p>
<h1>Compare two SQL schema files</h1>
<p class="lead">Give <code>altermath compare</code> the schema before and after a change. It lists what was added, removed or changed, and how risky that is.</p>
<section>
<h2>Example</h2>
{shell_block("altermath compare before.sql after.sql", "Command")}
<div class="pair">
<div><h3>before.sql</h3>{sql_block(files["before.sql"])}</div>
<div><h3>after.sql</h3>{sql_block(files["after.sql"])}</div>
</div>
<div class="example">{shown}</div>
</section>
<section>
<h2>Rules</h2>
<div class="scroll"><table><thead><tr><th>Rule</th><th>Reported when</th><th>Severity</th></tr></thead><tbody>{rows}</tbody></table></div>
</section>
</article>"""
    return layout(
        "rules/schema-diff/",
        "Compare two SQL schema files",
        "Compare two SQL schema files offline and see which tables, columns, indexes and constraints changed, with the risk of each change.",
        body,
        up,
    )


def django_page(tool, version):
    """The guide in site/django.html, with the SQL that Django prints for its example."""
    up = "../../"
    sql = (SITE / "django.sql").read_text(encoding="utf-8")
    findings = tool.analyze(sql, "postgresql")
    if [f["rule_id"] for f in findings] != ["drop-default", "unparsed-statement"]:
        fail(f"django.sql: reported as {[f['rule_id'] for f in findings]}")
    values = {
        "up": up,
        "repo": REPO,
        "version": version,
        "sql": sql_block(sql, "Output of sqlmigrate"),
        "findings": "".join(finding_block(f, f"shop_0002_order_channel.sql:{f['line']}") for f in findings),
    }
    body = (SITE / "django.html").read_text(encoding="utf-8")
    body = re.sub(r"\{\{(\w+)\}\}", lambda match: values[match.group(1)], body)
    return layout(
        "guides/django/",
        "Check Django migrations for locks and downtime",
        "Turn new Django migrations into SQL with sqlmigrate and check them for data loss, long locks and downtime in GitHub Actions. With a complete workflow.",
        body,
        up,
    )


def comparison_page():
    """The page in site/comparison.html, with the tables of bench/comparison.md."""
    up = "../"
    text = (ROOT / "bench/comparison.md").read_text(encoding="utf-8")
    values = {"up": up, "repo": REPO}
    for name in ("accuracy", "speed"):
        found = re.search(rf"<!-- {name} -->(.*?)<!-- end of {name} -->", text, re.S)
        if not found:
            fail(f"bench/comparison.md: the table {name} is missing")
        head, _, *rows = [
            [cell.strip() for cell in line.strip("| ").split("|")] for line in found.group(1).split("\n") if line.strip()
        ]
        cells = "".join("<tr>" + "".join(f"<td>{inline(cell)}</td>" for cell in row) + "</tr>" for row in rows)
        titles = "".join(f"<th>{esc(cell)}</th>" for cell in head)
        values[name] = f'<div class="scroll"><table><thead><tr>{titles}</tr></thead><tbody>{cells}</tbody></table></div>'
    body = (SITE / "comparison.html").read_text(encoding="utf-8")
    body = re.sub(r"\{\{(\w+)\}\}", lambda match: values[match.group(1)], body)
    return layout(
        "comparison/",
        "Altermath, Squawk, pgfence and MigrationPilot",
        "A personal benchmark of four open source linters for PostgreSQL migrations on 12 open source projects, with the method and its limits.",
        body,
        up,
    )


def home_page(tool, pages, docs, results, version):
    groups = []
    for key, (title, text) in GROUPS.items():
        rows = []
        for name, page in pages.items():
            if page["group"] != key:
                continue
            finding = results[name]
            rows.append(
                f'<li><a href="rules/{name}/"><code>{name}</code>'
                f'<span class="summary">{inline(docs[name]["summary"])}</span></a>'
                f'{severity(finding["severity"])}</li>'
            )
        groups.append(f'<section class="group" id="{key}"><h3>{title}</h3><p>{text}</p><ul>{"".join(rows)}</ul></section>')

    example = pages["set-not-null"]
    workflow = f"""- uses: actions/checkout@v7
- uses: dehghandehnaviamin/altermath@v{version}
  with:
    paths: migrations
    dialect: postgresql
    fail-on: high"""
    accepted = "-- altermath:ignore drop-column -- unused since version 4.2\nALTER TABLE users DROP COLUMN nickname;"
    if left := tool.analyze(accepted, "postgresql"):
        fail(f"the comment on the start page does not hide {[f['rule_id'] for f in left]}")
    body = f"""<div class="hero">
<div>
<h1>Find risky SQL migrations before they reach production</h1>
<p class="lead">See the aftermath of your <code>ALTER</code> before you run it. Altermath reads your migration files and reports data loss, long locks and changes that break the running application. It explains each problem and suggests a safer way.</p>
<p>For PostgreSQL, MySQL, MariaDB and SQLite. Free and open source, works offline, never connects to a database.</p>
<p class="actions"><a class="button" href="#install">Install</a> <a href="#rules">See the {len(pages)} rules</a></p>
</div>
<div class="example">
{sql_block(example["risky"], "Example of a risky statement")}
{finding_block(results["set-not-null"], "migration.sql:1")}
{lanes(ACCESS[results["set-not-null"]["estimated_lock"]])}
<p class="more"><a href="rules/set-not-null/">How to do it without the lock</a></p>
</div>
</div>

<section id="install">
<h2>Install</h2>
<p>Download a binary for Linux, macOS or Windows from the <a href="{REPO}/releases">releases</a>, or build it with Rust 1.88 or newer:</p>
{shell_block(f"cargo install --locked --tag v{version} {chr(92)}{chr(10)}  --git {REPO} altermath", "Install command")}
<p>Then check your migrations:</p>
{shell_block("altermath analyze migrations/", "Command")}
<h3>GitHub Actions</h3>
<p>The job fails when a migration is riskier than you allow, and the findings appear on the lines of the pull request.</p>
{shell_block(workflow, "Workflow steps")}
<p>In a pull request, only its new migrations are checked. The older ones tell Altermath what the tables look like. The <a href="{REPO}#github-actions">README</a> lists all settings. For Django, <a href="guides/django/">this guide</a> has a complete workflow.</p>
</section>

<section id="ignore">
<h2>Accept a finding</h2>
<p>A comment before a statement accepts a risk that you have checked. It stays next to the SQL, with the reason:</p>
{sql_block(accepted, "A comment that ignores a finding")}
<p>A comment that hides nothing is <a href="rules/unused-ignore/">reported</a>. To turn a rule off for the whole project, list it under <code>ignore_rules</code> in <code>altermath.toml</code>.</p>
</section>

<section id="rules">
<h2>Rules</h2>
<p>Each page shows the problem, the lock, and a safer way with SQL. The examples are checked with the tool itself.</p>
{"".join(groups)}
<section class="group"><h3>Schema comparison</h3><p>Differences between two schema files.</p><ul><li><a href="rules/schema-diff/"><code>compare</code><span class="summary">Tables, columns, indexes, constraints and views that changed.</span></a></li></ul></section>
</section>"""
    data = {
        "@context": "https://schema.org",
        "@type": "SoftwareApplication",
        "name": "Altermath",
        "applicationCategory": "DeveloperApplication",
        "operatingSystem": "Linux, macOS, Windows",
        "softwareVersion": version,
        "license": f"{REPO}/blob/main/LICENSE",
        "url": BASE,
        "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
    }
    return layout(
        "",
        "Altermath: find risky SQL migrations",
        "Linter for SQL migrations. Finds data loss, long locks and breaking changes in PostgreSQL, MySQL, MariaDB and SQLite, and suggests a safer way.",
        body,
        "",
        data,
    )


def missing_page():
    body = f"""<article><h1>Page not found</h1>
<p class="lead">There is no page at this address. All rules are listed on the <a href="{BASE}#rules">start page</a>.</p></article>"""
    page = layout("404.html", "Page not found", "This page does not exist.", body, BASE)
    return page.replace(f'<link rel="canonical" href="{BASE}404.html">', '<meta name="robots" content="noindex">')


def check_links(out):
    """Every relative link must lead to a page, and every fragment to an element."""
    pages = {path: path.read_text(encoding="utf-8") for path in out.rglob("*.html")}
    for path, text in pages.items():
        for link in re.findall(r'(?:href)="([^"]+)"', text):
            link = link.replace(BASE, "/") if link.startswith(BASE) else link
            if re.match(r"[a-z]+:", link):
                continue
            target, _, fragment = link.partition("#")
            base = out if target.startswith("/") else path.parent
            file = (base / target.lstrip("/")).resolve() if target else path
            if file.is_dir():
                file = file / "index.html"
            if not file.exists():
                fail(f"{path.relative_to(out)}: broken link {link}")
            if fragment and f'id="{fragment}"' not in pages[file]:
                fail(f"{path.relative_to(out)}: no element for {link}")


def main():
    parser = argparse.ArgumentParser(description="Build the website")
    parser.add_argument("--tool", type=Path, default=ROOT / "target/release/altermath", help="altermath binary")
    parser.add_argument("--out", type=Path, default=ROOT / "target/site", help="output folder, replaced on every run")
    args = parser.parse_args()

    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    pages = tomllib.loads((SITE / "rules.toml").read_text(encoding="utf-8"))
    docs, diff_docs = read_docs()
    tool = Tool(args.tool.resolve(), version)
    results = check(tool, pages, docs)

    files = {"": home_page(tool, pages, docs, results, version), "rules/schema-diff/": diff_page(tool, diff_docs)}
    files["guides/django/"] = django_page(tool, version)
    files["comparison/"] = comparison_page()
    for name, page in pages.items():
        files[f"rules/{name}/"] = rule_page(name, page, docs[name], results[name], pages, version)

    out = args.out.resolve()
    shutil.rmtree(out, ignore_errors=True)
    for path, text in files.items():
        (out / path).mkdir(parents=True, exist_ok=True)
        (out / path / "index.html").write_text(text, encoding="utf-8")
    (out / "404.html").write_text(missing_page(), encoding="utf-8")
    shutil.copy(SITE / "style.css", out / "style.css")
    urls = "".join(f"<url><loc>{BASE}{path}</loc></url>\n" for path in files)
    (out / "sitemap.xml").write_text(
        f'<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}</urlset>\n',
        encoding="utf-8",
    )
    check_links(out)
    print(f"{len(files)} pages in {out}")


if __name__ == "__main__":
    main()
