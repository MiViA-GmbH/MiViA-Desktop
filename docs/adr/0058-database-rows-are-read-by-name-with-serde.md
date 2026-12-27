# Database rows are read by name with serde

`serde_rusqlite` turns a row into a struct by column name. Domain types derive `Deserialize`, and enums that are stored as text get their codes from the same serde names through `serde_plain`, so the store keeps no mapping layer of its own. Every column of a query with a join, a union or a computed value has its own `AS` name. A test pins the stored codes, because renaming a variant would otherwise change the database format.

This lifts the ban on serde in the domain crate. serde is only a description of the types; formats such as JSON stay out of the domain.

## Considered Options

- Reading columns by number with hand-written mappers: the reader had to count columns, and values passed through tuples without names.
- An own trait for reading typed columns: more code to maintain for the same result, and slower than `serde_rusqlite` in our measurement.
- diesel: raw queries are not cached, and it has no support for `INDEXED BY` or `json_each`, so two query styles would remain.
- sqlx: checks queries at compile time, but only fixed ones, needs type hints for computed columns, and would make the synchronous write transaction async.
