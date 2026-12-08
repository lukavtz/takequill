# Capture workflow coverage

TakeQuill is being developed as original software for local capture, editing,
validation, and rendering. The planned first CLI increment covers project
inspection, validation, preview, and rendering. A skill cannot provide a
missing CLI or host integration.

| Workflow | TakeQuill path | Current status |
| --- | --- | --- |
| Record a desktop demo | Planned CLI command | Not available in the initial CLI increment; desktop backend verification is pending |
| Capture a screenshot | Planned CLI command | Not available in the initial CLI increment |
| Plan a demo | `plan-demo` skill | Agent-authored shot list; no capture action |
| Edit and render a recording | `edit-demo-video` skill and CLI | CLI foundation planned; workflows become usable after CLI acceptance |
| Validate a recording | `verify-demo` skill and CLI | CLI foundation planned; workflows become usable after CLI acceptance |
| Check an automatic capture preference | Roadmap only | No TakeQuill preference store |
| Offer a demo after a PR | Roadmap only | No PR watcher or automatic prompt |
| Publish a demo on a PR/MR | Roadmap only | No built-in upload; future publication requires user confirmation |
| Set up the tool | `takequill-setup` skill | Documentation workflow; platform packaging and verification pending |

Do not distribute future PR and preference workflows as discoverable skills
until the required integrations exist. Do not imply that TakeQuill monitors
PRs, reads Capture settings, or publishes videos automatically. Keep commands
in skills synchronized with the shipped CLI.
