#!/usr/bin/env bash
# One-time setup of Wren's phone relay at remote.<site> (see website/deploy.md, Part 10).
# Run it on the server after setup-server.sh, with website/deploy and the
# relay folder (phone page built on the Mac) copied over:
#
#   sudo bash website/deploy/setup-relay.sh remote.wren.leangvakhim.com YOUR_EMAIL
#
# It:
#   1. checks the packages (nginx, certbot, rsync, curl, xz);
#   2. installs Node 24 LTS from nodejs.org into /opt/node (checksum checked);
#   3. installs the relay in /opt/wren-relay/app as the locked-down service
#      'wren-relay' on 127.0.0.1:18787 (no access key: every Wren proves its
#      own room with its own key; /etc/wren-relay/blocked lists blocked ones);
#   4. gets a certificate and adds the Nginx site (port 443 on the public IP);
#   5. makes an SSH key for GitHub Actions that can ONLY upload new versions
#      into /opt/wren-relay/app.
#
# Safe to run again (e.g. to update Node: --update-node). It keeps the upload
# key and the block list unless you add --new-key.
#
# --cloudflare-proxy  the Cloudflare record is orange (proxied)
# --port N            run the relay on 127.0.0.1:N instead of 18787 (when that port
#                     is taken by another program; remembered for later runs)
set -euo pipefail

DEPLOY_USER=wren-relay-deploy
APP=/opt/wren-relay/app
ENV_DIR=/etc/wren-relay
ACME_ROOT=/var/www/letsencrypt
SITE=/etc/nginx/sites-available/wren-relay
PORT=
NODE_MAJOR=24
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RELAY_SRC="$SRC/../../relay"
NEW_KEY=0
UPDATE_NODE=0
PROXIED=0
POS=()

say()  { printf '\n\033[1;33m==> %s\033[0m\n' "$*"; }
ok()   { printf '\033[1;32m    ✓ %s\033[0m\n' "$*"; }
die()  { printf '\n\033[1;31mERROR: %s\033[0m\n' "$*" >&2; exit 1; }

ARGS=()
while [ $# -gt 0 ]; do
  if [ "$1" = "--port" ] && [ $# -ge 2 ]; then ARGS+=("--port=$2"); shift 2; else ARGS+=("$1"); shift; fi
done
for a in "${ARGS[@]}"; do
  case "$a" in
    --new-key) NEW_KEY=1 ;;
    --new-access-key) die "There is no access key any more: every Wren proves its own room with its own key." ;;
    --update-node) UPDATE_NODE=1 ;;
    --cloudflare-proxy) PROXIED=1 ;;
    --port=*) PORT="${a#--port=}" ;;
    -h|--help) sed -n '2,25p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) die "Unknown option: $a" ;;
    *) POS+=("$a") ;;
  esac
done

USAGE="sudo bash website/deploy/setup-relay.sh remote.wren.leangvakhim.com YOUR_EMAIL"
[ "$(id -u)" -eq 0 ] || die "Run with sudo:  $USAGE"
[ ${#POS[@]} -eq 2 ] || die "Give the relay's domain and your email:  $USAGE"
DOMAIN="${POS[0]}"
EMAIL="${POS[1]}"
[[ "$DOMAIN" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || die "This doesn't look like a domain: $DOMAIN"
[[ "$EMAIL" =~ ^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]+$ ]] || die "This doesn't look like an email address: $EMAIL"
[ "$EMAIL" != "YOUR_EMAIL" ] || die "Replace YOUR_EMAIL with your real email address."
for f in nginx/wren-relay.conf systemd/wren-relay.service systemd/wren-relay-update.path systemd/wren-relay-update.service systemd/wren-relay-restart.service; do
  [ -f "$SRC/$f" ] || die "Missing $SRC/$f. Copy the whole website/deploy folder again."
done
[ -f "$RELAY_SRC/package-lock.json" ] && [ -d "$RELAY_SRC/src" ] && [ -f "$RELAY_SRC/scripts/check.mjs" ] || die "Missing the relay folder next to website/. Copy it from the Mac (deploy.md Part 10.2)."
[ -f "$RELAY_SRC/public/index.html" ] || die "The phone page isn't built in relay/public. On the Mac run 'npm run build:phone', then copy the relay folder again (Part 10.2)."
[ -f "$RELAY_SRC/public/design/runtime.js" ] || die "relay/public has no design/ folder: the phone page was built by an older Wren. Run 'npm run build:phone' on the Mac again and copy the relay folder."

# The port: --port, else the one chosen before, else 18787.
if [ -z "$PORT" ] && [ -s "$ENV_DIR/env" ]; then PORT="$(sed -n 's/^PORT=//p' "$ENV_DIR/env")"; fi
PORT="${PORT:-18787}"
[[ "$PORT" =~ ^[0-9]+$ ]] && [ "$PORT" -ge 1024 ] && [ "$PORT" -le 65535 ] || die "The port must be a number from 1024 to 65535 (got '$PORT')."

PUBLIC_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | sed -nE 's/.* src ([0-9.]+).*/\1/p')"
[ -n "$PUBLIC_IP" ] || die "Couldn't find this server's public IPv4 address."

# ---------------------------------------------------------------------------
say "1/5  Packages: nginx, certbot, rsync, curl, xz"
need=()
for p in nginx certbot rsync curl xz-utils; do dpkg -s "$p" >/dev/null 2>&1 || need+=("$p"); done
if [ ${#need[@]} -gt 0 ]; then
  apt-get update -q
  DEBIAN_FRONTEND=noninteractive apt-get install -y -q "${need[@]}"
fi
RRSYNC="$(command -v rrsync || true)"
[ -n "$RRSYNC" ] || die "rrsync is missing (it comes with the rsync package on Ubuntu 22.04+)."
ok "All there"

# ---------------------------------------------------------------------------
say "2/5  Node $NODE_MAJOR LTS in /opt/node"
have="$(/opt/node/bin/node --version 2>/dev/null || true)"
if [ -n "$have" ] && [ "${have#v}" != "$have" ] && [ "$(echo "${have#v}" | cut -d. -f1)" = "$NODE_MAJOR" ] && [ "$UPDATE_NODE" -eq 0 ]; then
  ok "Node $have is there (add --update-node for the newest $NODE_MAJOR.x)"
else
  case "$(uname -m)" in
    x86_64) ARCH=x64 ;;
    aarch64|arm64) ARCH=arm64 ;;
    *) die "This server's processor ($(uname -m)) isn't supported by this script." ;;
  esac
  DIST="${WREN_NODE_DIST:-https://nodejs.org/dist}"
  VER="$(curl -fsSL --max-time 30 "$DIST/index.json" | python3 -I -c '
import json, sys
major = sys.argv[1]
for r in json.load(sys.stdin):
    if r["version"].startswith("v" + major + ".") and r.get("lts"):
        print(r["version"]); break
' "$NODE_MAJOR")" || die "Couldn't read the list of Node versions from $DIST."
  [ -n "$VER" ] || die "No Node $NODE_MAJOR LTS release found at $DIST."
  NAME="node-$VER-linux-$ARCH"
  TMPN="$(mktemp -d)"
  curl -fsSL --max-time 300 -o "$TMPN/$NAME.tar.xz" "$DIST/$VER/$NAME.tar.xz" || die "Couldn't download $NAME.tar.xz."
  curl -fsSL --max-time 30 -o "$TMPN/SHASUMS256.txt" "$DIST/$VER/SHASUMS256.txt" || die "Couldn't download Node's checksums."
  (cd "$TMPN" && grep " $NAME.tar.xz\$" SHASUMS256.txt | sha256sum -c --status) || die "The Node download doesn't match its published checksum. Nothing was installed."
  rm -rf "/opt/$NAME"
  tar -xJf "$TMPN/$NAME.tar.xz" -C /opt
  chown -R root:root "/opt/$NAME"
  ln -sfn "/opt/$NAME" /opt/node
  rm -rf "$TMPN"
  ok "Node $(/opt/node/bin/node --version) installed in /opt/$NAME (checksum checked)"
fi

# ---------------------------------------------------------------------------
say "3/5  The relay: $APP and the service 'wren-relay'"
if ! id "$DEPLOY_USER" >/dev/null 2>&1; then
  useradd --create-home --shell /bin/sh "$DEPLOY_USER"
fi
usermod -p '*' "$DEPLOY_USER"           # no password: SSH key only
install -d -m 755 -o root -g root "$(dirname "$APP")"
install -d -m 755 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$APP"
rsync -rl --delete --chmod=D755,F644 --chown="$DEPLOY_USER:$DEPLOY_USER" \
  --include='/package.json' --include='/package-lock.json' --include='/src/***' --include='/public/***' --exclude='*' \
  "$RELAY_SRC/" "$APP/"
runuser -u "$DEPLOY_USER" -- env PATH="/opt/node/bin:/usr/bin:/bin" HOME="$(getent passwd "$DEPLOY_USER" | cut -d: -f6)" \
  npm ci --omit=dev --no-audit --no-fund --prefix "$APP" >/dev/null 2>&1 \
  || die "Installing the relay's packages failed. Try:  sudo -u $DEPLOY_USER env PATH=/opt/node/bin:\$PATH npm ci --omit=dev --prefix $APP"

# The check that runs before uploaded code is loaded: root-owned, outside the upload folder.
install -m 644 -o root -g root "$RELAY_SRC/scripts/check.mjs" "$(dirname "$APP")/check.mjs"
# 755: the relay (a throw-away user) reads the block list; the env file stays root-only.
install -d -m 755 -o root -g root "$ENV_DIR"
rm -f "$ENV_DIR/access-key"            # from before rooms came from each Wren's own key
umask 077
printf 'PORT=%s\nWREN_RELAY_BLOCKED=%s\nWREN_RELAY_CLIENT_HEADER=X-Wren-Client\n' "$PORT" "$ENV_DIR/blocked" > "$ENV_DIR/env"
umask 022
chmod 600 "$ENV_DIR/env"
if [ ! -f "$ENV_DIR/blocked" ]; then
  printf '# Wren ids (Wren → Phone → Wren id) that may not use this relay, one per line.\n# The relay reads this file again every minute.\n' > "$ENV_DIR/blocked"
fi
chown root:root "$ENV_DIR/blocked"
chmod 644 "$ENV_DIR/blocked"

for f in wren-relay.service wren-relay-update.path wren-relay-update.service wren-relay-restart.service; do
  install -m 644 -o root -g root "$SRC/systemd/$f" "/etc/systemd/system/$f"
done
systemctl daemon-reload
systemctl enable --quiet wren-relay.service wren-relay-update.path
# The port must be free (another program on it = the relay can't start).
systemctl stop wren-relay.service 2>/dev/null || true
BUSY="$(ss -Hltnp "sport = :$PORT" 2>/dev/null | head -1 || true)"
if [ -n "$BUSY" ]; then
  WHO="$(printf '%s' "$BUSY" | grep -oE 'users:\(\("[^"]+",pid=[0-9]+' | sed -E 's/users:\(\("([^"]+)",pid=([0-9]+)/\1 (pid \2)/' || true)"
  die "Port $PORT is already used by ${WHO:-another program} on this server. Run this again with a free port added, e.g.  --port $((PORT + 1))"
fi
systemctl restart wren-relay.service
systemctl restart wren-relay-update.path
for _ in $(seq 1 30); do
  curl -fsS --max-time 2 "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && break
  sleep 0.5
done
if ! curl -fsS --max-time 2 "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1; then
  printf '\n\033[1;31m    The relay says:\033[0m\n'
  journalctl -u wren-relay -n 25 --no-pager -o cat 2>/dev/null | sed 's/^/      /' || true
  die "The relay didn't start (its messages are above). Send them to Claude, or look again with:  sudo journalctl -u wren-relay -n 30 --no-pager"
fi
ok "Running on 127.0.0.1:$PORT (open to every Wren; block list: $ENV_DIR/blocked)"

# ---------------------------------------------------------------------------
say "4/5  HTTPS and Nginx for $DOMAIN"
CERT="/etc/letsencrypt/live/$DOMAIN/fullchain.pem"
install -d -m 755 -o root -g root "$ACME_ROOT"
if [ -f "$CERT" ]; then
  ok "Certificate already there ($(openssl x509 -enddate -noout -in "$CERT" | cut -d= -f2))"
else
  DNS_IPS="$(getent ahostsv4 "$DOMAIN" | awk '{print $1}' | sort -u | tr '\n' ' ')"
  case " $DNS_IPS " in
    *" $PUBLIC_IP "*) ok "DNS: $DOMAIN -> $PUBLIC_IP" ;;
    "  ") die "$DOMAIN doesn't resolve yet. Add the Cloudflare A record (deploy.md Part 10.1), wait a minute, run this again." ;;
    *) if [ "$PROXIED" -eq 1 ]; then ok "DNS: $DOMAIN -> ${DNS_IPS% } (Cloudflare proxy)"
       else die "$DOMAIN points to ${DNS_IPS% }, not to this server ($PUBLIC_IP). Is the Cloudflare cloud grey (DNS only)?"; fi ;;
  esac
  # A plain-http site first, so Let's Encrypt can check the domain
  sed -e "s/DOMAIN/$DOMAIN/g" "$SRC/nginx/wren-relay.conf" | awk '/^server \{/{n++} n<2' > "$SITE"
  ln -sf "$SITE" /etc/nginx/sites-enabled/wren-relay
  nginx -t -q || { rm -f "$SITE" /etc/nginx/sites-enabled/wren-relay; die "Nginx doesn't accept the temporary config (see above)."; }
  systemctl reload nginx
  certbot certonly --webroot -w "$ACME_ROOT" -d "$DOMAIN" \
    -m "$EMAIL" --agree-tos --no-eff-email --non-interactive \
    --deploy-hook "systemctl reload nginx" \
    || die "Certbot failed. Usual causes: DNS not ready, the Cloudflare cloud is orange, or port 80 is closed (sudo ufw status)."
  ok "Certificate issued"
fi
BACKUP=""
if [ -f "$SITE" ]; then BACKUP="$(mktemp)"; cp "$SITE" "$BACKUP"; fi
# The visitor's address for the relay's per-address limits (Cloudflare's header when proxied).
# shellcheck disable=SC2016  # Nginx variables, not shell ones
if [ "$PROXIED" -eq 1 ]; then CLIENT_VAR='$http_cf_connecting_ip'; else CLIENT_VAR='$remote_addr'; fi
sed -e "s/DOMAIN/$DOMAIN/g" -e "s/PUBLIC_IP/$PUBLIC_IP/g" -e "s/RELAY_PORT/$PORT/g" -e "s/CLIENT_ADDR/$CLIENT_VAR/g" "$SRC/nginx/wren-relay.conf" > "$SITE"
ln -sf "$SITE" /etc/nginx/sites-enabled/wren-relay
if ! nginx -t -q; then
  if [ -n "$BACKUP" ]; then cp "$BACKUP" "$SITE"; else rm -f "$SITE" /etc/nginx/sites-enabled/wren-relay; fi
  die "Nginx doesn't accept the relay's site (see above). The previous config was put back."
fi
systemctl reload nginx
[ -z "$BACKUP" ] || rm -f "$BACKUP"
answer=""
for _ in $(seq 1 10); do
  # The relay's own answer (an Nginx reload finishes in the background, so the
  # old site can answer for a moment). WREN_SITE_TEST_INSECURE: testing only.
  answer="$(curl -s ${WREN_SITE_TEST_INSECURE:+-k} --max-time 10 --resolve "$DOMAIN:443:$PUBLIC_IP" "https://$DOMAIN/healthz" || true)"
  case "$answer" in *'"rooms"'*) break ;; esac
  sleep 1
done
case "$answer" in
  *'"rooms"'*) ;;
  *) die "https://$DOMAIN/healthz didn't reach the relay (got: ${answer:0:80}). Look at: sudo tail -n 20 /var/log/nginx/error.log" ;;
esac
ok "https://$DOMAIN/ reaches the relay"

# ---------------------------------------------------------------------------
say "5/5  Upload key for GitHub Actions (new versions of the relay)"
SSH_DIR="$(getent passwd "$DEPLOY_USER" | cut -d: -f6)/.ssh"
AUTH="$SSH_DIR/authorized_keys"
install -d -m 700 -o "$DEPLOY_USER" -g "$DEPLOY_USER" "$SSH_DIR"
PRIVATE_KEY=""
if [ "$NEW_KEY" -eq 1 ] || [ ! -s "$AUTH" ]; then
  TMPK="$(mktemp -d)"
  ssh-keygen -q -t ed25519 -N "" -C "github-actions@wren-relay" -f "$TMPK/key"
  # The key can only run rrsync: write-only uploads into $APP, no shell, no forwarding.
  printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$APP" "$(cat "$TMPK/key.pub")" > "$AUTH"
  PRIVATE_KEY="$(cat "$TMPK/key")"
  rm -rf "$TMPK"
  ok "New key made (the private half is printed below, once, and not kept here)"
else
  PUB="$(grep -oE 'ssh-ed25519 [A-Za-z0-9+/=]+( [^ ]+)?' "$AUTH" | head -1 || true)"
  if [ -n "$PUB" ]; then
    printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$APP" "$PUB" > "$AUTH"
    ok "Keeping the existing key (add --new-key to replace it)"
  else
    printf '\033[1;31m    ✗ %s has no usable key. Run again with --new-key.\033[0m\n' "$AUTH"
  fi
fi
chown "$DEPLOY_USER:$DEPLOY_USER" "$AUTH"
chmod 600 "$AUTH"

say "Done"
echo "Every Wren (yours and other people's) uses https://$DOMAIN by itself: Phone (top bar) → Turn on."
echo "To block one: add its Wren id (Wren → Phone) as a line in $ENV_DIR/blocked; the relay reads it within a minute."
echo
echo "On GitHub (deploy.md Part 10.5): https://github.com/leangvakhim/wren → Settings → Secrets and variables → Actions"
echo "Secrets tab:"
if [ -n "$PRIVATE_KEY" ]; then
  echo "  RELAY_SSH_KEY = everything between the dashed lines (including BEGIN and END):"
  echo "------------------------------------------------------------------"
  printf '%s\n' "$PRIVATE_KEY"
  echo "------------------------------------------------------------------"
else
  echo "  RELAY_SSH_KEY = (unchanged; run again with --new-key if you lost it)"
fi
echo "  (WEBSITE_KNOWN_HOSTS and WEBSITE_HOST from the website setup are used too)"
echo
echo "Variables tab:"
echo "  RELAY_URL    = https://$DOMAIN"
echo "  RELAY_DEPLOY = true      (add this one last)"
