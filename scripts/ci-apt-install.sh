#!/usr/bin/env bash
# Install apt packages on a CI runner, and survive a repository that hiccups.
#
# Usage: bash scripts/ci-apt-install.sh <package>...
#
# `apt-get update` fails with exit code 100 when any one repository answers an
# error, even one the build never needs: the runner image ships with
# packages.microsoft.com configured, and it has answered 403 "no longer
# signed" on healthy commits. Each attempt is update + install; apt retries a
# failed download itself and gives up on a stalled one after 30 seconds. After
# three failed attempts the packages are installed from the lists the runner
# image already holds, which is enough when only a third-party repository
# failed to update.
set -u

opts=(-o Acquire::Retries=3 -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30)

for attempt in 1 2 3; do
  if sudo apt-get "${opts[@]}" update && sudo apt-get "${opts[@]}" install -y "$@"; then
    exit 0
  fi
  echo "apt attempt $attempt of 3 failed"
  if [ "$attempt" -lt 3 ]; then
    sleep $((attempt * 15))
  fi
done

echo "apt update did not complete: installing from the runner image's lists"
sudo apt-get "${opts[@]}" install -y "$@"
