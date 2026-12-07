# syntax=docker/dockerfile:1.7
# Heisen web: Vite build -> unprivileged nginx serving dist/ and proxying /api to the API.
# Build from web/:  docker build -t heisen-web web
# The CSP allows exactly the inline scripts present in the built index.html (hashes are
# computed here), so scripts need no 'unsafe-inline'.

FROM node:22-bookworm-slim AS build
WORKDIR /web
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY . .
RUN npm run build
RUN <<'SH'
set -eu
node > /tmp/csp-hashes <<'JS'
const fs = require('fs');
const crypto = require('crypto');
const html = fs.readFileSync('dist/index.html', 'utf8');
const hashes = [];
for (const m of html.matchAll(/<script(?![^>]*\bsrc=)[^>]*>([\s\S]*?)<\/script>/g)) {
  if (m[1].trim()) hashes.push(`'sha256-${crypto.createHash('sha256').update(m[1]).digest('base64')}'`);
}
process.stdout.write(hashes.join(' '));
JS
sed "s|__CSP_SCRIPT_HASHES__|$(cat /tmp/csp-hashes)|" nginx.conf > /tmp/default.conf
SH

FROM nginxinc/nginx-unprivileged:1.27-alpine
COPY --from=build /tmp/default.conf /etc/nginx/conf.d/default.conf
COPY --from=build /web/dist /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD wget -q -O /dev/null http://127.0.0.1:8080/healthz || exit 1
