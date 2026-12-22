"""Every rule name the parser tests for is a name a match can have.

The parser decides by name -- ``raw.rule == "split_year"``, ``raw.rule in _WEAK_RULES`` --
and a name misspelled, or left behind when a rule is renamed, is a test that is never true:
nothing fails, and the case it was written for quietly goes back to its old answer.

A match is named for the rule that read it (``RULES``) or for the join that made it, written
as ``_Raw("comma_year", ...)``. This reads the source and checks every name compared with a
match's ``rule``, and every name in a set of rules, is one of those -- in every module of
the package, so a rule test moved from one file to another is still checked.
"""

from __future__ import annotations

import ast
from pathlib import Path

import date_wrangler
from date_wrangler.rules import RULES

PACKAGE = Path(date_wrangler.__file__).parent
TREES = {p.name: ast.parse(p.read_text(encoding="utf-8")) for p in sorted(PACKAGE.glob("*.py"))}


def _walk():
    """Every node in the package, with the file it is in."""
    for name, tree in TREES.items():
        for node in ast.walk(tree):
            yield name, node


def _strings(node: ast.AST) -> set[str]:
    return {
        n.value for n in ast.walk(node) if isinstance(n, ast.Constant) and isinstance(n.value, str)
    }


def _made_by_joins() -> set[str]:
    """The names a join gives the match it makes: ``_Raw("comma_year", ...)`` and
    ``rule = "shift_the" if ... else "shift"`` before ``_Raw(rule, ...)``."""
    names: set[str] = set()
    for _, node in _walk():
        if (
            isinstance(node, ast.Call)
            and isinstance(node.func, ast.Name)
            and node.func.id == "_Raw"
            and node.args
            and isinstance(node.args[0], ast.Constant)
        ):
            names.add(node.args[0].value)
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id == "rule" for t in node.targets
        ):
            names |= _strings(node.value)
    return names


def _is_rule(node: ast.AST) -> bool:
    return isinstance(node, ast.Attribute) and node.attr == "rule"


def _tested() -> dict[str, str]:
    """Each name compared with a match's ``rule``, or held in a module-level set whose name
    ends in ``_RULES`` or ``_ONLY``, with the file and line it is on."""
    found: dict[str, str] = {}
    for file, node in _walk():
        if isinstance(node, ast.Compare):
            sides = [node.left, *node.comparators]
            if any(_is_rule(s) for s in sides):
                for side in sides:
                    if not _is_rule(side) and not isinstance(side, ast.Name):
                        for name in _strings(side):
                            found.setdefault(name, f"{file}:{node.lineno}")
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id.endswith(("_RULES", "_ONLY")) for t in node.targets
        ):
            for name in _strings(node.value):
                found.setdefault(name, f"{file}:{node.lineno}")
    return found


def test_the_source_is_read_where_it_tests_rule_names():
    tested = _tested()
    # The reading itself must find what it is meant to: a few names known to be tested.
    assert {"split_year", "month", "to_now", "till_now", "shift_the"} <= set(tested)
    assert {"comma_year", "label_year", "shift", "shift_the", "within_of"} <= _made_by_joins()


def test_every_rule_name_tested_for_is_one_a_match_can_have():
    known = {rule.name for rule in RULES} | _made_by_joins()
    unknown = {name: line for name, line in _tested().items() if name not in known}
    assert not unknown, f"rule names no match has, by where they are tested: {unknown}"
