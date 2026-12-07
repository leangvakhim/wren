#!/usr/bin/env bash
# One-time server setup for the Wren website (see website/deploy.md, Part 4).
# Run it on the server, from your clone of the Wren repo:
#
#   sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL
#
# It:
#   1. installs Nginx, Certbot and rsync (skipped when already there);
#   2. creates the 'wren-web' user and the web folder /var/www/wren;
#   3. gets a Let's Encrypt certificate (webroot mode, renewed automatically);
#   4. installs the Nginx site (Sitelet and Tailscale keep working);
#   5. makes an SSH key for GitHub Actions that can ONLY upload files into
#      /var/www/wren, and prints what to add on GitHub.
#
# Safe to run again (e.g. after this script or the Nginx file changes). It keeps
# the certificate and the existing key unless you add --new-key.
#
# --cloudflare-proxy  the Cloudflare record is orange (proxied), so the domain
#                     resolves to Cloudflare instead of this server (deploy.md Part 0.2)
set -euo pipefail

WEB_USER=wren-web
WEB_ROOT=/var/www/wren
ACME_ROOT=/var/www/letsencrypt
SITE=/etc/nginx/sites-available/wren-site
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NEW_KEY=0
PROXIED=0
POS=()

say()  { printf '\n\033[1;33m==> %s\033[0m\n' "$*"; }
ok()   { printf '\033[1;32m    ✓ %s\033[0m\n' "$*"; }
die()  { printf '\n\033[1;31mERROR: %s\033[0m\n' "$*" >&2; exit 1; }

for a in "$@"; do
  case "$a" in
    --new-key) NEW_KEY=1 ;;
    --cloudflare-proxy) PROXIED=1 ;;
    -h|--help) sed -n '2,19p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) die "Unknown option: $a" ;;
    *) POS+=("$a") ;;
  esac
done

[ "$(id -u)" -eq 0 ] || die "Run with sudo:  sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL"
[ ${#POS[@]} -eq 2 ] || die "Give the domain and your email:  sudo bash website/deploy/setup-server.sh wren.leangvakhim.com YOUR_EMAIL"
DOMAIN="${POS[0]}"
EMAIL="${POS[1]}"
[[ "$DOMAIN" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || die "This doesn't look like a domain: $DOMAIN"
[[ "$EMAIL" =~ ^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]+$ ]] || die "This doesn't look like an email address: $EMAIL"
[ "$EMAIL" != "YOUR_EMAIL" ] || die "Replace YOUR_EMAIL with your real email address."
[ -f "$SRC/nginx/wren-site.conf" ] || die "Missing $SRC/nginx/wren-site.conf. Run the script from a full clone of the Wren repo."

PUBLIC_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | sed -nE 's/.* src ([0-9.]+).*/\1/p')"
[ -n "$PUBLIC_IP" ] || die "Couldn't find this server's public IPv4 address."

# ---------------------------------------------------------------------------
say "1/5  Packages: nginx, certbot, rsync"
need=()
for p in nginx certbot rsync; do dpkg -s "$p" >/dev/null 2>&1 || need+=("$p"); done
if [ ${#need[@]} -gt 0 ]; then
  apt-get update -q
  DEBIAN_FRONTEND=noninteractive apt-get install -y -q "${need[@]}"
fi
RRSYNC="$(command -v rrsync || true)"
[ -n "$RRSYNC" ] || die "rrsync is missing (it comes with the rsync package on Ubuntu 22.04+)."
ok "nginx $(nginx -v 2>&1 | sed 's|.*/||'), certbot, rsync, rrsync at $RRSYNC"

# ---------------------------------------------------------------------------
say "2/5  User '$WEB_USER' and the web folder $WEB_ROOT"
if ! id "$WEB_USER" >/dev/null 2>&1; then
  useradd --create-home --shell /bin/sh "$WEB_USER"
fi
usermod -p '*' "$WEB_USER"            # no password: SSH key only
install -d -m 755 -o "$WEB_USER" -g "$WEB_USER" "$WEB_ROOT"
install -d -m 755 -o root -g root "$ACME_ROOT"
if [ -z "$(ls -A "$WEB_ROOT")" ]; then
  # Shown until the first deploy from GitHub replaces it
  cat > "$WEB_ROOT/index.html" <<'EOF'
<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Wren</title><meta name="color-scheme" content="light dark">
<body style="margin:0;min-height:100vh;display:grid;place-items:center;font:16px/1.5 system-ui,sans-serif">
<p>Wren's website is on its way. In the meantime: <a href="https://github.com/leangvakhim/wren">github.com/leangvakhim/wren</a></p>
EOF
  chown "$WEB_USER:$WEB_USER" "$WEB_ROOT/index.html"
  chmod 644 "$WEB_ROOT/index.html"
fi
ok "$WEB_ROOT belongs to $WEB_USER"

# ---------------------------------------------------------------------------
say "3/5  HTTPS certificate for $DOMAIN"
DNS_IPS="$(getent ahostsv4 "$DOMAIN" | awk '{print $1}' | sort -u | tr '\n' ' ')"
CERT="/etc/letsencrypt/live/$DOMAIN/fullchain.pem"
if [ -f "$CERT" ]; then
  ok "Certificate already there ($(openssl x509 -enddate -noout -in "$CERT" | cut -d= -f2)); renewals are automatic"
else
  case " $DNS_IPS " in
    *" $PUBLIC_IP "*) ok "DNS: $DOMAIN -> $PUBLIC_IP" ;;
    "  ") die "$DOMAIN doesn't resolve yet. Add the Cloudflare A record (deploy.md Part 2), wait a minute, run this again." ;;
    *) if [ "$PROXIED" -eq 1 ]; then ok "DNS: $DOMAIN -> ${DNS_IPS% } (Cloudflare proxy)"
       else die "$DOMAIN points to ${DNS_IPS% }, not to this server ($PUBLIC_IP). Is the Cloudflare cloud grey (DNS only)? (deploy.md Part 2)"; fi ;;
  esac
  # A plain-http site first, so Let's Encrypt can check the domain
  sed -e "s/DOMAIN/$DOMAIN/g" "$SRC/nginx/wren-site.conf" | awk '/^server \{/{n++} n<2' > "$SITE"
  ln -sf "$SITE" /etc/nginx/sites-enabled/wren-site
  nginx -t -q || die "Nginx doesn't accept the temporary config (see above)."
  systemctl reload nginx
  certbot certonly --webroot -w "$ACME_ROOT" -d "$DOMAIN" \
    -m "$EMAIL" --agree-tos --no-eff-email --non-interactive \
    --deploy-hook "systemctl reload nginx" \
    || die "Certbot failed. Usual causes: DNS not ready, the Cloudflare cloud is orange, or port 80 is closed (sudo ufw status)."
  ok "Certificate issued"
fi

# ---------------------------------------------------------------------------
say "4/5  Nginx site (port 443 on $PUBLIC_IP only, next to Sitelet and Tailscale)"
BACKUP=""
if [ -f "$SITE" ]; then BACKUP="$(mktemp)"; cp "$SITE" "$BACKUP"; fi
sed -e "s/DOMAIN/$DOMAIN/g" -e "s/PUBLIC_IP/$PUBLIC_IP/g" "$SRC/nginx/wren-site.conf" > "$SITE"
ln -sf "$SITE" /etc/nginx/sites-enabled/wren-site
if ! nginx -t -q; then
  if [ -n "$BACKUP" ]; then cp "$BACKUP" "$SITE"; else rm -f "$SITE" /etc/nginx/sites-enabled/wren-site; fi
  die "Nginx doesn't accept the new site (see above). The previous config was put back."
fi
systemctl reload nginx
[ -z "$BACKUP" ] || rm -f "$BACKUP"
for _ in 1 2 3 4 5; do         # the reload finishes in the background
  # (WREN_SITE_TEST_INSECURE is only for testing this script with a self-signed certificate)
  code="$(curl -s ${WREN_SITE_TEST_INSECURE:+-k} -o /dev/null -w '%{http_code}' --max-time 10 --resolve "$DOMAIN:443:$PUBLIC_IP" "https://$DOMAIN/" || true)"
  [ "$code" = 200 ] && break
  sleep 1
done
[ "$code" = 200 ] || die "https://$DOMAIN/ answered '$code' instead of 200. Look at: sudo tail -n 20 /var/log/nginx/error.log"
ok "https://$DOMAIN/ answers 200"

# ---------------------------------------------------------------------------
say "5/5  Upload key for GitHub Actions"
SSH_DIR="$(getent passwd "$WEB_USER" | cut -d: -f6)/.ssh"
AUTH="$SSH_DIR/authorized_keys"
install -d -m 700 -o "$WEB_USER" -g "$WEB_USER" "$SSH_DIR"
PRIVATE=""
if [ "$NEW_KEY" -eq 1 ] || [ ! -s "$AUTH" ]; then
  TMPK="$(mktemp -d)"
  ssh-keygen -q -t ed25519 -N "" -C "github-actions@wren-website" -f "$TMPK/key"
  # The key can only run rrsync: write-only uploads into $WEB_ROOT, no shell, no forwarding.
  printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$WEB_ROOT" "$(cat "$TMPK/key.pub")" > "$AUTH"
  PRIVATE="$(cat "$TMPK/key")"
  rm -rf "$TMPK"
  ok "New key made (the private half is printed below, once, and not kept here)"
else
  # Keep the key, but write its restrictions again (repairs an edited authorized_keys)
  PUB="$(grep -oE 'ssh-ed25519 [A-Za-z0-9+/=]+( [^ ]+)?' "$AUTH" | head -1 || true)"
  [ -n "$PUB" ] || die "$AUTH has no usable key. Run again with --new-key."
  printf 'restrict,command="%s -wo %s" %s\n' "$RRSYNC" "$WEB_ROOT" "$PUB" > "$AUTH"
  ok "Keeping the existing key (add --new-key to replace it)"
fi
chown "$WEB_USER:$WEB_USER" "$AUTH"
chmod 600 "$AUTH"

KNOWN_HOSTS="$(for f in /etc/ssh/ssh_host_ed25519_key.pub /etc/ssh/ssh_host_ecdsa_key.pub /etc/ssh/ssh_host_rsa_key.pub; do
  if [ -f "$f" ]; then printf '%s %s\n' "$PUBLIC_IP" "$(cut -d' ' -f1,2 "$f")"; fi
done)"
# sshd -T can fail (e.g. Ubuntu 24.04 starts sshd on demand); the port is only a hint, so never stop here.
SSH_PORT="$(sshd -T 2>/dev/null | awk '$1 == "port" {p = $2} END {print p}' || true)"

say "Done. Now add these on GitHub (deploy.md Part 5)"
echo "https://github.com/leangvakhim/wren → Settings → Secrets and variables → Actions"
echo
echo "Secrets tab:"
if [ -n "$PRIVATE" ]; then
  echo "  WEBSITE_SSH_KEY = everything between the dashed lines (including BEGIN and END):"
  echo "------------------------------------------------------------------"
  printf '%s\n' "$PRIVATE"
  echo "------------------------------------------------------------------"
else
  echo "  WEBSITE_SSH_KEY = (unchanged; run again with --new-key if you lost it)"
fi
echo
echo "  WEBSITE_KNOWN_HOSTS = these lines:"
printf '%s\n' "$KNOWN_HOSTS"
echo
echo "Variables tab:"
echo "  WEBSITE_HOST   = $PUBLIC_IP"
echo "  WEBSITE_URL    = https://$DOMAIN"
[ "${SSH_PORT:-22}" = 22 ] || echo "  WEBSITE_PORT   = $SSH_PORT"
echo "  WEBSITE_DEPLOY = true      (add this one last)"
