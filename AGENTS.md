# Bedussi agent notes

- Keep the Todoist project **Bedussi** current as you work: move your task to Doing at the start, file follow-ups and blockers, complete it when committed. How: `.claude/skills/todoist/SKILL.md`.
- The iOS Xcode project is generated and not in git: run `xcodegen generate` in `ios/` before any `xcodebuild`, or new Swift files are missing from the build. `ios/scripts/phone-install.sh` already does.
