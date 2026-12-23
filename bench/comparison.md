# A personal comparison with other tools

How Altermath and three other linters for PostgreSQL migrations do on the same files.

> **Please read this first.** This is a personal benchmark by the author of Altermath, who is not neutral. It was made once, in December 2026, on one machine: an Apple M1 with 8 GB of memory and macOS 27.2, with PostgreSQL 17.7. Other files, versions, options and machines give other numbers. It measures one narrow question and does not say which tool is the best for you.

[Squawk](https://github.com/sbdchd/squawk), [pgfence](https://github.com/flvmnt/pgfence) and [MigrationPilot](https://github.com/mickelsamuel/migrationpilot) are good open source projects, and Altermath has learned from the ideas that they made common. Each does things that are not measured here, and Altermath is a beta. If your team already uses one of them, that is a good place to be.

## The question

Which statements make PostgreSQL rewrite, scan or index a table that is in use, while others wait for its lock? And how many of the findings about that are right?

The answer does not come from the documentation of any tool. Every migration was run on a real server, whose log says what each statement did.

## Results

12 open source projects with 1,168 migration files. No rule of Altermath had been tried on them before. In 709 statements, PostgreSQL did such work on a table in use.

<!-- accuracy -->

| Tool | Statements found | Findings that were right |
|---|---|---|
| Altermath 1.0.0-beta.7 | 99.7% (707 of 709) | 96.2% (701 of 729) |
| pgfence 0.10.0 | 99.2% (703 of 709) | 81.5% (699 of 858) |
| Squawk 2.75.0 | 95.8% (679 of 709) | 96.8% (675 of 697) |
| MigrationPilot 1.6.4 | 92.0% (652 of 709) | 49.5% (645 of 1,302) |

<!-- end of accuracy -->

- Squawk had the largest share of right findings.
- Most of the other findings of pgfence and MigrationPilot are about tables that the same file creates. That can be a choice: such a warning is still useful if the file may run on a table that exists.
- Altermath reads all files of a project in order, so it often knows the type of a column. The others were given the same files, but judge each on its own.

The numbers of Altermath are those of the first run. Its mistakes were then corrected, and the version after beta.7 finds all 709, with 99.2% of its findings right (703 of 709). That is no longer a fair comparison, since the other tools had no such chance.

## Speed

3,768 files of other projects, and one small file. The median of several runs, on the machine above, which was also doing other work.

<!-- speed -->

| Tool | 3,768 files | One file |
|---|---|---|
| Squawk 2.75.0 | 0.15 s | 15 ms |
| Altermath 1.0.0-beta.7 | 0.52 s | 12 ms |
| pgfence 0.10.0 | 1.9 s | 253 ms |
| MigrationPilot 1.6.4 | 8.4 s | 248 ms |

<!-- end of speed -->

Squawk is about three times as fast as Altermath on many files. A pull request has only a few, and for those all four are fast enough.

## How it was done

- **Projects:** AppFlowy Cloud, Atuin, Boundary, Concourse, Ente, Hoppscotch, Linkwarden, Midday, OpenFGA, Rallly, Svix and Typebot, as they were in December 2026. They are thanked for their work in the open. Nothing here is a judgement of their migrations, many of which ran when the tables were small.
- **Ground truth:** The files of a project were run in order on an empty database with `client_min_messages = debug1`. The log then has lines such as `rewriting table`, `verifying table`, `validating foreign key constraint` and `building index`. 466 statements that failed there, for example for want of an extension, are left out.
- **In use:** A table counts as in use unless the same file creates it. Statements with `CONCURRENTLY` and `VALIDATE CONSTRAINT` do not count, since others can go on meanwhile.
- **Options:** Squawk and pgfence ran with `--assume-in-transaction`, since most migration tools open a transaction. On earlier files it gave Squawk far better results than its default. Otherwise all tools ran with their defaults. MigrationPilot was given single files where it did not accept a folder.
- **Found:** The tool reports the statement under one of the rules below, or under its rule for a required column without a default.
- **Right:** A finding of the rules below is right if PostgreSQL did such work in that statement.

| Tool | Rules that were compared |
|---|---|
| Altermath | `table-rewrite`, `alter-column-type`, `set-not-null`, `add-check-constraint`, `create-index-not-concurrent`, `add-unique-constraint`, `add-foreign-key` |
| Squawk | `require-concurrent-index-creation`, `constraint-missing-not-valid`, `adding-foreign-key-constraint`, `changing-column-type`, `adding-not-nullable-field`, `disallowed-unique-constraint`, `adding-field-with-default`, `adding-serial-primary-key-field` |
| pgfence | `create-index-not-concurrent`, `add-constraint-fk-no-not-valid`, `alter-column-type`, `alter-column-set-not-null`, `add-constraint-check-no-not-valid`, `add-pk-without-using-index`, `add-constraint-unique`, `add-constraint-exclude`, `set-logged-unlogged`, and those for `ADD COLUMN` with a foreign key, custom type, default, unique, check, serial, stored or identity column |
| MigrationPilot | MP001, MP002, MP003, MP005, MP006, MP007, MP015, MP018, MP027, MP030, MP031, MP032, MP047, MP062 |

## What it does not say

- Findings about lost data, renamed columns, timeouts and style are not compared.
- Which rules answer the question was decided by the author of Altermath. A mistake there would hurt the other tools most.
- Only PostgreSQL 17 was used, and tables were nearly empty. What was measured is the kind of work, not its duration.
- The other tools move fast, and later versions may do better.

If something here is wrong or unfair to a tool, please [open an issue](https://github.com/dehghandehnaviamin/altermath/issues). It will be corrected.
