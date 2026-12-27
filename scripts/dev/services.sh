# shellcheck shell=bash
# Tells the dev scripts, which source it, where Postgres and the dev catalog's apps run.

# Whether something else already runs them, at the URLs of .env, such as the containers next to a
# Sofa workspace. By default they run in Docker, which the scripts start them in.
is_external_services() {
  [[ "${DEV_SERVICES:-}" == "external" || -n "${SOFA_WORKSPACE:-}" ]]
}
