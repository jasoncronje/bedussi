# Install with an AI coding agent

Let an AI coding agent on your Mac (Claude Code, Codex or similar) root and install Bedussi with you. It runs every command and tells you what to do with your hands, one step at a time.

Open the agent in an empty folder and paste this:

```text
Install Bedussi on my Eight Sleep Pod hub. Clone
https://github.com/jasoncronje/bedussi if it isn't here yet, then follow
docs/agent-runbook.md exactly. I do the physical steps; you run everything
else and tell me what to do one step at a time.
```

> [!CAUTION]
> The agent can't see the board. Measure **3.3 V** on the serial adapter yourself and never wire its VCC pin: either mistake can kill the hub for good.

You still need the parts in [Root the hub, What you need](runbooks/root-pod4.md#what-you-need), and Xcode with an Apple ID for the iPhone app. The agent follows the [agent runbook](agent-runbook.md).
