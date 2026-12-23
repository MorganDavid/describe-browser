#!/bin/sh
# Opens a browser with a new, empty setup folder, to try how well an agent can
# change it. Logs appear here; Ctrl-C quits.
# Usage: ./new-config.sh <name>
set -eu
cd "$(dirname "$0")"

# Not in this repository: an agent started in there would also read our AGENTS.md
# and source, which someone who only uses the browser doesn't have.
trial_configs_folder="$HOME/.config/change-browse-trial-configs"

name=${1-}
case "$name" in
    "" | -* | *[!A-Za-z0-9_-]*) name_is_valid=false ;;
    *) name_is_valid=true ;;
esac
if [ "$#" -ne 1 ] || [ "$name_is_valid" = false ]; then
    echo "usage: ./new-config.sh <name>    (letters, digits, - and _)" >&2
    exit 2
fi

trial_config_folder="$trial_configs_folder/$name"
if [ -e "$trial_config_folder" ]; then
    echo "there is already a config at $trial_config_folder" >&2
    echo "to open it again: ./run.sh --config \"$trial_config_folder\"" >&2
    exit 1
fi

# First, so that a failed build doesn't use up the name.
cargo build --locked

mkdir -p "$trial_configs_folder"
mkdir "$trial_config_folder"
# A copy, so that the folder keeps the guide that its agent was given.
mkdir -p "$trial_config_folder/.claude/skills"
cp -R .claude/skills/change-mod-writing "$trial_config_folder/.claude/skills/"

cat <<MESSAGE

New config: $trial_config_folder

When the window is open, start an agent in another terminal:
    cd "$trial_config_folder" && claude

To open this browser again later:
    "$PWD/run.sh" --config "$trial_config_folder"

MESSAGE

exec ./run.sh --config "$trial_config_folder"
