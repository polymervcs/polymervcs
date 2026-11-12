# The package doesn't own its directories (cargo-generate-rpm's `dir` assets don't work), so rpm leaves them behind.
# Only empty ones are removed, as rpm would for owned directories.
if [ "$1" -eq 0 ]; then
    rmdir /usr/lib/polymervcs-gui/assets /usr/lib/polymervcs-gui 2>/dev/null || :
fi
