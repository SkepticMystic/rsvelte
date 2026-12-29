#!/bin/bash
n=$1; shift
for ((i=0;i<n;i++)); do "$@" >/dev/null 2>&1; done
exit 0
