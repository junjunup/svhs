#!/bin/sh
# Plays the same tapes with VHS and svhs and prints the file sizes.
# Needs vhs, ffmpeg, vim and python3. Run from the root of the repository.
set -eu
out=$(mktemp -d)
size() { wc -c <"$1" | awk '{printf "%d KB", $1 / 1024 + 0.5}'; }
vhs --version; svhs --version
printf '%-8s %10s %10s %12s\n' tape gif svg 'svg (gzip)'
for t in vim log redraw; do
  vhs -q "bench/$t.tape" -o "$out/$t.gif"
  svhs -q "bench/$t.tape" -o "$out/$t.svg"
  gzip -k "$out/$t.svg"
  printf '%-8s %10s %10s %12s\n' "$t" "$(size "$out/$t.gif")" "$(size "$out/$t.svg")" "$(size "$out/$t.svg.gz")"
done
