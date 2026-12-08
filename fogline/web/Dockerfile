# syntax=docker/dockerfile:1
# Fogline web: build the Svelte app, serve it with unprivileged nginx, proxy /api.
# Build context: ./web. BUILD_DIR is the bundler's output folder (Vite: dist).
FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json* ./
RUN npm ci --no-audit --no-fund
COPY . .
ARG BUILD_DIR=dist
RUN npm run build && cp -r "$BUILD_DIR" /out

FROM nginxinc/nginx-unprivileged:1.27-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /out /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=5s --retries=5 CMD wget -q -O /dev/null http://127.0.0.1:8080/healthz || exit 1
