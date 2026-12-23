#!/usr/bin/env bash
# Log the tool name from the hook payload for later inspection.
payload="$(cat)"
tool="$(printf '%s' "$payload" | jq -r '.tool_name // "unknown"')"
printf '%s %s\n' "$(date -u +%FT%TZ)" "$tool" >>"$HOME/.claude/hook-tools.log"
exit 0
