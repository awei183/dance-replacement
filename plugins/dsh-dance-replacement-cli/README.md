# dsh-dance-replacement-cli

DeepSeek Harness plugin for the `dance-replacement` CLI.

## What it provides

- The `dance-replacement-cli` skill.
- The `dance-replacement-setup` skill for guided installation and configuration (user-invocable, not model-invocable).
- A `dance_replacement_cli` Host tool with `status`, `install`, and `init` actions.
- A session view tab named **舞蹈替换** (English: **Dance CLI**) at the top of a conversation.

The tab is registered dynamically for the on-screen session. It appears automatically when the session working directory, or one of its ancestors, contains `.dance-replacement.toml` or has this repository's `crates/cli` and `crates/rh-cli` source layout. Sessions outside those workspaces keep the tab hidden; switching sessions re-runs detection. The `dance_replacement_cli` tool remains available in every session.

The tab shows the CLI binary and `--help` smoke check, the masked API key status, resolved configuration with sources, the workspace and user config files, downloaded/output files, the database, the default person image, RunningHub apps, and the raw CLI help.

## Use the tab

Open any session and select **舞蹈替换** in the session tab row.

- **刷新** re-reads the local state.
- **安装 CLI / 更新 CLI** downloads the latest official GitHub Release. The archive must have a published `sha256:` digest and match it; the extracted executable must pass `--help` with `config`, `model`, `dance`, and `rh`. An existing binary is replaced only through the dedicated confirmation action. The installation target is always the default location; if the currently discovered CLI comes from elsewhere, the view warns that installing does not change `PATH` or environment variables.
- **初始化配置** writes non-secret defaults to `.dance-replacement.toml` in the session working directory, but never overwrites an existing file and never writes `api_key`. The button is disabled once that file exists.

The installer uses the default user location: `~/.local/bin/dance-replacement` on macOS, or `%LOCALAPPDATA%\Programs\dance-replacement\bin\dance-replacement.exe` on Windows. It does not modify `PATH`. Release platforms not published by the release workflow return a specific error instead of falling back to a source build.

## Agent tool

`dance_replacement_cli` accepts:

| Action | Effect |
|---|---|
| `status` | Read the binary, configuration, and local resources for the calling session's working directory. No writes. |
| `install` | Download, verify, and install the latest release. Set `overwrite: true` only after the user agrees to replace an existing binary. |
| `init` | Create the workspace config with defaults only when it is absent. |

`cwd` optionally overrides the session working directory for `status` and `init`.

## Slash commands

The plugin also registers commands in the composer's `/` command menu. They are available in every session, independent of the tab's workspace auto-detection.

| Command | Effect |
|---|---|
| `/dance-cli-status` | Print a concise binary, configuration, and local-resource report for the current session workspace. |
| `/dance-cli-install` | Install both DSH project skills (`dance-replacement-cli` and `dance-replacement-setup`) for the current project, then download, verify, and install the latest CLI release into the default location. |
| `/dance-cli-install --overwrite` | Same as above, and explicitly allow replacing an existing CLI at the default location. |
| `/dance-cli-init` | Initialize the non-secret workspace configuration when it is absent, then show current settings, sources, configuration-check findings, and next-step commands. |

`/dance-cli-install` resolves the project root as the nearest ancestor containing `.git` (or the session working directory when there is no `.git`) and writes `<projectRoot>/.dsh/skills/dance-replacement-cli/SKILL.md` and `<projectRoot>/.dsh/skills/dance-replacement-setup/SKILL.md`. The setup skill keeps `disable-model-invocation: true`, so it is user-invocable through `/dance-replacement-setup` but is not auto-selected by the model. Both DSH project skills mirror the plugin skills and take precedence over same-name skills in `.agents/skills`. Each file carries a `managed-by: dsh-dance-replacement-cli` marker: the command refreshes files carrying that marker, but leaves an unmanaged same-name file untouched and reports it. Project skill installation happens even when the CLI install or overwrite is refused; the command result reports both outcomes. The tab's install button and the agent tool's `install` action only manage the CLI binary.

`/dance-cli-init` never displays a full API key. It reports whether the key is set and where it comes from, reminds the user to enter it in a local interactive terminal, lists `dance-replacement config set` examples for the non-secret settings, and points to `/dance-replacement-setup` for item-by-item guidance. The result invites the user to reply with the item and new value they want changed. The top-tab initialize button and the agent tool's `init` action still perform the file initialization without this guide.

## Security and scope

- The API key is never read from or written to the plugin. The tab displays only the masked value returned by `dance-replacement config show --json`; configure the key from an interactive terminal.
- The plugin never uploads media, runs a billable RunningHub app, or submits a task. Use the CLI skill and explicit user confirmation for those operations.
- The HTTP route used by the tab is authenticated by the Harness web server and accepts only the local owner peer.
- `init` only writes the four default non-secret keys: `download_dir`, `output_dir`, `database_path`, and `person_image`.
- `status` avoids opening the RunningHub registry database when it is absent, so viewing the tab does not create it.

## Development checks

The plugin has no third-party runtime dependencies. Host modules are plain Node ESM. Verify syntax and the shared CLI logic with:

```bash
node --check plugins/dsh-dance-replacement-cli/index.js
node --check plugins/dsh-dance-replacement-cli/cli.js
node --check plugins/dsh-dance-replacement-cli/client.js
node --test plugins/dsh-dance-replacement-cli/test/*.test.mjs
```

After changing a locally linked installation, recompose the profile by enabling the existing plugin row in **Plugins**, or by using the plugin manager's `set_plugin` action with `enabled: true`. Client changes reach open pages through Client HMR.
