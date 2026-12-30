#!/bin/sh
# Only for a disposable Docker host. Never attach to an existing project or volume.
set -eu
cd "$(dirname "$0")/.."
project="axxt-test-$(date +%s)-$$"
compose() { docker compose -p "$project" "$@"; }
test -z "$(compose ps -aq)"
if docker volume inspect "${project}_user-data" >/dev/null 2>&1; then exit 1; fi
trap 'compose down -v' EXIT
health() {
  id=$(compose ps -q axxt)
  test -n "$id"
  tries=0
  until [ "$(docker inspect -f '{{.State.Health.Status}}' "$id")" = healthy ]; do
    tries=$((tries+1))
    if [ "$tries" -gt 60 ]; then compose ps; exit 1; fi
    sleep 1
  done
  compose exec -T axxt axxt health
  curl -fsS http://127.0.0.1:6176/health | grep -q '"ok":true'
  test "$(docker inspect -f '{{.HostConfig.ReadonlyRootfs}}' "$id")" = true
  test "$(compose exec -T axxt id -u)" = 10001
}
check_volume() {
  test "$(compose exec -T axxt axxt access-key)" = "$key"
  test "$(compose exec -T axxt cat /data/downloads/probe)" = "$project"
}
compose config -q
compose build --no-cache
compose up --build -d
health
key=$(compose exec -T axxt axxt access-key)
test "${#key}" -ge 32
printf '%s' "$project" | compose exec -T axxt sh -c 'cat > /data/downloads/probe'
compose restart axxt
health
check_volume
compose down
compose up -d
health
check_volume
echo "Compose health, restart and volume reattachment passed."
