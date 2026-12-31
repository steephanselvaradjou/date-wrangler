# Comparing the Rust core with the Python code

Only while the rules are carried over. Each script writes what the Python code answers, and a test
of the core reads that and says where it differs. From the root of the repository:

```bash
export PYTHONHASHSEED=0    # some lists of words are sets, whose order changes
python scripts/port/matches.py target/matches.json
DW_MATCHES=target/matches.json cargo test --release every_match -- --nocapture
python scripts/port/base.py target/base.json      # dates, ranges, fiscal years
python scripts/port/readers.py target/readers.json 1    # what each rule reads; 1 is the random set
python scripts/port/scan.py target/scan.json 1    # what is found in whole texts
python scripts/port/parse.py target/parse.json 1    # what whole texts give, with diagnostics
python scripts/port/outputs.py target/outputs.json 1    # phrases, SQL, JSON, texts rewritten
python scripts/port/words.py target/words.json    # clean-up of the text, numbers in words
DW_READERS=target/readers.json cargo test --release every_rule_reads -- --nocapture
DW_SCAN=target/scan.json cargo test --release every_scan -- --nocapture
DW_PARSE=target/parse.json cargo test --release every_text -- --nocapture
DW_OUTPUTS=target/outputs.json cargo test --release --all-features every_output -- --nocapture
DW_BASE=target/base.json cargo test --release every_date -- --nocapture
```

`openings.py` writes `openings.rs`, the table of how each rule can begin.
