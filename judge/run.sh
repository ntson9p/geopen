#!/bin/sh
# judge/run.sh [seed] [count]: has the engine draw and solve the chosen formulas, then random ones and some with zeros right
# beside a gap, and lets Arb check the results. Needs `pip install python-flint numpy`. PYTHON names another interpreter.
# SETS and KINDS name only some of them, like SETS=random KINDS="graphs speed". MODE is a kind of formulas, see formulas.py.
set -eu
cd "$(dirname "$0")/.."
python="${PYTHON:-python3}"
seed="${1:-1}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp judge/cases.txt "$work/chosen"
"$python" judge/formulas.py "$seed" "${2:-300}" "${MODE:-mix}" > "$work/random"
"$python" judge/formulas.py "$seed" "$((${2:-300} / 3 + 1))" tiny | cat judge/tiny.txt - > "$work/tiny"
cargo build -q --release -p geopen-core --example judge
bin="${CARGO_TARGET_DIR:-target}/release/examples/judge"
bad=0
for set in ${SETS:-chosen random tiny}; do
  for kind in ${KINDS:-graphs calculus commands algebra limits studies speed}; do
    case "$set $kind" in "tiny graphs" | "tiny commands" | "tiny studies" | "tiny speed") continue ;; esac
    echo "== $set formulas$([ "$set" = chosen ] || echo ", seed $seed"): $kind"
    if [ "$kind" = speed ]; then
      "$bin" speed < "$work/$set" || bad=1
      continue
    fi
    "$bin" "$kind" < "$work/$set" > "$work/json"
    "$python" -W ignore "judge/$kind.py" < "$work/json" || bad=1
  done
done
exit $bad
