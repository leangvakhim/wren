#!/usr/bin/env bash
# One-time setup of Wren's feedback inbox (see website/deploy.md, Part 9).
# Run it on the server after setup-server.sh, with website/deploy and
# website/feedback copied over:
#
#   sudo bash website/deploy/setup-feedback.sh wren.leangvakhim.com leangvakhim/wren-feedback
#
# It:
#   1. asks for the GitHub token (input hidden) and checks that the repo is PRIVATE;
#   2. installs the receiver in /opt/wren-feedback/app (systemd service
#      'wren-feedback' on 127.0.0.1:8790, a locked-down throw-away user);
#   3. adds /api/feedback to the website's Nginx site;
#   4. makes an SSH key for GitHub Actions that can ONLY upload new versions of
#      the receiver into /opt/wren-feedback/app (the service restarts by itself);
#   5. with --send-test: sends one test message and waits for its GitHub issue.
#
# Safe to run again. It keeps the token and the key unless you add --new-token /
# --new-key.
#
# --cloudflare-proxy  the Cloudflare record is orange: rate-limit by Cloudflare's
#                     visitor address instead of the connecting address
set -euo pipefail

DEPLOY_USER=wren-fb-deploy
APP=/opt/wren-feedback/app
ENV_DIR=/etc/wren-feedback
ENV_FILE=$ENV_DIR/env
SNIPPET=/etc/nginx/snippets/wren-feedback.conf
SITE=/etc/nginx/sites-available/wren-site
PORT=8790
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CODE="$SRC/../feedback/wren_feedback.py"
NEW_KEY=0
NEW_TOKEN=0
PROXIED=0
SEND_TEST=0
TEST_FAILED=0
POS=()

say()  { printf '\n\033[1;33m==> %s\033[0m\n' "$*"; }
ok()   { printf '\033[1;32m    ✓ %s\033[0m\n' "$*"; }
die()  { printf '\n\033[1;31mERROR: %s\033[0m\n' "$*" >&2; exit 1; }

for a in "$@"; do
  case "$a" in
    --new-key) NEW_KEY=1 ;;
    --new-token) NEW_TOKEN=1 ;;
    --cloudflare-proxy) PROXIED=1 ;;
    --send-test) SEND_TEST=1 ;;
    -h|--help) sed -n '2,24p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) die "Unknown option: $a" ;;
    *) POS+=("$a") ;;
  esac
done

USAGE="sudo bash website/deploy/setup-feedback.sh wren.leangvakhim.com leangvakhim/wren-feedback"
[ "$(id -u)" -eq 0 ] || die "Run with sudo:  $USAGE"
[ ${#POS[@]} -eq 2 ] || die "Give the domain and the feedback repo:  $USAGE"
DOMAIN="${POS[0]}"
REPO="${POS[1]}"
[[ "$DOMAIN" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || die "This doesn't look like a domain: $DOMAIN"
[[ "$REPO" =~ ^[A-Za-z0-9-]+/[A-Za-z0-9._-]+$ ]] || die "This doesn't look like owner/repo: $REPO"
[ -f "$CODE" ] || die "Missing $CODE. Copy website/feedback to the server too (deploy.md Part 9.2)."
for f in systemd/wren-feedback.service systemd/wren-feedback-update.path systemd/wren-feedback-update.service nginx/wren-feedback.conf; do
  [ -f "$SRC/$f" ] || die "Missing $SRC/$f. Copy the whole website/deploy folder again."
done
[ -f "$SITE" ] || die "The website isn't set up on this server yet. Run setup-server.sh first (deploy.md Part 4)."
grep -q 'wren-feedback\*\.conf' "$SITE" \
  || die "The website's Nginx file is older than the feedback inbox. Run setup-server.sh once more with the new files (deploy.md Part 7.3), then this script."
python3 -c 'import sys; sys.exit(sys.version_info < (3, 9))' || die "Python 3.9 or newer is needed (Ubuntu 24.04 has 3.12)."
RRSYNC="$(command -v rrsync || true)"
[ -n "$RRSYNC" ] || die "rrsync is missing (it comes with the rsync package)."
PUBLIC_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | sed -nE 's/.* src ([0-9.]+).*/\1/p')"
[ -n "$PUBLIC_IP" ] || die "Couldn't find this server's public IPv4 address."

# GitHub API answer for the repo, with the given token: prints "<http code> <private>"
repo_check() {
  local body code
  body="$(mktemp)"
  # The token goes in through stdin, so it never shows in the process list.
  code="$(printf 'header = "Authorization: Bearer %s"\n' "$1" | curl -sS -K - -o "$body" -w '%{http_code}' --max-time 20 \
    -H 'Accept: application/vnd.github+json' -H 'X-GitHub-Api-Version: 2022-11-28' \
    "${WREN_FEEDBACK_TEST_API:-https://api.github.com}/repos/$REPO" || true)"
  printf '%s %s\n' "$code" "$(python3 -I -c 'import json,sys; print(str(json.load(open(sys.argv[1])).get("private", "")).lower())' "$body" 2>/dev/null || true)"
  rm -f "$body"
}

# ---------------------------------------------------------------------------
say "1/5  GitHub token for $REPO"
install -d -m 700 -o root -g root "$ENV_DIR"
TOKEN=""
if [ -s "$ENV_FILE" ] && [ "$NEW_TOKEN" -eq 0 ]; then
  TOKEN="$(sed -n 's/^WREN_FEEDBACK_TOKEN=//p' "$ENV_FILE")"
  ok "Keeping the saved token (add --new-token to replace it)"
fi
if [ -z "$TOKEN" ]; then
  [ -t 0 ] || die "No token saved yet. Run this in a terminal so it can ask for the token."
  printf '    Paste the token (github_pat_…; nothing shows while you paste), then press Enter: '
  read -rs TOKEN
  echo
  TOKEN="$(printf '%s' "$TOKEN" | tr -d '[:space:]')"
  [ -n "$TOKEN" ] || die "No token given."
fi
read -r CODE_HTTP PRIVATE <<<"$(repo_check "$TOKEN")"
case "$CODE_HTTP" in
  200) ;;
  401) die "GitHub doesn't accept this token (expired or mistyped). Make a new one (deploy.md Part 9.1) and run again with --new-token." ;;
  404) die "The token can't see $REPO. Check the repo name, and that the token's 'Repository access' includes it (Part 9.1)." ;;
  *) die "Couldn't ask GitHub about $REPO (answer: '$CODE_HTTP'). Is the server online? Try again." ;;
esac
[ "$PRIVATE" = "true" ] || die "$REPO is PUBLIC. Feedback (with people's emails) must go to a private repo: make it private, then run again."
umask 077
printf 'WREN_FEEDBACK_TOKEN=%s\nWREN_FEEDBACK_REPO=%s\n' "$TOKEN" "$REPO" > "$ENV_FILE.new"
# (WREN_FEEDBACK_TEST_API is only for testing this script against a fake GitHub)
[ -z "${WREN_FEEDBACK_TEST_API:-}" ] || printf 'WREN_FEEDBACK_API=%s\n' "$WREN_FEEDBACK_TEST_API" >> "$ENV_FILE.new"
mv "$ENV_FILE.new" "$ENV_FILE"
umask 022
chown root:root "$ENV_FILE"
chmod 600 "$ENV_FILE"
ok "$REPO is private and the token can read it (saved in $ENV_FILE, root only)"

# ---------------------------------------------------------------------------
say "2/5  The receiver: $APP and the service 'wren-feedback'"
if ! id "$DEPLOY_USER" >/dev/null 2>&1; then
  useradd --create-home --shell /bin/sh "$DEPLOY_USER"
fi
usermod -p '*' "$DEPLOY_USER"         # no password: SSH key only
install -d -m 755 -o root -g root "$(dirname "$APP")"
install -d -m 755 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$APP"
install -m 644 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$CODE" "$APP/wren_feedback.py"
for f in wren-feedback.service wren-feedback-update.path wren-feedback-update.service; do
  install -m 644 -o root -g root "$SRC/systemd/$f" "/etc/systemd/system/$f"
done
systemctl daemon-reload
systemctl enable --quiet wren-feedback.service wren-feedback-update.path
systemctl restart wren-feedback.service
systemctl restart wren-feedback-update.path
for _ in $(seq 1 20); do
  curl -fsS --max-time 2 "http://127.0.0.1:$PORT/health" >/dev/null 2>&1 && break
  sleep 0.5
done
curl -fsS --max-time 2 "http://127.0.0.1:$PORT/health" >/dev/null 2>&1 \
  || die "The receiver didn't start. Look at:  sudo journalctl -u wren-feedback -n 30 --no-pager"
ok "Running on 127.0.0.1:$PORT (sudo systemctl status wren-feedback)"

# ---------------------------------------------------------------------------
say "3/5  Nginx: https://$DOMAIN/api/feedback"
# (Nginx variables, written into the file as they are)
# shellcheck disable=SC2016
if [ "$PROXIED" -eq 1 ]; then CLIENT='$http_cf_connecting_ip'; else CLIENT='$remote_addr'; fi
BACKUP=""
if [ -f "$SNIPPET" ]; then BACKUP="$(mktemp)"; cp "$SNIPPET" "$BACKUP"; fi
install -d -m 755 "$(dirname "$SNIPPET")"
sed -e "s/CLIENT_IP/$CLIENT/" "$SRC/nginx/wren-feedback.conf" > "$SNIPPET"
if ! nginx -t -q; then
  if [ -n "$BACKUP" ]; then cp "$BACKUP" "$SNIPPET"; else rm -f "$SNIPPET"; fi
  die "Nginx doesn't accept the feedback address (see above). The previous config was put back."
fi
systemctl reload nginx
[ -z "$BACKUP" ] || rm -f "$BACKUP"
answer=""
for _ in 1 2 3 4 5; do         # the reload finishes in the background
  answer="$(curl -s ${WREN_SITE_TEST_INSECURE:+-k} --max-time 10 --resolve "$DOMAIN:443:$PUBLIC_IP" \
    -X POST -H 'Content-Type: application/json' --data '{}' "https://$DOMAIN/api/feedback" || true)"
  case "$answer" in *"only takes feedback from Wren"*) break ;; esac
  sleep 1
done
case "$answer" in
  *"only takes feedback from Wren"*) ok "https://$DOMAIN/api/feedback answers (and turns away anything that isn't Wren)" ;;
  *) die "https://$DOMAIN/api/feedback didn't reach the receiver (got: ${answer:0:120}). Look at: sudo tail -n 20 /var/log/nginx/error.log" ;;
esac

# ---------------------------------------------------------------------------
say "4/5  Upload key for GitHub Actions (new versions of the receiver)"
SSH_DIR="$(getent passwd "$DEPLOY_USER" | cut -d: -f6)/.ssh"
AUTH="$SSH_DIR/authorized_keys"
install -d -m 700 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$SSH_DIR"
PRIVATE_KEY=""
if [ "$NEW_KEY" -eq 1 ] || [ ! -s "$AUTH" ]; then
  TMPK="$(mktemp -d)"
  ssh-keygen -q -t ed25519 -N "" -C "github-actions@wren-feedback" -f "$TMPK/key"
  # The key can only run rrsync: write-only uploads into $APP, no shell, no forwarding.
  printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$APP" "$(cat "$TMPK/key.pub")" > "$AUTH"
  PRIVATE_KEY="$(cat "$TMPK/key")"
  rm -rf "$TMPK"
  ok "New key made (the private half is printed at the end, once, and not kept here)"
else
  PUB="$(grep -oE 'ssh-ed25519 [A-Za-z0-9+/=]+( [^ ]+)?' "$AUTH" | head -1 || true)"
  [ -n "$PUB" ] || die "$AUTH has no usable key. Run again with --new-key."
  printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$APP" "$PUB" > "$AUTH"
  ok "Keeping the existing key (add --new-key to replace it)"
fi
chown "$DEPLOY_USER:$DEPLOY_USER" "$AUTH"
chmod 600 "$AUTH"

# ---------------------------------------------------------------------------
say "5/5  Test message"
if [ "$SEND_TEST" -eq 1 ]; then
  reply="$(curl -s --max-time 20 -X POST -H 'Content-Type: application/json' -H 'X-Wren-Feedback: 1' \
    --data '{"v":1,"kind":"other","rating":5,"message":"Test from setup-feedback.sh: the feedback inbox works. You can close this issue.","email":null,"diagnostics":{"app":"setup","os":"server","from":"setup-feedback.sh","clis":{}},"files":[]}' \
    "http://127.0.0.1:$PORT/feedback" || true)"
  case "$reply" in *'"ok": true'*) ;; *) die "The receiver didn't take the test message: $reply" ;; esac
  for _ in $(seq 1 30); do
    [ "$(find /var/lib/wren-feedback/spool -maxdepth 1 -name '*.json' 2>/dev/null | wc -l)" -eq 0 ] && break
    sleep 1
  done
  if [ "$(find /var/lib/wren-feedback/spool -maxdepth 1 -name '*.json' 2>/dev/null | wc -l)" -eq 0 ]; then
    ok "Delivered: look for the issue \"Feedback: Test from setup-feedback.sh…\" in https://github.com/$REPO/issues"
  else
    # Not fatal yet: the upload key below must still be printed.
    TEST_FAILED=1
    printf '\033[1;31m    ✗ The test message is still waiting. The receiver says:\033[0m\n'
    journalctl -u wren-feedback -n 6 --no-pager -o cat 2>/dev/null | sed 's/^/      /' || true
  fi
else
  ok "Skipped (add --send-test to send one and check it becomes an issue)"
fi

say "Done. Now add these on GitHub (deploy.md Part 9.5)"
echo "https://github.com/leangvakhim/wren → Settings → Secrets and variables → Actions"
echo
echo "Secrets tab:"
if [ -n "$PRIVATE_KEY" ]; then
  echo "  FEEDBACK_SSH_KEY = everything between the dashed lines (including BEGIN and END):"
  echo "------------------------------------------------------------------"
  printf '%s\n' "$PRIVATE_KEY"
  echo "------------------------------------------------------------------"
else
  echo "  FEEDBACK_SSH_KEY = (unchanged; run again with --new-key if you lost it)"
fi
echo "  (WEBSITE_KNOWN_HOSTS and WEBSITE_HOST from the website setup are used too)"
echo
echo "Variables tab:"
echo "  FEEDBACK_DEPLOY = true      (add this one last)"

if [ "$TEST_FAILED" -eq 1 ]; then
  die "The inbox is set up, but the test message didn't reach GitHub (the reason is in step 5 above; usually the token lacks Issues or Contents: Read and write). Fix it, then run:  sudo bash website/deploy/setup-feedback.sh --send-test $DOMAIN $REPO  (the waiting message is delivered too)"
fi
