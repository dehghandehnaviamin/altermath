# A corpus of MySQL and MariaDB migrations

77 migrations with a label for each database: safe, or what goes wrong. The labels do not come from the documentation alone. `verify.py` runs every migration on a real server, with 400,000 rows or more in each large table, and checks that the label holds.

## How the labels are checked

While a migration runs, a second session updates one row of the table every 10 milliseconds. The longest of these updates shows whether the migration blocks writes.

| Label | What must be measured |
|---|---|
| safe | Writes continue, the application's queries still work, and no row is lost |
| blocks writes | A write waits for at least half of the migration, and more than 0.3 seconds |
| blocks while it waits | A write waits for more than 3 seconds, since a long transaction holds the table |
| loses rows or values | Rows or values are missing afterwards |
| breaks running code | A query that worked before fails afterwards |
| lets in bad rows | A row that was rejected before is accepted, or an orphan exists |
| half done after a failure | Changes are still there after `ROLLBACK` |
| fails | The server rejects the statement |

The times are from one laptop. They show which statements block, not how long they take on your data.

Since version 11.2, MariaDB copies a table without blocking writes in many cases. Altermath does not know the version, so the labels describe earlier versions. They are checked on MariaDB 11.8 with `old_mode = LOCK_ALTER_TABLE_COPY`, which brings back the earlier behaviour. [measured.json](measured.json) also has the results without this setting.

## What the numbers do not say

The authors of Altermath wrote this corpus, and rules were corrected with its help. The numbers therefore show what is known to work and what is not, and say little about how Altermath does on migrations it has never seen. The labels are independent of that: they can be used to test any other tool.

Migrations that are missing here are welcome, above all those that Altermath judges wrongly.

## Results

✗ marks a missed risk or a false alarm. Low findings on safe migrations do not count as false alarms, since they are hints that never stop `ci`.

<!-- results -->

| | MySQL | MariaDB |
|---|---|---|
| Dangerous migrations with a finding | 47 of 49 | 46 of 48 |
| Dangerous migrations that `ci` stops by default | 37 of 49 | 36 of 48 |
| Safe migrations with a finding of Medium or higher | 3 of 27 | 4 of 28 |

### Dangerous

| Migration | What it does | MySQL | MariaDB | Altermath |
|---|---|---|---|---|
| [algorithm-copy](mysql/algorithm-copy.sql) | COPY blocks writes for a change that needs no copy. | blocks writes (1.0 s) | blocks writes (0.7 s) | `table-rewrite` High |
| [auto-increment-column](mysql/auto-increment-column.sql) | The rows are numbered while writes wait. | blocks writes (0.9 s) | blocks writes (0.6 s) | `table-rewrite` High<br>`add-unique-constraint` Low |
| [change-column-name](mysql/change-column-name.sql) | CHANGE with a new name: running code still uses the old one. | breaks running code | breaks running code | `alter-column-type` High<br>`rename-column` High |
| [check-constraint](mysql/check-constraint.sql) | All rows are checked while writes wait. | blocks writes (1.7 s) | blocks writes (0.7 s) | `add-check-constraint` High |
| [check-on-new-column](mysql/check-on-new-column.sql) | MySQL copies the table, MariaDB changes only its definition. | blocks writes (1.7 s) | safe | MySQL: `add-check-constraint` High<br>MariaDB: nothing |
| [column-charset](mysql/column-charset.sql) | A new character set for one column writes every row again. | blocks writes (1.1 s) | blocks writes (0.8 s) | `alter-column-type` High |
| [convert-charset](mysql/convert-charset.sql) | Every row is written again in the new character set. | blocks writes (1.1 s) | blocks writes (1.1 s) | `table-rewrite` High |
| [create-fulltext-index](mysql/create-fulltext-index.sql) | FULLTEXT indexes are not built online, also with CREATE INDEX. | blocks writes (1.6 s) | blocks writes (0.8 s) | `create-index-not-concurrent` High |
| [ddl-in-transaction](mysql/ddl-in-transaction.sql) | ALTER TABLE commits the INSERT before it, so ROLLBACK undoes nothing. | half done after a failure | half done after a failure | `implicit-commit` Medium |
| [delete-all-rows](mysql/delete-all-rows.sql) | The rows are gone. | loses rows or values | loses rows or values | `delete-without-where` Critical |
| [drop-column](mysql/drop-column.sql) | The values are gone. | loses rows or values | loses rows or values | `drop-column` Critical |
| [drop-default-of-new-column](mysql/drop-default-of-new-column.sql) | Inserts that do not know the new column fail. | breaks running code | breaks running code | `drop-default` Medium |
| [drop-default](mysql/drop-default.sql) | Inserts that rely on the default fail. | breaks running code | breaks running code | nothing ✗ |
| [drop-foreign-key](mysql/drop-foreign-key.sql) | Orphans are accepted from now on. | lets in bad rows | lets in bad rows | `drop-constraint` Medium |
| [drop-partition](mysql/drop-partition.sql) | The rows of the partition are gone. | loses rows or values | loses rows or values | `drop-partition` Critical |
| [drop-primary-key](mysql/drop-primary-key.sql) | The table is copied, and duplicates are possible afterwards. | blocks writes (0.8 s) | blocks writes (0.5 s) | `drop-constraint` High |
| [drop-table](mysql/drop-table.sql) | The rows are gone. | loses rows or values | loses rows or values | `drop-table` Critical |
| [drop-unique-index](mysql/drop-unique-index.sql) | Duplicates are accepted from now on. | lets in bad rows | lets in bad rows | `drop-index` Medium |
| [drop-view](mysql/drop-view.sql) | Running code still reads the view. | breaks running code | breaks running code | `drop-view` Medium |
| [enum-reorder](mysql/enum-reorder.sql) | The values of an ENUM change their order, which copies the table. | blocks writes (1.2 s) | blocks writes (0.8 s) | `alter-column-type` High |
| [exchange-partition](mysql/exchange-partition.sql) | The rows of the partition move to another table. | loses rows or values | loses rows or values | `partition-change` Medium |
| [foreign-key](mysql/foreign-key.sql) | All rows are checked while writes wait. | blocks writes (1.8 s) | blocks writes (1.0 s) | `add-foreign-key` High |
| [fulltext-index](mysql/fulltext-index.sql) | FULLTEXT indexes are not built online. | blocks writes (2.3 s) | blocks writes (0.8 s) | `create-index-not-concurrent` High |
| [ignore-duplicates](mysql/ignore-duplicates.sql) | IGNORE deletes rows with the same value. MySQL has removed the clause. | fails | loses rows or values | `unparsed-statement` High |
| [load-without-checks](mysql/load-without-checks.sql) | Orphans get in, and nothing finds them later. | lets in bad rows | lets in bad rows | `integrity-checks-off` Medium |
| [lock-shared](mysql/lock-shared.sql) | LOCK=SHARED blocks writes while an index is built that needs no lock. | blocks writes (0.9 s) | blocks writes (0.8 s) | `blocking-maintenance` High |
| [lock-tables](mysql/lock-tables.sql) | Nothing else can use the table until UNLOCK TABLES. | blocks writes (1.3 s) | blocks writes (0.6 s) | `blocking-maintenance` Medium |
| [modify-loses-attributes](mysql/modify-loses-attributes.sql) | MODIFY without NOT NULL and DEFAULT removes both. | lets in bad rows | lets in bad rows | `alter-column-type` High |
| [no-lock-timeout](mysql/no-lock-timeout.sql) | The change is instant, but it waits for a long query, and all other queries wait behind it. | blocks while it waits (4.6 s) | blocks while it waits (4.5 s) | `missing-lock-timeout` Low |
| [other-engine](mysql/other-engine.sql) | The table is copied and loses transactions. | blocks writes (0.9 s) | blocks writes (0.9 s) | `table-rewrite` High |
| [partition-by](mysql/partition-by.sql) | The rows move to the new partitions. | blocks writes (0.9 s) | blocks writes (0.6 s) | `table-rewrite` High |
| [prepared-drop-column](mysql/prepared-drop-column.sql) | The statement is chosen when the migration runs. | loses rows or values | loses rows or values | `drop-column` Critical |
| [procedure-that-deletes](mysql/procedure-that-deletes.sql) | The DELETE is inside a procedure. | loses rows or values | loses rows or values | `delete-without-where` Critical |
| [reference-on-new-column](mysql/reference-on-new-column.sql) | MySQL ignores the reference, MariaDB adds a foreign key. | safe | blocks writes (1.1 s) | MySQL: nothing<br>MariaDB: `add-foreign-key` High |
| [remove-partitioning](mysql/remove-partitioning.sql) | The rows move back to one table. | blocks writes (0.5 s) | blocks writes (0.3 s) | `table-rewrite` High |
| [rename-column](mysql/rename-column.sql) | Running code still uses the old name. | breaks running code | breaks running code | `rename-column` High |
| [rename-table](mysql/rename-table.sql) | Running code still uses the old name. | breaks running code | breaks running code | `rename-table` High |
| [reorganize-partition](mysql/reorganize-partition.sql) | The rows of the partition move while writes wait. | blocks writes (0.5 s) | blocks writes (0.5 s) | `partition-change` High |
| [required-column](mysql/required-column.sql) | Inserts that do not know the new column fail. | breaks running code | breaks running code | `add-not-null-column` Medium |
| [stored-column](mysql/stored-column.sql) | The value is calculated for every row. | blocks writes (1.2 s) | blocks writes (0.9 s) | `table-rewrite` High |
| [truncate-partition](mysql/truncate-partition.sql) | The rows of the partition are gone. | loses rows or values | loses rows or values | `drop-partition` Critical |
| [truncate-table](mysql/truncate-table.sql) | The rows are gone. | loses rows or values | loses rows or values | `truncate-table` Critical |
| [two-changes](mysql/two-changes.sql) | A cheap change is copied together with an expensive one. | blocks writes (2.5 s) | blocks writes (0.7 s) | `alter-column-type` High |
| [type-change](mysql/type-change.sql) | INT becomes BIGINT, which copies the table. | blocks writes (1.2 s) | blocks writes (0.7 s) | `alter-column-type` High |
| [update-all-rows](mysql/update-all-rows.sql) | The rows stay locked until the whole statement is done. | blocks writes (1.3 s) | blocks writes (0.5 s) | `update-without-where` High |
| [update-most-rows](mysql/update-most-rows.sql) | A condition that holds for most rows locks them just as long. | blocks writes (2.3 s) | blocks writes (0.6 s) | nothing ✗ |
| [update-true-condition](mysql/update-true-condition.sql) | The condition holds for every row. | blocks writes (1.5 s) | blocks writes (0.5 s) | `update-without-where` High |
| [uuid-default](mysql/uuid-default.sql) | Every row gets its own value. MySQL refuses the statement if it writes a binary log. | fails | blocks writes (0.9 s) | `table-rewrite` High |
| [varchar-past-255](mysql/varchar-past-255.sql) | The length needs a second byte. MariaDB can do this without a copy. | blocks writes (1.7 s) | safe | MySQL: `alter-column-type` High<br>MariaDB: `alter-column-type` High ✗ |
| [varchar-shorter](mysql/varchar-shorter.sql) | A shorter VARCHAR copies the table and fails on longer values. | blocks writes (1.3 s) | blocks writes (0.7 s) | `alter-column-type` High |

### Safe

| Migration | What it does | MySQL | MariaDB | Altermath |
|---|---|---|---|---|
| [add-column-with-default](mysql/add-column-with-default.sql) | The default is kept in the definition. | safe | safe | nothing |
| [add-column](mysql/add-column.sql) | Only the definition changes. | safe | safe | nothing |
| [add-index](mysql/add-index.sql) | Built while the table is in use. | safe | safe | nothing |
| [add-partition](mysql/add-partition.sql) | The new partition is empty. | safe | safe | nothing |
| [add-rows](mysql/add-rows.sql) | Rows for a new feature. | safe | safe | nothing |
| [add-unique-index](mysql/add-unique-index.sql) | Built while the table is in use. It fails if there are duplicates. | safe | safe | `add-unique-constraint` Low |
| [add-virtual-column](mysql/add-virtual-column.sql) | The value is calculated when it is read. | safe | safe | nothing |
| [create-index-online](mysql/create-index-online.sql) | Fails at once if it cannot be built online. | safe | safe | nothing |
| [create-index](mysql/create-index.sql) | Built while the table is in use. | safe | safe | nothing |
| [create-table](mysql/create-table.sql) | Nobody uses the table yet. | safe | safe | nothing |
| [delete-in-batches](mysql/delete-in-batches.sql) | Each statement locks few rows. | safe | safe | nothing |
| [enum-append-instant](mysql/enum-append-instant.sql) | A value at the end, with a guarantee that only the definition changes. | safe | safe | nothing |
| [enum-append](mysql/enum-append.sql) | A value at the end only changes the definition. | safe | safe | `alter-column-type` High ✗ |
| [guarded-add-column](mysql/guarded-add-column.sql) | The column is only added if it is missing. | safe | safe | nothing |
| [hide-index](mysql/hide-index.sql) | The first step to remove an index. | safe | – | nothing |
| [ignore-index](mysql/ignore-index.sql) | The first step to remove an index. | – | safe | nothing |
| [not-null-online](mysql/not-null-online.sql) | Rebuilt in place with a guarantee that writes continue. | safe | safe | nothing |
| [rebuild-table-online](mysql/rebuild-table-online.sql) | Rebuilt in place with a guarantee that writes continue. | safe | safe | nothing |
| [rebuild-table](mysql/rebuild-table.sql) | InnoDB rebuilds the table in place. | safe | safe | `table-rewrite` Medium ✗ |
| [rename-index](mysql/rename-index.sql) | Only the name of the index changes. | safe | safe | nothing |
| [replace-view](mysql/replace-view.sql) | The view keeps its name and columns. | safe | safe | nothing |
| [set-default](mysql/set-default.sql) | Only the definition changes. | safe | safe | nothing |
| [short-lock-timeout](mysql/short-lock-timeout.sql) | An instant change that waits for a long query, but gives up after a second. | safe | safe | nothing |
| [table-default-charset](mysql/table-default-charset.sql) | New columns use it, existing ones stay as they are. | safe | safe | nothing |
| [update-one-row](mysql/update-one-row.sql) | One row is locked. | safe | safe | nothing |
| [varchar-longer-online](mysql/varchar-longer-online.sql) | A longer VARCHAR below 256 bytes, with a guarantee that writes continue. | safe | safe | nothing |
| [varchar-longer](mysql/varchar-longer.sql) | A longer VARCHAR below 256 bytes only changes the definition. | safe | safe | `alter-column-type` High ✗ |

<!-- end of results -->

## Running it

```bash
cargo build --release
python3 bench/run.py           # writes the tables above
python3 bench/verify.py        # checks the labels, needs Docker and about 40 minutes
python3 bench/verify.py NAME   # checks one migration
```
