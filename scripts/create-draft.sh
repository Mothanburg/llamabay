#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  verify|create) exec python3 "$(dirname "$0")/release.py" "$1" ;;
  *) echo "Usage: $0 verify | create" >&2; exit 2 ;;
esac
