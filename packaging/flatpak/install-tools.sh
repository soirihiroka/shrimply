#!/usr/bin/env bash
set -euo pipefail

# Ignore the runner's unrelated Chrome repository when refreshing apt.
for source in /etc/apt/sources.list.d/*; do
  if grep -q 'dl.google.com/linux/chrome' "$source"; then
    sudo mv "$source" "$source.disabled"
  fi
done
sudo apt-get update
install=(sudo apt-get install --yes --no-install-recommends flatpak "$@")
"${install[@]}" || "${install[@]}"
sudo apt-get clean
