#!/usr/bin/env bash
# Compares a rebuilt library with the one shipped in the image.
# usage: verify-fidelity.sh <shipped.so> <rebuilt.so> [class-prefix-for-accessor-check]
#   1. exported dynamic symbol set (defined symbols, names only)
#   2. function sizes: dynamic symbols plus the embedded local symbol table
#      (".gnu_debugdata"), matched by name
#   3. small member accessors of the given class (mangled prefix, e.g.
#      the mangled prefix of the class): disassembly compared with
#      addresses removed, so differing field offsets show up as differences
set -euo pipefail
export LC_ALL=C
A=$1 B=$2 CLS=${3:-}
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT

dynsyms() { nm -D --defined-only "$1" | awk '{print $3}' | sed 's/@.*//' | sort -u; }
# name -> size for every function we can see (dynamic + embedded local table)
funcsizes() {
  local so=$1 out=$2
  nm -D -S --defined-only "$so" | awk 'NF==4 && $3 ~ /[TtWw]/ {print $4, strtonum("0x"$2)}' > "$out.raw"
  if objcopy --dump-section .gnu_debugdata="$T/dd.xz" "$so" "$T/junk" 2>/dev/null && [ -s "$T/dd.xz" ]; then
    xz -dc "$T/dd.xz" > "$T/dd"
    nm -S "$T/dd" | awk 'NF==4 && $3 ~ /[TtWw]/ {print $4, strtonum("0x"$2)}' >> "$out.raw"
    rm -f "$T/dd" "$T/dd.xz"
  fi
  # drop per-module hash suffixes of promoted local symbols, keep the largest
  sed -E 's/\.[0-9a-f]{32}( |$)/\1/; s/\.llvm\.[0-9]+( |$)/\1/' "$out.raw" |
    sort -k1,1 -k2,2nr | awk '!seen[$1]++' > "$out"
}

echo "== sizes: shipped $(stat -c %s "$A") bytes, rebuilt $(stat -c %s "$B") bytes"
for s in .text .rodata .data.rel.ro .eh_frame .dynsym .gnu_debugdata; do
  a=$(readelf -S -W "$A" | awk -v s=$s '$2==s{print strtonum("0x"$6)} $3==s{print strtonum("0x"$7)}' | head -1)
  b=$(readelf -S -W "$B" | awk -v s=$s '$2==s{print strtonum("0x"$6)} $3==s{print strtonum("0x"$7)}' | head -1)
  printf '   %-15s shipped %8s  rebuilt %8s\n' "$s" "${a:-0}" "${b:-0}"
done
echo "== NEEDED / SONAME"
diff <(readelf -d "$A" | grep -E 'NEEDED|SONAME|FLAGS') <(readelf -d "$B" | grep -E 'NEEDED|SONAME|FLAGS') && echo "   identical"

dynsyms "$A" > "$T/da"; dynsyms "$B" > "$T/db"
echo "== exported symbols: shipped $(wc -l < "$T/da"), rebuilt $(wc -l < "$T/db"), common $(comm -12 "$T/da" "$T/db" | wc -l)"
echo "   only in shipped: $(comm -23 "$T/da" "$T/db" | wc -l)"; { comm -23 "$T/da" "$T/db" | head -40 | sed "s/^/     - /"; } || true
echo "   only in rebuilt: $(comm -13 "$T/da" "$T/db" | wc -l)"; { comm -13 "$T/da" "$T/db" | head -40 | sed "s/^/     + /"; } || true

funcsizes "$A" "$T/fa"; funcsizes "$B" "$T/fb"
join "$T/fa" "$T/fb" > "$T/j"
awk -v na="$(wc -l < "$T/fa")" '
  { n++; d = $3 - $2; if (d < 0) d = -d; m = ($2 > $3 ? $2 : $3);
    if (d == 0) ex++; else if (d <= 8 || d <= m * 0.05) cl++; else far++ }
  END { printf "== function sizes: %d named functions in shipped, %d matched by name\n", na, n;
        printf "   exact %d (%.1f%%), within 5%% or 8 bytes %d (%.1f%%), different %d (%.1f%%)\n",
               ex, 100*ex/n, cl, 100*cl/n, far, 100*far/n }' "$T/j"
echo "   largest differences (name shipped rebuilt):"
awk '{d=$3-$2; if (d<0) d=-d; print d, $1, $2, $3}' "$T/j" | sort -rn | { head -8 || true; } | awk '{print "     ", $2, $3, $4}' | cut -c1-160 || true

if [ -n "$CLS" ]; then
  # accessors: exported member functions of the class up to 48 bytes
  nm -D -S --defined-only "$A" | awk -v c="$CLS" 'NF==4 && index($4,c)==1 && strtonum("0x"$2) <= 48 {print $4}' |
    sed 's/@.*//' | sort -u > "$T/acc"
  same=0 diffn=0 total=0
  dis() { # so sym
    local line addr size
    line=$(nm -D -S --defined-only "$1" | awk -v s="$2" '$4==s{print $1, $2}' | head -1)
    [ -n "$line" ] || return 1
    addr=$((16#${line%% *})); size=$((16#${line##* }))
    # (objdump complains about the packed relocation section; that is harmless)
    { objdump -d --no-show-raw-insn --start-address=$addr --stop-address=$((addr+size)) "$1" 2>/dev/null || true; } |
      awk -F'\t' 'NF>=2 {print $2}' |
      sed -E 's/ +#.*//; s/[0-9a-f]+ <[^>]*>/ADDR/g; s/-?0x[0-9a-f]+\(%rip\)/RIP/g; s/\s+$//'
  }
  while read -r sym; do
    total=$((total+1))
    if dis "$A" "$sym" > "$T/x" && dis "$B" "$sym" > "$T/y" && cmp -s "$T/x" "$T/y"; then
      same=$((same+1))
    else
      diffn=$((diffn+1)); echo "   differs: $sym"
    fi
  done < "$T/acc"
  echo "== accessors of $CLS (<=48 bytes): $total, identical code (field offsets agree) $same, different $diffn"
fi
