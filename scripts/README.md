# Release checks

Run these before tagging, beside the test suite, ruff and mypy. Each one has caught a
release that would otherwise have changed answers without saying so.

1. **Every changed answer, read.** Put the source of the last release beside the working
   tree and list every answer that differs:

   ```sh
   mkdir -p ../old && git archive v2.6.0 src | tar -x -C ../old
   python scripts/answer_sweep.py ../old/src src
   ```

   Each difference must belong to a family the changelog names, marked **Changes
   answers**. A difference nobody can name is a bug.

2. **The tool's shortcuts change nothing.** It reads every phrase the sweep reads, with
   and without the shortcut that skips settings a match cannot reach:

   ```sh
   python scripts/tool_shortcut_sweep.py
   ```

3. **A long fuzz.** The property tests draw 300 examples each in a normal run; before a
   release, draw many more:

   ```sh
   PROPERTY_EXAMPLES=20000 python -m pytest tests/test_properties.py
   ```

4. **The built wheel.** Build, install the wheel into a fresh environment, and run the
   suite against it rather than the source tree, so a file left out of the package fails
   here and not on PyPI:

   ```sh
   python -m build
   python -m venv ../wheel-env
   ../wheel-env/bin/pip install dist/date_wrangler-*.whl pytest hypothesis jsonschema
   ../wheel-env/bin/python -c "import date_wrangler; print(date_wrangler.__file__)"
   ../wheel-env/bin/python -m pytest -p no:cacheprovider
   ```

   The printed path must be inside `wheel-env`: the package lives under `src/`, so from
   the repository's root the tests import only what is installed. (On Windows the
   environment's programs are in `Scripts\`, not `bin/`.)
