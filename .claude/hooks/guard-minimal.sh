#!/bin/bash
input=$(cat)
path=$(jq -r '.tool_input.file_path // empty' <<<"$input")
case "$path" in
  */tests/*|*/benches/*) echo "Blocked: no test/bench files in this repo." >&2; exit 2 ;;
  *.rs) ;;
  *) exit 0 ;;
esac
new=$(jq -r '[.tool_input.content, .tool_input.new_string, .tool_input.edits[]?.new_string] | map(select(.)) | join("\n")' <<<"$input")
hits=$(grep -E '#\[test\]|#\[cfg\(test\)\]|^\s*mod tests\b|^\s*///|^\s*//!' <<<"$new")
[ -f "$path" ] && [ -n "$hits" ] && hits=$(grep -vxFf "$path" <<<"$hits")
[ -z "$hits" ] && exit 0
echo "Blocked: no tests or doc comments (///, //!) in this repo. Remove:" >&2
head -5 <<<"$hits" >&2
exit 2
