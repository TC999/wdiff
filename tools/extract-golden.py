#!/usr/bin/env python3
"""Extract Autotest fixtures and golden expectations from upstream .at files.

Development-time helper only: it is not part of the Rust build and the
rewritten programs never read upstream/ at run time.

Usage:
    python3 tools/extract-golden.py [--upstream DIR] [--out DIR]

Outputs:
    tests/fixtures/<setup-slug>/<name>
    tests/golden/<setup-slug>/<NNN>_{cmd,status,stdout,stderr}

AT_CHECK argument values are copied verbatim after expanding Autotest
quadrigraphs (@<:@ -> '[', @:>@ -> ']', @S|@ -> '$', @%:@ -> '#',
@&t@ -> ''). A value such as "stderr" or "ignore-nolog" is a placeholder
used by the upstream testsuite; it is preserved for the P2 harness.
"""

import argparse
import pathlib
import re
import sys

QUADRIGRAPHS = {
    "@<:@": "[",
    "@:>@": "]",
    "@S|@": "$",
    "@%:@": "#",
    "@&t@": "",
}
QUAD_PREFIXES = tuple(QUADRIGRAPHS)


def expand_quadrigraphs(text):
    for source, target in QUADRIGRAPHS.items():
        text = text.replace(source, target)
    return text


def read_bracket(text, index):
    """Read one balanced m4 bracket expression starting at text[index] == '['.

    Quadrigraph sequences are copied without affecting nesting depth.
    Returns (content, index_after_closing_bracket).
    """
    if index >= len(text) or text[index] != "[":
        raise ValueError("expected '[' at byte %d" % index)
    depth = 1
    cursor = index + 1
    pieces = []
    while cursor < len(text):
        if text.startswith(QUAD_PREFIXES, cursor):
            for prefix in QUAD_PREFIXES:
                if text.startswith(prefix, cursor):
                    pieces.append(prefix)
                    cursor += len(prefix)
                    break
            continue
        char = text[cursor]
        if char == "[":
            depth += 1
            pieces.append(char)
        elif char == "]":
            depth -= 1
            if depth == 0:
                return "".join(pieces), cursor + 1
            pieces.append(char)
        else:
            pieces.append(char)
        cursor += 1
    raise ValueError("unbalanced bracket expression")


def skip_space(text, index):
    while index < len(text) and text[index] in " \t\r\n":
        index += 1
    return index


def read_argument(text, index):
    """Read one macro argument: a bracket expression or a bare token."""
    index = skip_space(text, index)
    if index < len(text) and text[index] == "[":
        return read_bracket(text, index)
    start = index
    while index < len(text) and text[index] not in ",)":
        index += 1
    return text[start:index].strip(), index


def parse_macro_arguments(text, index):
    """Parse comma-separated arguments after a macro name and '('."""
    arguments = []
    while True:
        value, index = read_argument(text, index)
        arguments.append(value)
        index = skip_space(text, index)
        if index >= len(text):
            raise ValueError("unterminated macro argument list")
        if text[index] == ",":
            index += 1
            continue
        if text[index] == ")":
            return arguments, index + 1
        raise ValueError("unexpected character in macro argument list: %r" % text[index])


def slugify(name):
    slug = re.sub(r"[^a-z0-9]+", "-", name.lower()).strip("-")
    return slug or "test"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", default="upstream/wdiff-1.2.3/tests")
    parser.add_argument("--out", default="tests")
    options = parser.parse_args()

    upstream = pathlib.Path(options.upstream)
    out_root = pathlib.Path(options.out)
    fixtures_root = out_root / "fixtures"
    golden_root = out_root / "golden"

    files = sorted(upstream.glob("*.at"))
    if not files:
        print("no .at files under %s" % upstream, file=sys.stderr)
        return 1

    macro = re.compile(r"AT_(SETUP|DATA|CHECK)\s*\(")
    data_count = 0
    check_count = 0
    setup_slug = "unscoped"

    for path in files:
        text = path.read_text(encoding="utf-8")
        for match in macro.finditer(text):
            kind = match.group(1)
            arguments, _end = parse_macro_arguments(text, match.end())
            if kind == "SETUP":
                setup_slug = slugify(arguments[0])
            elif kind == "DATA":
                name = arguments[0].strip()
                if not name:
                    continue
                target = fixtures_root / setup_slug / name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(expand_quadrigraphs(arguments[1]), encoding="utf-8")
                data_count += 1
            elif kind == "CHECK":
                command = expand_quadrigraphs(arguments[0])
                status = expand_quadrigraphs(arguments[1]).strip() or "0" if len(arguments) > 1 else "0"
                stdout = expand_quadrigraphs(arguments[2]) if len(arguments) > 2 else ""
                stderr = expand_quadrigraphs(arguments[3]) if len(arguments) > 3 else ""
                target_dir = golden_root / setup_slug
                target_dir.mkdir(parents=True, exist_ok=True)
                prefix = target_dir / ("%03d" % check_count)
                prefix.with_name(prefix.name + "_cmd").write_text(command, encoding="utf-8")
                prefix.with_name(prefix.name + "_status").write_text(status + "\n", encoding="utf-8")
                prefix.with_name(prefix.name + "_stdout").write_text(stdout, encoding="utf-8")
                prefix.with_name(prefix.name + "_stderr").write_text(stderr, encoding="utf-8")
                check_count += 1

    print("extracted %d AT_DATA fixture(s), %d AT_CHECK case(s)" % (data_count, check_count))
    print("  fixtures: %s" % fixtures_root)
    print("  golden:   %s" % golden_root)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
