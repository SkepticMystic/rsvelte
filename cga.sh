#!/bin/bash
# cga.sh <out> [n]: inclusive table, percent of `real`
callgrind_annotate --inclusive=yes --threshold=100 $1 2>/dev/null | rustfilt | sed -E 's/\[[^]]*\]$//; s/\?\?\?://; s/ +\([^)]*\) / /' 
