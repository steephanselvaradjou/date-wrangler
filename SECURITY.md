# Security policy

## Supported versions

Security fixes go into the latest minor release of the current major version. Older
releases are not patched; upgrading within the major version is safe by the
[compatibility rules](README.md#what-counts-as-a-breaking-change).

## Reporting a vulnerability

Please do not open a public issue. Report it privately through GitHub:
**Security → Report a vulnerability** on this repository.

Include the input that triggers it, the version, and what you expected. You will get an
acknowledgement within seven days and a fix or a decision within thirty.

## What is in scope

- **Text that makes `parse()` slow.** The library reads text that people type, so a phrase
  whose cost grows faster than its length is a bug. Every pattern is tested for linear
  growth on long runs of blanks (`tests/test_long_runs.py`), but a report of a slow input
  is welcome.
- **SQL from `DateRange.sql()`.** Dates are written from `datetime.date` values and can
  only contain digits and hyphens. The column name is the caller's and is not checked by
  the default dialect, which the README says. A way to get anything other than a date or
  the caller's own column into the predicate is in scope.
- **The MCP server and the tool definition.** They take input from a model. Anything that
  makes them read a file, open a connection or run code is in scope; they should do none
  of those.

The library has one runtime dependency, `tzdata`, and only on Windows.
