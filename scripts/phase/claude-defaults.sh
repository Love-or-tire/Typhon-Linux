#!/usr/bin/env bash
# Writes the owner's Claude defaults into ~/.claude (model haiku, effort low, escalation rules).
# Keeps every existing key; saves the original files next to them first (*.typhon-bak-<time>).
set -euo pipefail
d="${CLAUDE_DIR:-$HOME/.claude}"; mkdir -p "$d"; ts=$(date +%Y%m%d-%H%M%S)
s="$d/settings.json"; [ -f "$s" ] && cp -p "$s" "$s.typhon-bak-$ts" || echo '{}' > "$s"
jq '. + {"model":"haiku","effortLevel":"low"}' "$s" > "$s.tmp" && mv "$s.tmp" "$s"
m="$d/CLAUDE.md"; [ -f "$m" ] && cp -p "$m" "$m.typhon-bak-$ts"
marker='<!-- typhon-model-policy -->'
if ! grep -qF "$marker" "$m" 2>/dev/null; then cat >> "$m" <<'EOT'

<!-- typhon-model-policy -->
## Model policy (token-saving)
- Default: Haiku, lowest effort. Split independent work across parallel subagents.
- Assess complexity first, then escalate: scan/read logs/search -> Haiku; features, medium bugs,
  multi-file refactors -> Sonnet; deep architecture, security/PAM, hard bugs, immutable A/B, Rust design -> Opus (high).
- Never above Opus high. Do not read files you do not need; do not use a big model for a small task.
EOT
fi
echo "ok: $s and $m updated (backups: *.typhon-bak-$ts)"
