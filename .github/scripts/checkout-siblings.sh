#!/usr/bin/env bash
# Clones the unpublished roundly crates this crate depends on by path (`path = "../<repo>"`),
# next to it, the same layout as ~/Code/Packages. Follows their own path dependencies too.
#
# Auth, first match wins:
#   PRIVATE_REPOS_TOKEN  a read-only fine-grained token (Contents) for the private repos
#   DEPLOY_KEY_<REPO>    a read-only deploy key per repo, from the SECRETS JSON
#                        (<REPO> = repo name upper-cased, dashes as underscores)
# A crate whose roundly dependencies are all on crates.io has no path dependencies, so this
# clones nothing and needs no secret.
set -euo pipefail

root="$1"
queue=("$root")
seen=" $root "

while ((${#queue[@]})); do
    crate="${queue[0]}"
    queue=("${queue[@]:1}")

    # Path dependencies of the crate and every workspace member manifest under it.
    while IFS= read -r dep; do
        [[ -z "$dep" || "$seen" == *" $dep "* ]] && continue
        seen+="$dep "

        if [[ ! -d "$dep" ]]; then
            echo "Cloning roundly-consulting/$dep"
            if [[ -n "${PRIVATE_REPOS_TOKEN:-}" ]]; then
                git clone --depth 1 "https://x-access-token:${PRIVATE_REPOS_TOKEN}@github.com/roundly-consulting/${dep}.git" "$dep"
            else
                secret="DEPLOY_KEY_$(echo "$dep" | tr '[:lower:]-' '[:upper:]_')"
                key="$(jq -r --arg name "$secret" '.[$name] // empty' <<<"${SECRETS:-{\}}")"
                if [[ -z "$key" ]]; then
                    echo "::error::No PRIVATE_REPOS_TOKEN and no $secret secret to clone $dep" >&2
                    exit 1
                fi
                keyfile="$(mktemp)"
                printf '%s\n' "$key" >"$keyfile"
                chmod 600 "$keyfile"
                GIT_SSH_COMMAND="ssh -i $keyfile -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new" \
                    git clone --depth 1 "git@github.com:roundly-consulting/${dep}.git" "$dep"
                rm -f "$keyfile"
            fi
        fi
        queue+=("$dep")
    done < <(find "$crate" -name Cargo.toml -not -path '*/target/*' -not -path '*/tests/fixtures/*' -print0 \
        | xargs -0 grep -hoE 'path *= *"\.\./[A-Za-z0-9_.-]+"' \
        | sed -E 's/.*"\.\.\/([^"]+)"/\1/' | sort -u)
done
