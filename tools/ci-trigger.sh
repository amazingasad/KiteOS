#!/usr/bin/env bash
# Role: trigger a CI workflow with the GitHub CLI, wait for it, and download its artifacts.
# Usage: tools/ci-trigger.sh ci-kiteos|ci-kiterunner|ci-qemu [version]
set -euo pipefail
WF="${1:?workflow name, e.g. ci-kiteos}"
VER="${2:-}"
if [ -n "$VER" ]; then gh workflow run "$WF.yml" -f version="$VER"; else gh workflow run "$WF.yml"; fi
sleep 8
RUN="$(gh run list --workflow "$WF.yml" --limit 1 --json databaseId -q '.[0].databaseId')"
gh run watch "$RUN" --exit-status
mkdir -p dist && gh run download "$RUN" --dir dist
echo "Artifacts downloaded to ./dist"
