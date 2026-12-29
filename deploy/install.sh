#!/usr/bin/env bash
# Set up a fresh Oracle Cloud Ubuntu machine to run Frog.
#
#   sudo ./install.sh             this machine runs production
#   sudo ./install.sh --staging   this machine runs staging, following :main
#
# Safe to run again: everything it does is idempotent. It does not start
# anything that needs secrets — fill in the .env files it creates, then
# follow the rest of docs/DEPLOY-ORACLE.md.
set -euo pipefail

[ "$(id -u)" = "0" ] || { echo "run this with sudo"; exit 1; }

ROOT=/opt/frog
# One Frog per machine, so staging can never take anything from production:
# it has a machine of its own.
INSTANCES="production"
[ "${1:-}" = "--staging" ] && INSTANCES="staging"
HERE="$(cd "$(dirname "$0")" && pwd)"
step() { echo; echo "==> $*"; }

step "packages"
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq \
	ca-certificates curl git gnupg sqlite3 age openssh-client fail2ban \
	unattended-upgrades netfilter-persistent iptables-persistent

step "docker"
if ! command -v docker > /dev/null; then
	install -m 0755 -d /etc/apt/keyrings
	curl -fsSL https://download.docker.com/linux/ubuntu/gpg \
		| gpg --dearmor -o /etc/apt/keyrings/docker.gpg
	chmod a+r /etc/apt/keyrings/docker.gpg
	echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] \
https://download.docker.com/linux/ubuntu $(. /etc/os-release && echo "$VERSION_CODENAME") stable" \
		> /etc/apt/sources.list.d/docker.list
	apt-get update -qq
	apt-get install -y -qq docker-ce docker-ce-cli containerd.io \
		docker-buildx-plugin docker-compose-plugin
fi
systemctl enable --now docker

# Oracle's Ubuntu images ship an iptables policy that rejects everything not
# explicitly allowed, and the rule sits above anything appended later. Opening
# 80 and 443 in the security list alone leaves the site unreachable, which is
# the single most common way this goes wrong.
step "host firewall"
for port in 80 443; do
	if iptables -C INPUT -p tcp --dport "$port" -j ACCEPT 2> /dev/null; then
		echo "    $port already allowed"
		continue
	fi
	# Insert above the catch-all REJECT; appending would never match.
	reject_line="$(iptables -L INPUT --line-numbers -n \
		| awk '/REJECT|DROP/ {print $1; exit}')"
	if [ -n "$reject_line" ]; then
		iptables -I INPUT "$reject_line" -p tcp --dport "$port" -j ACCEPT
	else
		iptables -A INPUT -p tcp --dport "$port" -j ACCEPT
	fi
	echo "    $port allowed"
done
netfilter-persistent save > /dev/null
echo "    saved; check /etc/iptables/rules.v4 for duplicates"

step "directories"
mkdir -p "$ROOT"/{deploy,caddy,caddy/origin}
# Cloudflare's origin certificate and key go here, by hand; see
# docs/DEPLOY-ORACLE.md.
chmod 700 "$ROOT/caddy/origin"
for instance in $INSTANCES; do
	mkdir -p "$ROOT/$instance" "$ROOT/backups/$instance"
	cp "$HERE/compose.yml" "$ROOT/$instance/compose.yml"
done
cp -r "$HERE"/*.sh "$ROOT/deploy/"
cp -r "$HERE"/systemd "$ROOT/deploy/"
cp "$HERE/caddy/compose.yml" "$ROOT/caddy/compose.yml"
cp "$HERE/caddy/Caddyfile" "$ROOT/caddy/Caddyfile"
cp "$HERE/caddy/origin-pull-ca.pem" "$ROOT/caddy/origin-pull-ca.pem"
rm -rf "$ROOT/caddy/sites"
cp -r "$HERE/sites" "$ROOT/caddy/sites"
chmod +x "$ROOT"/deploy/*.sh

MEMORY_MB=$(( $(awk '/^MemTotal:/ {print $2}' /proc/meminfo) / 1024 ))
MEMORY_LIMIT=$(( MEMORY_MB / 3 ))
[ "$MEMORY_LIMIT" -ge 320 ] || MEMORY_LIMIT=320
for instance in $INSTANCES; do
	env_file="$ROOT/$instance/.env"
	if [ ! -f "$env_file" ]; then
		cp "$HERE/instance.env.example" "$env_file"
		if [ "$instance" = "staging" ]; then
			sed -i 's/^IMAGE_TAG=.*/IMAGE_TAG=main/; s/^COMPOSE_PROJECT_NAME=.*/COMPOSE_PROJECT_NAME=frog-staging/' "$env_file"
		fi
		# Sized for this machine: a third of its memory, and more room for
		# pictures where there is a disk to match.
		sed -i "s/^# FROG_MEMORY_LIMIT=.*/FROG_MEMORY_LIMIT=${MEMORY_LIMIT}m/" "$env_file"
		if [ "$MEMORY_MB" -ge 4000 ]; then
			sed -i 's/^# FROG_IMAGE_CACHE_MB=.*/FROG_IMAGE_CACHE_MB=1024/' "$env_file"
		fi
		echo "    created $env_file — fill it in"
	fi
	chmod 600 "$env_file"
done

if [ ! -f "$ROOT/caddy/.env" ]; then
	cp "$HERE/caddy.env.example" "$ROOT/caddy/.env"
	if [ "$INSTANCES" = "staging" ]; then
		# Staging has no status page or API guide of its own.
		sed -i 's/^SITE_DOMAIN=.*/SITE_DOMAIN=stage.couchfrog.com/; s/^FROG_INSTANCE=.*/FROG_INSTANCE=staging/; s/^STATUS_DOMAIN=/# STATUS_DOMAIN=/; s/^API_DOMAIN=/# API_DOMAIN=/' "$ROOT/caddy/.env"
	fi
	echo "    created $ROOT/caddy/.env — fill it in"
fi
chmod 600 "$ROOT/caddy/.env"

if [ ! -f "$ROOT/backup.env" ]; then
	cp "$HERE/backup.env.example" "$ROOT/backup.env"
	echo "    created $ROOT/backup.env — fill it in"
fi
chmod 600 "$ROOT/backup.env"

step "backup key"
# Used for one thing: pushing encrypted backups to the private backup
# repository, where its public half is a deploy key. backup-repo.sh connects
# them; docs/DEPLOY-ORACLE.md has the steps.
if [ ! -f "$ROOT/backup-key" ]; then
	ssh-keygen -q -t ed25519 -N "" -C "frog-backup@$(hostname)" -f "$ROOT/backup-key"
	echo "    created $ROOT/backup-key"
fi
chmod 600 "$ROOT/backup-key"
echo "    its public half, to add as a deploy key with write access:"
sed 's/^/      /' "$ROOT/backup-key.pub"

step "network"
docker network inspect frog-edge > /dev/null 2>&1 || docker network create frog-edge

step "services"
cp "$ROOT"/deploy/systemd/*.service "$ROOT"/deploy/systemd/*.timer /etc/systemd/system/
systemctl daemon-reload
# Both are installed; each no-ops on the shape it is not meant for, so the
# same install works on an A1 and on a micro.
systemctl enable --now frog-keepalive.service
systemctl enable --now frog-keepalive-tick.timer
for instance in $INSTANCES; do
	systemctl enable "frog-update@$instance.timer" "frog-backup@$instance.timer"
done
echo "    timers enabled but not started; start them once the .env files are filled in"

step "hardening"
# Keys only, and nobody as root. A drop-in, because sshd keeps the first
# value it reads and reads these before its main file.
cat > /etc/ssh/sshd_config.d/10-frog.conf <<'EOF'
# Frog: keys only, nobody signs in as root, and nothing here needs X11.
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
X11Forwarding no
EOF
systemctl reload ssh 2> /dev/null || systemctl reload sshd 2> /dev/null || true

cat > /etc/fail2ban/jail.d/frog.conf <<'EOF'
[sshd]
enabled = true
maxretry = 5
bantime = 1h
findtime = 10m
EOF
systemctl enable --now fail2ban
systemctl restart fail2ban

cat > /etc/apt/apt.conf.d/20auto-upgrades <<'EOF'
APT::Periodic::Update-Package-Lists "1";
APT::Periodic::Unattended-Upgrade "1";
EOF

cat <<EOF

Done. Next, by hand:

  1. Fill in $ROOT/$INSTANCES/.env (TMDB_API_KEY, TZ, APP_URL…)
  2. Check $ROOT/caddy/.env (SITE_DOMAIN), and put Cloudflare's origin
     certificate and key in $ROOT/caddy/origin as cert.pem and key.pem
  3. Fill in $ROOT/backup.env (AGE_RECIPIENT, BACKUP_REPO_DIR)
  4. docker login ghcr.io       (only if the repository is private)
  5. cd $ROOT/caddy && docker compose up -d
  6. $ROOT/deploy/update.sh <instance>, for each
  7. systemctl start frog-update@<instance>.timer frog-backup@<instance>.timer

docs/DEPLOY-ORACLE.md has the click-by-click for the parts only you can do.
EOF
