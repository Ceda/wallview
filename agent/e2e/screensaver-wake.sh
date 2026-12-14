#!/bin/sh
set -eu

SCREENSAVER_PHASES="wake restarted restarted-dark restarted-unreadable" exec sh "$(dirname "$0")/screensaver.sh" "$@"
