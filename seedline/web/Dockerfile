# syntax=docker/dockerfile:1.7-labs
# Seedline web: build the Vite app, serve web/dist with nginx (SPA fallback, /api proxy, security headers).
# Build context: ./web   (docker build -t seedline-web ./web)

FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
# host node_modules/dist never leak into the image
COPY --exclude=node_modules --exclude=dist . .
RUN npm run build

FROM nginx:1.27-alpine AS runtime
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 80
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD wget -q -O /dev/null http://127.0.0.1/ || exit 1
