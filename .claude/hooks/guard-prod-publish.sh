#!/usr/bin/env bash
# PreToolUse hook (Bash): blocks commands that would wipe a SpacetimeDB database unless they
# explicitly target a local server. maincloud is PRODUCTION: never --delete-data there.
#
# Blocked: `spacetime publish` with --delete-data / -c / --clear-database, and `spacetime delete`,
# unless that spacetime command names a local server (-s local, --server local, localhost,
# 127.0.0.1). A destructive command that names no server is blocked too (fail-safe).
#
# Only real invocations count: the command is tokenized like a shell would (quotes respected) and
# split on ; & | ( ) and newlines; a segment matters only if the program it runs is `spacetime`.
# Text inside quotes or heredoc bodies that merely mentions these commands is not blocked.
exec python3 -I -c '
import json, re, shlex, sys

try:
    cmd = json.load(sys.stdin).get("tool_input", {}).get("command", "") or ""
except Exception:
    sys.exit(0)

OPS = "();<>|&\n"
WRAPPERS = {"sudo", "command", "exec", "env", "time", "nohup", "then", "do", "else", "{", "!", "xargs"}

def segments(text):
    lex = shlex.shlex(text, posix=True, punctuation_chars=OPS)
    lex.whitespace = " \t\r"
    lex.whitespace_split = True
    lex.commenters = "#"
    out, cur = [], []
    for tok in lex:
        if tok and set(tok) <= set(OPS):
            out.append(cur)
            cur = []
        else:
            cur.append(tok)
    out.append(cur)
    return out

def program_args(words):
    while words and (words[0] in WRAPPERS or re.match(r"^[A-Za-z_][A-Za-z0-9_]*=", words[0])):
        words = words[1:]
    return words

def destructive(args):
    sub = [a for a in args[1:] if not a.startswith("-")][:1]
    if sub == ["delete"]:
        return True
    if sub == ["publish"]:
        return any(a in ("--delete-data", "--clear-database", "-c") or a.startswith(("--delete-data=", "--clear-database=")) for a in args)
    return False

def local(args):
    text = " ".join(args)
    if re.search(r"maincloud", text, re.I):
        return False
    for i, a in enumerate(args):
        if a in ("-s", "--server") and i + 1 < len(args) and args[i + 1] == "local":
            return True
        if a in ("--server=local", "-slocal"):
            return True
    return bool(re.search(r"localhost|127\.0\.0\.1", text))

def block():
    print("Blocked: this would delete data in a SpacetimeDB database that is not explicitly local. "
          "maincloud is PRODUCTION; never use --delete-data / -c or spacetime delete there. "
          "For a local reset, add -s local. If a schema change seems to need a reset, redesign it as an "
          "additive migration (new table, or a new column with #[default]).", file=sys.stderr)
    sys.exit(2)

try:
    segs = segments(cmd)
except ValueError:
    # Unparseable (e.g. unbalanced quotes): be conservative about obvious destructive text.
    if re.search(r"(^|[\s;&|(])spacetime\s+(publish\b.*(--delete-data|--clear-database|\s-c\b)|delete\b)", cmd) and not re.search(r"-s\s+local|--server[\s=]+local|localhost|127\.0\.0\.1", cmd):
        block()
    sys.exit(0)

for words in segs:
    args = program_args(words)
    if args and args[0].split("/")[-1] == "spacetime" and destructive(args) and not local(args):
        block()
sys.exit(0)
'
