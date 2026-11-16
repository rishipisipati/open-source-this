# syntax=docker/dockerfile:1.7
# Lintel console: Vite build -> nginx serving the SPA and proxying /api + /oidc to the api service.
# Build context: ./web   (docker build -t lintel-web ./web)

FROM node:22-bookworm-slim AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
# Explicit copies keep host node_modules/dist out of the image (no .dockerignore needed).
COPY index.html vite.config.ts svelte.config.js tsconfig.json ./
COPY src ./src
RUN npm run build

FROM nginx:1.27-alpine
COPY nginx.conf /etc/nginx/nginx.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=5s --start-period=10s --retries=3 CMD wget -q -O /dev/null http://127.0.0.1:8080/ || exit 1
