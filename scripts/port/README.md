# Comparing the Rust core with the Python code

Only while the rules are carried over. Each script writes what the Python code answers, and a test
of the core reads that and says where it differs. From the root of the repository:

```bash
export PYTHONHASHSEED=0    # some lists of words are sets, whose order changes
python scripts/port/matches.py target/matches.json
DW_MATCHES=target/matches.json cargo test --release every_match -- --nocapture
python scripts/port/base.py target/base.json      # dates, ranges, fiscal years
python scripts/port/words.py target/words.json    # clean-up of the text, numbers in words
DW_BASE=target/base.json cargo test --release every_date -- --nocapture
```
