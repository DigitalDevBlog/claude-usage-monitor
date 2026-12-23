# claude-usage-monitor

A small Rust TUI that watches your Claude Code usage and refreshes every 1, 5, or 10 minutes.

It combines two sources:

1. **Local-derived stats** — parses `~/.claude/projects/**/*.jsonl` (the session logs Claude Code writes) to compute API-equivalent cost, token breakdowns, rolling 5-hour and 7-day windows, and a Sonnet-only slice.
2. **Live subscription quota** — calls `GET /api/oauth/usage` (the same undocumented endpoint Claude Code's `/usage` slash command uses) to show real percentage utilization and reset times for your Claude.ai Pro/Max plan. Credentials are read from the macOS Keychain (`Claude Code-credentials`) or `~/.claude/.credentials.json`.

## Build & run

```sh
cargo build --release
./target/release/claude-usage-monitor
```

## Tabs

- **Overview** — all-time / today / last-hour aggregates, plus top models and projects
- **Costs** — API-equivalent cost per model for today / rolling 7 days / month-to-date / all time, plus a per-day (last 14 UTC days) per-model matrix
- **Limits** — live plan quota at the top, then API-equivalent subscription value (month-to-date), then local-derived rolling windows (5h / current session / weekly), with a per-model cost table across 5h, session, today, 7 days and month
- **Config** — set your subscription plan (Pro / Max 5× / Max 20× / Team / Custom) and optional dollar limits for the rolling windows. Stored in `~/.config/claude-usage-monitor/config.json`. Env-var seeds (`CLAUDE_PLAN`, `CLAUDE_PLAN_COST_USD`, `CLAUDE_5H_LIMIT_USD`, `CLAUDE_WEEK_LIMIT_USD`) are honored on first run.

## Keys

| Key       | Action                                                |
|-----------|-------------------------------------------------------|
| `Tab` / `t` | switch tab                                          |
| `1` / `5` / `0` | refresh interval: 1 / 5 / 10 minutes            |
| `r`       | refresh now                                           |
| `q` / `Esc` | quit                                                |

In the Config tab: `↑/↓` or `j/k` move, `Enter`/`Space` cycles plan or starts a numeric edit, `x`/`Del` clears, `Enter` saves edits, `Esc` cancels.

## Pricing

`src/pricing.rs` holds the per-model price table (source: the official Anthropic pricing page) and models what the session logs expose: the 5m vs 1h cache-write split, per-model cache-read multipliers, fast mode (`speed`), US-only inference (`inference_geo`, 1.1x), web-search requests ($10/1k) and Haiku 5.5's >100K-prompt tier. Models without a known price count as $0 and are flagged in the Costs tab title; add them to `lookup()` when a new model ships.

## Caveats

- "Cost" is **API-equivalent** (pay-as-you-go pricing applied to your token counts). It is **not** what your Claude.ai subscription is billing you. The Subscription Value gauge expresses the ratio of API-equivalent spend to your plan's monthly cost.
- The live-quota endpoint is undocumented; Anthropic may change or remove it without notice. The local-derived panels work without it.
- OAuth token refresh is not implemented. If the cached token expires, run `claude` once to refresh credentials.

## Status

Personal tool. No tests, no stability guarantees.
