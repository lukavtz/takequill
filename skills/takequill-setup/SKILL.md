---
name: takequill-setup
description: Install or diagnose the TakeQuill desktop capture and rendering CLI.
---

# Set up TakeQuill

1. Use a platform package linked by the project documentation, or build the pinned source version using the documented steps.
2. Keep the extracted directory intact; it may contain required media tools and license notices.
3. Run `takequill doctor --json` and explain the reported version, required external tools, and available capabilities.
4. Do not claim desktop capture is available until the CLI explicitly reports it and the user has completed a real capture test on this host.

Do not claim that a host works until a real desktop capture has been exercised on that operating system and session type.
