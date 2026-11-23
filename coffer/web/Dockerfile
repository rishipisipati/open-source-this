# syntax=docker/dockerfile:1
# Coffer web: build the Svelte SPA, serve it with nginx (which also proxies /api to the API container).
FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
# Host node_modules/dist may have been copied by `COPY . .`; reinstall so the build uses this image's deps.
RUN rm -rf dist node_modules && npm ci --no-audit --no-fund && npm run build

FROM nginx:1.27-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD wget -q -O /dev/null http://127.0.0.1:8080/ || exit 1
