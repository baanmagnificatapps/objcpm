# Use a private test transport for repositories under github.com/example/.
export OBJCPM_CACHE="$tmp/cache" FIXTURES="$tmp" REAL_GIT="$(command -v git)"
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.org GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.org
mkdir "$tmp/bin"
cat >"$tmp/bin/git" <<'GIT'
#!/usr/bin/env bash
export GIT_ALLOW_PROTOCOL=file
exec "$REAL_GIT" -c "url.file://$FIXTURES/.insteadOf=https://github.com/example/" "$@"
GIT
chmod +x "$tmp/bin/git"
export PATH="$tmp/bin:$PATH"
