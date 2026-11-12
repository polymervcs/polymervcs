#!/bin/sh
# Replacement for cargo-generate-rpm's builtin auto-req, which uses ldd and so also requires every library the
# linked libraries pull in, pinned to the build distro's sonames (e.g. libicuuc.so.76). This only emits what the
# ELF files link directly, plus the symbol versions they use, in rpm's soname form.
# Reads file paths on stdin, like rpm's find-requires. Assumes 64-bit ELF files.
while read -r file; do
    objdump -p "$file" 2>/dev/null | awk '
        $1 == "NEEDED" { print $2 "()(64bit)" }
        $1 == "required" && $2 == "from" { lib = $3; sub(/:$/, "", lib) }
        lib != "" && $1 ~ /^0x/ { print lib "(" $4 ")(64bit)" }
        /^$/ { lib = "" }
    '
done | sort -u
