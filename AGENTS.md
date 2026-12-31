# Repository instructions

## Energy State Analyzer

After each step that changes Rust code, scan the changed supported files:

```bash
npx energy-state-analyzer <changed-files> --report json
```

Parse every `files[].violations` item, including low-severity findings when the
exit code is `0`. Exit code `1` means blocking findings or an analysis failure;
inspect both stdout and stderr.

Fix valid findings without changing behavior, weakening project thresholds, or
gaming metrics. Triage each finding as valid, an intentional exception, or a
detector/configuration problem. Use a typed `esa-ignore` only for a reviewed,
reasoned exception allowed by project policy. Report any unresolved findings.

Run `just ci` after the analyzer scan to verify the complete workspace.
