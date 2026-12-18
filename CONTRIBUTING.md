# Contributing to Typhon Linux

Thanks for helping build Typhon Linux. This is an early-stage community project for a desktop Linux operating system with a Rust-based system core.

## Project status

Typhon Linux is under active development. This repository also contains release and OTA metadata, USB installation tools, the support bot and product media. The architecture, build workflow, and system components may evolve.

## How to contribute

- Browse [open issues](https://github.com/Love-or-tire/Typhon-Linux/issues) or open one to discuss a feature or architecture proposal.
- For a large change, describe the problem and the proposed approach in an issue before opening a pull request.
- Keep pull requests focused, and explain what changed, how to verify it, and any hardware or boot assumptions.
- Add tests and update documentation when the change touches `scripts/`, `bot/` or `survey/`.
- Do not include passwords, private signing keys, tokens or other secrets in commits. If you paste one by accident, revoke it — removing the line is not enough.

## Local checks before a pull request

```bash
# PowerShell script parses
pwsh -NoProfile -Command "[System.Management.Automation.Language.Parser]::ParseFile('scripts/typhon-flash-usb.ps1',[ref]\$null,[ref]\$e); if(\$e){exit 1}"

# Bash script parses
bash -n scripts/typhon-flash-usb.sh

# Bot answers still resolve
node --check bot/run.cjs && node --check bot/kb.cjs

# The workflow YAML still parses (needs actionlint)
actionlint .github/workflows/*.yml
```

## Areas of interest

Improving Rust system components, the command-line tools, packaging, recovery, OTA updates, USB installation, the support bot's knowledge base, and developer documentation.

## Code, brand and credit

Original source code is licensed under the [MIT License](LICENSE), Copyright (c) 2026 Love-or-tire. The Typhon product name, logo, artwork and official boot animation are reserved separately under [BRANDING.md](BRANDING.md). Third-party components retain their own licenses and are indexed in [THIRD-PARTY.md](THIRD-PARTY.md).

By submitting a pull request you agree that your contribution is licensed under the MIT License and that your name may be listed in [CREDITS.md](CREDITS.md).
