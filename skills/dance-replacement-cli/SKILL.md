---
name: dance-replacement-cli
description: Use the dance-replacement CLI for Douyin downloads, end-to-end dance replacement, RunningHub models and apps, task recovery, and local app registry management.
metadata:
  short-description: Operate dance-replacement and rh commands
---

# dance-replacement CLI

Use this skill when a task requires operating the repository's CLI, including downloading Douyin videos, replacing a video's person, running RunningHub models or AI apps, inspecting asynchronous tasks, or managing the local RunningHub application registry.

## Operating Rules

- Run `cargo run -- <command>` from the repository root during development. Use `dance-replacement <command>` after installation.
- Read the relevant `--help` output before using an unfamiliar command. The CLI has a hand-written top-level parser and a Clap-based `rh` subcommand, so their help formats differ.
- RunningHub model generation, AI app execution, and dance replacement may cost money. Confirm the intended application, inputs, output path, and whether a new submission is desired before sending a billable request.
- Preserve a returned task ID. If polling or downloading fails after submission, use `fetch` or `rh task fetch` instead of submitting the same work again.
- Use `--json` for scripts and machine-readable output. Successful JSON is written to stdout; structured errors are written to stderr with a nonzero exit code. Do not parse human-readable status text when JSON is available.
- Never expose a full API key in logs, documentation, or command output. Prefer environment/configuration over putting secrets in shell history.

## Top-Level CLI

The binary is `dance-replacement`. Its direct commands are:

| Command | Usage | Purpose |
| --- | --- | --- |
| `douyin` | `dance-replacement douyin <SHARE_URL> [OUTPUT.mp4]` | Download a public Douyin video. Without an output path, save `video.mp4` and `meta.json` under `downloads/douyin/<UUID>/`. |
| `download list` | `dance-replacement download list [--json]` | List managed downloaded videos, their directory IDs, Douyin IDs, sizes, and paths. |
| `download show` | `dance-replacement download show <VIDEO_ID> [--json]` | Show a downloaded video and its full saved metadata. The selector accepts the directory UUID or Douyin work ID. |
| `dance` | `dance-replacement dance <SHARE_URL> <PERSON_IMAGE> [APP_ID] [OUTPUT.mp4]` | Download the Douyin source, choose an active registered app if needed, submit the dance replacement, and download the MP4 result. The default result is `result.mp4` beside the downloaded source. |
| `replace` | `dance-replacement replace <APP_ID> <VIDEO> <PERSON_IMAGE> <OUTPUT.mp4>` | Submit a registered RunningHub app and wait for its video result. `APP_ID` may be a registry UUID or numeric remote ID. |
| `fetch` | `dance-replacement fetch <TASK_ID> <OUTPUT.mp4>` | Resume downloading an existing top-level task without submitting it again. |
| `config` | `dance-replacement config <set|show|get|doctor>` | Manage shared project and home configuration. |
| `model` | `dance-replacement model <set|show|get>` | Manage the default person reference image. |
| `rh` | `dance-replacement rh <SUBCOMMAND> [OPTIONS]` | Enter the full RunningHub CLI described below. |

Top-level `replace`, `fetch`, and `dance` require `RUNNINGHUB_API_KEY`; they do not read the key saved by `rh auth set-key`. The optional `RUNNINGHUB_OUTPUT_NODE` selects a specific video output when a task has multiple video outputs.

- `DANCE_REPLACEMENT_DOWNLOAD_DIR`: managed Douyin download directory, default `downloads/douyin`.
- `DANCE_REPLACEMENT_OUTPUT_NODE`: optional video output node ID.
- `DANCE_REPLACEMENT_PERSON_IMAGE`: default person reference image path.

### End-to-end dance replacement

Use `dance` when the source is a Douyin share link and the desired workflow is already imported into the local registry:

```bash
dance-replacement dance 'https://v.douyin.com/SHARE_CODE/' person.png
dance-replacement dance 'https://v.douyin.com/SHARE_CODE/' person.png APP_ID result.mp4
```

With no `APP_ID`, the command lists active registered apps and asks for a number. With multiple apps in a non-interactive shell, pass `APP_ID` explicitly. Import an app first with `rh registry import` if the list is empty.

When the person image is omitted, `dance` uses the packaged default model image or the configured `person_image`.

### Download records

```bash
dance-replacement download list
dance-replacement download list --json
dance-replacement download show <DIRECTORY_UUID_OR_DOUYIN_ID>
```

Automatic Douyin downloads store `video.mp4` and `meta.json` in the managed download directory. `download list` scans those records and `download show` prints the complete saved metadata. Set `DANCE_REPLACEMENT_DOWNLOAD_DIR` when the managed directory is elsewhere.

## Shared Configuration

Configuration lookup uses the current directory `.dance-replacement.toml` first, then the home configuration at `dance-replacement/config.toml`. Explicit CLI values and environment variables take precedence over both files. API Key is the only required value.

```bash
dance-replacement config set api_key <KEY>
dance-replacement config set output_dir ./rh-output
dance-replacement config set download_dir ./downloads/douyin
dance-replacement config show
dance-replacement config get database_path
dance-replacement config doctor
```

`config set` writes the workdir file. Add `--global` to write the home file. Supported keys are `api_key`, `output_dir`, `database_path`, `download_dir`, `output_node`, and `person_image`. `config get api_key` is redacted unless `--raw` is supplied.

## Default Person Image

The CLI packages a default person reference image. Manage it with:

```bash
dance-replacement model show
dance-replacement model set ./person.png
dance-replacement model get ./model.jpeg
```

`model set` stores the selected path in the workdir configuration. `model get` prints the resolved image path without an output argument and copies it to the requested output path when one is provided.

## `rh` Global Options and Configuration

The full form is `dance-replacement rh [OPTIONS] <COMMAND>`. These options can appear before or after a subcommand:

| Option | Meaning |
| --- | --- |
| `--api-key <KEY>` | Use a key for this invocation. |
| `--output-dir <PATH>` | Override the default result directory. |
| `--database <PATH>` | Use a specific SQLite registry file. |
| `--json` | Emit machine-readable JSON. |
| `-v`, `--verbose` | Write HTTP and polling details to stderr. |
| `-V`, `--version` | Print the CLI version. |

Configuration precedence:

- API key: `--api-key` > `RUNNINGHUB_API_KEY` > `${XDG_CONFIG_HOME:-~/.config}/rh/config.toml` (`api_key`) > legacy OpenClaw RunningHub config.
- Output directory: `--output-dir` > `RH_OUTPUT_DIR` > `config.toml` (`output_dir`) > `./rh-output`.
- Registry database: `--database` > `RH_DATABASE_PATH` > `./.rh/rh.sqlite3` in the current directory.

Use `rh auth show` to inspect the key source and a redacted prefix. The registry stores apps, parameters, and execution history, but never stores the API key.

## RunningHub Commands

### Account and configuration

```bash
dance-replacement rh check
dance-replacement rh auth set-key <KEY>
dance-replacement rh auth show
dance-replacement rh auth set-output-dir <DIRECTORY>
```

`check` validates the resolved key and reports account/balance status. `auth set-key` writes the key to the user config; use an environment variable or `--api-key` when avoiding secrets in shell history.

### Standard models

```bash
dance-replacement rh model list [--type image|video|audio] [--task image-to-video]
dance-replacement rh model info <ENDPOINT>
dance-replacement rh model run --endpoint <ENDPOINT> [INPUT_OPTIONS]
dance-replacement rh model run --task <TASK> [INPUT_OPTIONS]
```

`model run` requires either `--endpoint` or `--task`. Its input options are:

- `-p, --prompt <TEXT>`: prompt.
- `--video <PATH_OR_URL>` and `--audio <PATH_OR_URL>`: media inputs.
- `-i, --image <PATH_OR_URL>`: image input; repeat for multiple images.
- `--param <KEY=VALUE>`: extra parameter; repeatable, later values win.
- `-o, --output <FILE_OR_DIRECTORY>`: result destination.

When `--task` is used, the bundled catalog chooses the highest-ranked matching endpoint. Use `model info` first when exact parameter names or output type matter.

### Image and video shortcuts

```bash
dance-replacement rh image --prompt <TEXT> [--model <NUMBER_OR_NAME>] [-i IMAGE] [--param KEY=VALUE] [-o OUTPUT]
dance-replacement rh video --prompt <TEXT> [--model <NUMBER_OR_NAME>] [--duration SECONDS] [-i IMAGE] [--param KEY=VALUE] [-o OUTPUT]
```

Both shortcuts accept repeated `--image`, repeated `--param`, `--output`, and the global options. The video shortcut also accepts `--duration`. When `--model` is omitted in an interactive terminal, the CLI displays a menu; in scripts, pass a model number, name, or alias explicitly.

### AI applications

```bash
dance-replacement rh app list [--sort RECOMMEND|HOTTEST|NEWEST] [--size N] [--page N] [--days N]
dance-replacement rh app info <WEBAPP_ID_OR_URL>
dance-replacement rh app run <WEBAPP> [APP_OPTIONS]
```

`app run` accepts a registered app name/UUID, numeric RunningHub ID, or app URL. Its application options are:

- `--node nodeId:fieldName=value`: set a node directly; repeatable.
- `--file nodeId:fieldName=/path`: upload a local file and set a node; repeatable.
- `--video <PATH>`: map a local video to an imported video node.
- `--image <PATH>`: map a local image to an imported image node; repeatable.
- `--param NAME=VALUE`: override a registered parameter; repeatable.
- `--json-params '<JSON_OBJECT>'`: provide parameter overrides as JSON (`--params-json` is an alias).
- `--instance-type default|plus`: select the RunningHub instance type.
- `-o, --output <FILE_OR_DIRECTORY>`: wait for and download the result.
- `--async`: submit only and return a task ID.
- `--max-concurrency <N>`: override the registered app limit for this run; minimum `1`.

For an imported app, parameter validation and local file checks happen before submission. Prefer `--video` and `--image` after inspecting `rh registry show <APP>` so media is mapped to the intended nodes. Use `--async` for long jobs, then monitor and fetch with `rh task status` and `rh task fetch`.

### Tasks

```bash
dance-replacement rh task status <TASK_ID>
dance-replacement rh task fetch <TASK_ID> [-o <FILE_OR_DIRECTORY>] [--kind image|video|audio]
```

`task status` makes one remote status query and synchronizes a registered execution. `task fetch` waits for completion and downloads the result. For a registered app, it restores the app-specific output layout from the local registry; for a standard model, use `--kind` when the output extension cannot be inferred.

### Local application registry

All registry selectors accept a local UUID, local name, or numeric RunningHub remote ID unless noted otherwise.

```bash
dance-replacement rh registry path
dance-replacement rh registry import <RUNNINGHUB_URL> [--name NAME] [--description TEXT]
dance-replacement rh registry list
dance-replacement rh registry show <APP>
dance-replacement rh registry params <APP>
dance-replacement rh registry history <APP>
dance-replacement rh registry refresh <APP>
dance-replacement rh registry delete <APP>
dance-replacement rh registry restore <APP>
dance-replacement rh registry set-concurrency <APP> --max-concurrency N
```

Use `registry import` before `app run` when you need friendly parameter names, local defaults, execution history, or the `dance` app-selection menu. Re-importing updates remote metadata while preserving the local app identity. `delete` is a soft delete; it preserves parameters and history, and `restore` re-enables the app.

Configure imported parameters with:

```bash
dance-replacement rh registry set-default <APP> --param NAME=VALUE [--param NAME=VALUE ...]
dance-replacement rh registry set-param <APP> <NAME> [--required true|false] [--choice VALUE ...]
dance-replacement rh registry set-param <APP> <NAME> --clear-choices
```

`set-default` uses `NAME=null` to clear a saved default. `set-param` controls whether a parameter is required and, for select parameters, which values are allowed. `set-concurrency` requires a positive integer and protects against duplicate billable submissions by limiting active executions.

## Common Workflows

### Import and run an app

```bash
APP_ID=2079168949203304450
dance-replacement rh registry import "https://www.runninghub.cn/ai-detail/$APP_ID" --name dance-replace
dance-replacement rh registry show dance-replace
dance-replacement rh app run dance-replace --video dance.mp4 --image person.png -o result.mp4
```

### Submit asynchronously and recover safely

```bash
dance-replacement rh app run dance-replace --video dance.mp4 --image person.png --async
dance-replacement rh task status <TASK_ID>
dance-replacement rh task fetch <TASK_ID> -o result.mp4
```

Do not rerun the submission merely because polling timed out. A timeout does not cancel the remote task; keep the task ID and fetch it later.

### Script with JSON

```bash
result=$(dance-replacement rh --json image --model 1 --prompt "a dancer in neon light")
printf '%s\n' "$result" | jq -r '.files[]'
```

## Failure Handling

On failure, `rh` exits nonzero and writes an object containing `error`, `message`, and `detail` to stderr. Common codes include `NO_API_KEY`, `AUTH_FAILED`, `INSUFFICIENT_BALANCE`, `ENDPOINT_NOT_FOUND`, `INVALID_PARAM`, `INVALID_NODE_ARG`, `TASK_FAILED`, `TASK_TIMEOUT`, `UPLOAD_FAILED`, and `DOWNLOAD_FAILED`.

When diagnosing a failure:

1. Check `rh auth show` and `rh check` for credentials and account state.
2. Check `rh registry show <APP>` or `rh model info <ENDPOINT>` for parameter and node mappings.
3. Check the output directory and input files before retrying.
4. If a task ID exists, use task status/fetch instead of submitting a duplicate task.
