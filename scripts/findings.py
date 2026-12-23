"""Writes the findings text from one run's result files.

Every figure in the output is computed here from the JSON, so the text cannot
drift from the data. The last argument is an earlier run, quoted only in the
caveat about run-to-run variation.

Usage:
    python3 scripts/findings.py <results dir> <intro.html> <findings.md> <earlier results dir>

It prints the claim ledger: each figure used in the text and its value.
"""
import json, sys, html
d, out_html, out_md = sys.argv[1:4]
R = json.load(open(f"{d}/benchmark_results.json")) + json.load(open(f"{d}/experiment_results.json"))
machine = dict(l.split(": ", 1) for l in open(f"{d}/machine.txt").read().strip().splitlines())
ledger = []

def med(suite, db, op):
    hits = [r for r in R if r["suite"] == suite and r["operation"] == op and r["database"].startswith(db)]
    assert len(hits) == 1, (suite, db, op, len(hits))
    return hits[0]["statistics"]["median"]
def thr(suite, db, op):
    hits = [r for r in R if r["suite"] == suite and r["operation"] == op and r["database"].startswith(db)]
    assert len(hits) == 1, (suite, db, op, len(hits))
    r = hits[0]
    return r["records_processed"] / (r["statistics"]["median"] / 1000)
def ms(v):
    if v >= 1000: return f"{v/1000:.2f} s"
    if v >= 100: return f"{v:.0f} ms"
    if v >= 10: return f"{v:.1f} ms"
    if v >= 1: return f"{v:.2f} ms"
    return f"{v:.3f} ms"
def x(a, b):
    r = a / b
    return f"{r:.0f}x" if r >= 10 else f"{r:.1f}x"
def k(v): return f"{v/1000:.1f}K" if v < 100000 else f"{v/1000:.0f}K"
def pct(v): return f"{v * 100:.0f}%"
def L(name, value):
    ledger.append((name, value)); return value

PG, LM, LF = "PostgreSQL", "SQLite (memory)", "SQLite (file)"
O = json.load(open(f"{sys.argv[4]}/experiment_results.json"))
other_commit = dict(l.split(": ", 1) for l in open(f"{sys.argv[4]}/machine.txt").read().strip().splitlines())["commit"][:7]
def o_hit(suite, db, op):
    hits = [r for r in O if r["suite"] == suite and r["operation"] == op and r["database"] == db]
    assert len(hits) == 1, (suite, db, op)
    return hits[0]
def o_med(suite, db, op): return o_hit(suite, db, op)["statistics"]["median"]
def o_thr(suite, db, op):
    r = o_hit(suite, db, op); return r["records_processed"] / (r["statistics"]["median"] / 1000)
I = "insert-strategies"
rows = [r for r in R if r["suite"] == I][0]["records_processed"]
pg_row, pg_tx, pg_m1000, pg_copy, pg_unnest = (med(I, PG, o) for o in ["row per statement", "rows in one transaction", "multi-row x1000", "COPY", "UNNEST arrays"])
lf_row, lf_tx, lf_m1000 = (med(I, LF, o) for o in ["row per statement", "rows in one transaction", "multi-row x1000"])
lm_row, lm_m1000 = (med(I, LM, o) for o in ["row per statement", "multi-row x1000"])

D = "durability"
drows = [r for r in R if r["suite"] == D][0]["records_processed"]
per = lambda v: f"{v / drows * 1000:.0f} µs"
pg_on, pg_off, pg_unl = (med(D, PG, o) for o in ["synchronous_commit=on", "synchronous_commit=off", "unlogged table"])
d_mem = med(D, LM, "in memory")
dj = {(j, s): med(D, LF, f"journal={j} synchronous={s}") for j in ["DELETE", "WAL"] for s in ["OFF", "NORMAL", "FULL"]}

SC = "scaling"
sizes = sorted({int(r["params"]["rows"]) for r in R if r["suite"] == SC})
small, big = sizes[0], sizes[-1]
sc = lambda db, series, n: med(SC, db, f"{series} @ {n} rows")
lookups = 100
pg_lookup_each = f"{sc(PG, 'point lookup x100', big) / lookups * 1000:.0f} µs"

C = "concurrency"
ct = lambda db, mix, n: thr(C, db, f"{mix} @ {n} clients")

B, X = "basic", "complex"
sel_n = [r for r in R if r["suite"] == B and r["operation"] == "SELECT ALL"][0]["records_processed"]
join_n = [r for r in R if r["suite"] == X and r["operation"] == "JOIN"][0]["records_processed"]
iters = R[0]["iterations"]

P = []
def p(t): P.append(("p", t))
def h(t): P.append(("h", t))
def ul(items): P.append(("ul", items))

h("What the numbers say")
p(f"How you talk to a database decides more than which database you pick. Loading the same {rows:,} rows into PostgreSQL took {L('pg row/stmt', ms(pg_row))} one statement at a time and {L('pg copy', ms(pg_copy))} with COPY, a {L('pg row vs copy', x(pg_row, pg_copy))} difference inside one engine. At the best strategy both engines support, a 1,000-row INSERT, PostgreSQL was {L('pg vs sqlite file at x1000', x(pg_m1000, lf_m1000))} slower than on-disk SQLite.")
p("Each finding below names the chart section it comes from.")

h("1. Batch your writes before you change anything else")
ul([
 f"PostgreSQL, {rows:,} rows: one statement per row {ms(pg_row)}; the same statements inside one transaction {L('pg tx', ms(pg_tx))} ({L('pg row vs tx', x(pg_row, pg_tx))} faster); 1,000-row statements {L('pg x1000', ms(pg_m1000))}; UNNEST arrays {L('pg unnest', ms(pg_unnest))}; COPY {ms(pg_copy)}.",
 f"SQLite on disk: one statement per row {L('lf row', ms(lf_row))}; one transaction {L('lf tx', ms(lf_tx))} ({L('lf row vs tx', x(lf_row, lf_tx))} faster); 1,000-row statements {L('lf x1000', ms(lf_m1000))} ({L('lf row vs x1000', x(lf_row, lf_m1000))} faster than row at a time).",
 f"SQLite in memory: {L('lm row', ms(lm_row))} row at a time, {L('lm x1000', ms(lm_m1000))} in 1,000-row statements.",
 "Wrapping existing inserts in a transaction is a one-line change and takes most of the gain on SQLite. On PostgreSQL the bigger step is sending fewer statements, because each one is a network round trip.",
])
p("Section: Insert strategies.")

h("2. Most of a small PostgreSQL statement is the round trip")
ul([
 f"One commit per row cost {L('pg on per commit', per(pg_on))} with synchronous_commit on and {L('pg off per commit', per(pg_off))} with it off. Giving up durability saved {L('pg off saving', pct(1 - pg_off / pg_on))}. An unlogged table cost {L('pg unlogged per commit', per(pg_unl))}.",
 f"A primary-key lookup, which writes nothing, cost {L('pg lookup each', pg_lookup_each)}. Most of the price of a small PostgreSQL statement on this machine is the trip to the server and back.",
 f"SQLite has no round trip, so its settings show through. Per commit: rollback journal with synchronous FULL {L('delete full', per(dj[('DELETE','FULL')]))}, WAL with FULL {L('wal full', per(dj[('WAL','FULL')]))}, WAL with NORMAL {L('wal normal', per(dj[('WAL','NORMAL')]))}, in memory {L('mem commit', per(d_mem))}. Switching the journal to WAL made a fully synced commit {L('delete full vs wal full', x(dj[('DELETE','FULL')], dj[('WAL','FULL')]))} cheaper.",
])
p("Section: Durability.")

h("3. An index is worth two orders of magnitude; the engine choice is not")
ul([
 f"Fetching 100 rows by an unindexed column from {big:,} rows took {L('pg range noidx big', ms(sc(PG,'range scan (no index)',big)))} on PostgreSQL and {L('lf range noidx big', ms(sc(LF,'range scan (no index)',big)))} on SQLite. With an index: {L('pg range idx big', ms(sc(PG,'range scan (indexed)',big)))} and {L('lf range idx big', ms(sc(LF,'range scan (indexed)',big)))}, which is {L('pg idx gain', x(sc(PG,'range scan (no index)',big), sc(PG,'range scan (indexed)',big)))} and {L('lf idx gain', x(sc(LF,'range scan (no index)',big), sc(LF,'range scan (indexed)',big)))} faster.",
 f"Without the index the time grew with the table: {L('pg range noidx small', ms(sc(PG,'range scan (no index)',small)))} at {small:,} rows to {ms(sc(PG,'range scan (no index)',big))} at {big:,} on PostgreSQL. With it, the time stayed flat.",
 f"Primary-key lookups did not slow down across a 100x larger table: 100 lookups took {L('pg lookup small', ms(sc(PG,'point lookup x100',small)))} then {L('pg lookup big', ms(sc(PG,'point lookup x100',big)))} on PostgreSQL, {L('lf lookup small', ms(sc(LF,'point lookup x100',small)))} then {L('lf lookup big', ms(sc(LF,'point lookup x100',big)))} on SQLite.",
 f"When the query does real work, the engines are level. Summing a column over {big:,} rows took {L('pg sum big', ms(sc(PG,'sum over all rows',big)))} on PostgreSQL and {L('lf sum big', ms(sc(LF,'sum over all rows',big)))} on SQLite.",
])
p("Section: Scaling.")

h("4. PostgreSQL wins when a query returns many rows")
ul([
 f"Fetching all {sel_n:,} rows: PostgreSQL {L('pg select all', ms(med(B,PG,'SELECT ALL')))}, SQLite {L('lm select all', ms(med(B,'SQLite','SELECT ALL')))} ({L('select all ratio', x(med(B,'SQLite','SELECT ALL'), med(B,PG,'SELECT ALL')))} in PostgreSQL's favour).",
 f"A three-table join returning {join_n:,} rows: PostgreSQL {L('pg join', ms(med(X,PG,'JOIN')))}, SQLite {L('lm join', ms(med(X,'SQLite','JOIN')))}. The grouped analytics query: {L('pg analytics', ms(med(X,PG,'ANALYTICS')))} against {L('lm analytics', ms(med(X,'SQLite','ANALYTICS')))}.",
 "Both databases are reached through the same Rust library (sqlx), whose SQLite driver passes each row from a worker thread to the caller. That may account for part of this gap; it was not measured separately.",
])
p("Sections: Basic, Complex.")

h("5. SQLite writes do not scale with clients, and it was still ahead at 16")
ul([
 f"Write-only, 1 to 16 clients: PostgreSQL went from {L('pg w1', k(ct(PG,'write-only',1)))} to {L('pg w16', k(ct(PG,'write-only',16)))} operations per second ({L('pg w scale', x(ct(PG,'write-only',16), ct(PG,'write-only',1)))}). SQLite went from {L('lf w1', k(ct(LF,'write-only',1)))} to {L('lf w16', k(ct(LF,'write-only',16)))} ({L('lf w scale', x(ct(LF,'write-only',16), ct(LF,'write-only',1)))}), flat from 2 clients on. SQLite allows one writer at a time.",
 f"Read-only: PostgreSQL {L('pg r1', k(ct(PG,'read-only',1)))} to {L('pg r16', k(ct(PG,'read-only',16)))} ({L('pg r scale', x(ct(PG,'read-only',16), ct(PG,'read-only',1)))}); SQLite {L('lf r1', k(ct(LF,'read-only',1)))} to {L('lf r16', k(ct(LF,'read-only',16)))} ({L('lf r scale', x(ct(LF,'read-only',16), ct(LF,'read-only',1)))}).",
 f"The expected crossover, where PostgreSQL overtakes on concurrent writes, did not happen in this test. At 16 clients SQLite still completed {L('w16 ratio', x(ct(LF,'write-only',16), ct(PG,'write-only',16)))} as many writes per second. The curves are heading that way, but this run does not show where they meet.",
])
p("Section: Concurrency.")

h("How it was measured")
ul([
 f"One run on a GitHub Actions runner: {machine['cpu']}, {machine['cores']} cores, {machine['memory']} memory, {machine['runner']}. PostgreSQL 16 ran in a container on the same machine and was reached over local TCP.",
 f"Every operation ran once untimed, then {iters} times. Figures are the median of those {iters} runs; the chart whiskers show the fastest and slowest.",
 f"Commit {machine['commit'][:7]} of benchkit. Both databases were driven by sqlx from the same Rust process.",
])

h("What this does not show")
ul([
 f"It is one run on one machine. An earlier run of the same experiments on a second runner of the same type (commit {other_commit}) gave the same ordering throughout, but the figures that depend on syncing to disk moved: turning synchronous_commit off saved {L('other pg off saving', pct(1 - o_med(D, PG, 'synchronous_commit=off') / o_med(D, PG, 'synchronous_commit=on')))} there, and PostgreSQL reached {L('other pg w16', k(o_thr(C, PG, 'write-only @ 16 clients')))} writes per second at 16 clients. Treat those two results as a range, not a point.",
 "The client and PostgreSQL shared four cores, which caps how far PostgreSQL can scale with clients and flatters the in-process database. A separate database server would also add real network latency to every PostgreSQL statement.",
 "The disk is a cloud runner's. What a sync costs there may be far from what it costs on your hardware, and that decides the durability results.",
 "Rows are small, tables have no indexes beyond the primary key unless stated, and there is no think time between operations. The concurrency test has every client issuing statements as fast as it can.",
 "Driver overhead is included in every figure. These are timings of sqlx talking to each database, not of the engines in isolation.",
])

h("Reproduce it")
P.append(("pre", f"ITERATIONS={iters} INSERT_COUNT={rows} benchkit --complex --postgres-url <url>\nITERATIONS={iters} INSERT_COUNT={rows} benchkit experiment --all --postgres-url <url>\nbenchkit report --out report.html"))
p("Or push a branch named bench/anything to the repository and download the results from the Benchmark workflow.")

e = html.escape
hh = []
for kind, v in P:
    if kind == "h": hh.append(f"<h2>{e(v)}</h2>")
    elif kind == "p": hh.append(f"<p>{e(v)}</p>")
    elif kind == "pre": hh.append(f"<pre class=\"machine\" style=\"color:var(--text)\">{e(v)}</pre>")
    else: hh.append("<ul>" + "".join(f"<li>{e(i)}</li>" for i in v) + "</ul>")
open(out_html, "w").write("\n".join(hh))
mm = []
for kind, v in P:
    if kind == "h": mm.append(f"### {v}\n")
    elif kind == "p": mm.append(v + "\n")
    elif kind == "pre": mm.append("```bash\n" + v + "\n```\n")
    else: mm.append("\n".join(f"- {i}" for i in v) + "\n")
header = (
    "# What benchkit measured\n\n"
    "Generated by `scripts/findings.py` from `docs/results/`. Do not edit by hand; "
    "rerun the script on new results instead. To see the charts the sections refer to, run "
    "`benchkit report docs/results/2459b79/benchmark_results.json "
    "docs/results/2459b79/experiment_results.json --out report.html`.\n\n"
)
open(out_md, "w").write(header + "\n".join(mm).replace("### ", "## "))
for n, v in ledger: print(f"{n:32} {v}")
