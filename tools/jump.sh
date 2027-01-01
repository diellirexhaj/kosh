#!/bin/bash
# jump.sh <weekday 0=Mon> <hour>: moves the simulated clock to the next such moment.
now=$(( $(date +%s) - 4*86400 + 3600 )); week=$(( now / 604800 * 604800 )); t=$(( week + $1*86400 + $2*3600 )); [ $t -le $now ] && t=$(( t + 604800 ))
curl -s -X POST localhost:4690/api/clock -H 'content-type: application/json' -d "{\"t\":$t}" -w "%{http_code} %{time_total}s\n"
