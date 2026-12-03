#!/bin/bash
cmd=$(jq -r '.tool_input.command // empty')
c=$(sed -E 's#[0-9]?>&[0-9]##g; s#[0-9&]?>>?[[:space:]]*/dev/null##g' <<<"$cmd")
sep='(^|[;&|(][[:space:]]*)'
msgs=()
check() { grep -qE "$1" <<<"$c" && msgs+=("$2"); }
check "${sep}cd[[:space:]]" "no cd: cwd is already the repo root, use relative paths"
check '\$\(|`' "no command substitution: run commands separately"
check "${sep}(for|while|until|case)[[:space:]]" "no loops: one grep/find over all paths, or separate calls"
check '<<' "no heredocs/here-strings: use Write/Edit"
check "${sep}(python3?|perl|ruby|node)([[:space:]]|$)" "no scripts: use Read/Edit/Write"
check "${sep}sed([[:space:]][^|;&]*)?[[:space:]]-[a-zA-Z]*i" "no sed -i: use Edit"
check '(^|[^-=<>])>>?[[:space:]]*[A-Za-z0-9_./~$-]+[[:space:]]*($|[;&|)])' "no file redirects: use Write, or just read output"
[ ${#msgs[@]} -eq 0 ] && exit 0
printf 'Blocked (keeps runs prompt-free). Fix and retry:\n' >&2
printf -- '- %s\n' "${msgs[@]}" >&2
exit 2
