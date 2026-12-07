set -euo pipefail
make project-server-check project-server
directory="$(mktemp -d)"
export SHRIMPLY_PROJECT_SERVER_NAME=project-server-smoke
export SHRIMPLY_PROJECT_SERVER_USERNAME=editor SHRIMPLY_PROJECT_SERVER_PASSWORD=fixture
export SHRIMPLY_SMOKE_ENDPOINT=http://127.0.0.1:27486
"${CARGO_TARGET_DIR:-target}/debug/shrimply-project-server" 127.0.0.1:27486 "$directory/projects.sqlite" &
server=$!
trap 'kill "$server"; wait "$server" || true; rm -rf "$directory"' EXIT
curl --fail --silent --retry 10 --retry-connrefused "$SHRIMPLY_SMOKE_ENDPOINT/v1"
make project-server-smoke ARGS="-- --ignored"
