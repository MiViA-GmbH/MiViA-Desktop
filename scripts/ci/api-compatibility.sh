#!/usr/bin/env bash
set -euo pipefail
export MSYS_NO_PATHCONV=1
not_used_by_desktop='^/api/(access-keys|customizations|folders|masks|panorama|v2/images|v2/panoramas)(/|$)'
oasdiff breaking crates/adapters/api/openapi.snapshot.json "${1:-https://app.mivia.ai/docs/json}" \
	--unmatch-path "$not_used_by_desktop" \
	--severity-levels scripts/ci/api-severity.txt \
	--fail-on ERR
