#!/usr/bin/env bash
# Prints a bit of everything a terminal can show.
e=$'\e'
c() { printf '%s[%sm%s%s[0m' "$e" "$1" "$2" "$e"; }
bar() {
  local i n=$1
  printf '\r  building '
  for ((i = 0; i < 40; i++)); do
    if ((i < n)); then printf '%s[38;2;%d;%d;%dm█' "$e" $((245 - i * 3)) $((120 + i * 3)) $((140 + i * 2)); else printf '%s[90m░' "$e"; fi
  done
  printf '%s[0m %3d%%' "$e" $((n * 100 / 40))
}
printf '%s[?25l' "$e"
for ((k = 0; k <= 40; k += 2)); do bar $k; sleep 0.04; done
printf '\n\n'
printf '  ╭──────────┬──────────┬──────────╮\n'
printf '  │ %s │ %s │ %s │\n' "$(c 1 'package ')" "$(c 1 'tests   ')" "$(c 1 'time    ')"
printf '  ├──────────┼──────────┼──────────┤\n'
while read -r name mark tests time; do
  printf '  │ %-8s │ %s %-6s │ %8s │\n' "$name" "$(c "$mark" "$([ "$mark" = 32 ] && echo ✔ || echo ✘)")" "$tests" "$time"
  sleep 0.15
done <<<'core 32 128 0.41s
parser 32 77 0.18s
render 31 63 1.02s'
printf '  ╰──────────┴──────────┴──────────╯\n\n'
printf '  %s  %s  %s  %s  %s  %s\n' "$(c 1 bold)" "$(c 3 italic)" "$(c 4 underline)" "$(c 9 strike)" "$(c 7 ' inverse ')" "$(c 2 faint)"
printf '  日本語  中文  한국어  Ελλάδα  🚀 🎉  ▁▂▃▄▅▆▇█  ╔═╦═╗ ┏━┳━┓\n'
printf '%s[?25h' "$e"
