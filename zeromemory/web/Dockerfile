# syntax=docker/dockerfile:1
# Church of Zero Memory web: Vite build -> unprivileged nginx serving the SPA and proxying /api to the API.
# Build context: ./web. Sources are copied explicitly so a host node_modules never leaks in.
# src/lib/api/schema.d.ts is committed (npm run gen:api), because ../handoff is outside the context.
FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY index.html vite.config.ts svelte.config.js tsconfig.json ./
COPY public ./public
COPY src ./src
RUN npm run build

FROM nginxinc/nginx-unprivileged:1.27-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
# Privacy: the image's http-level access_log uses the stock "main" format ($request includes query
# strings); turn it off so only our server-level `privacy` format is ever used.
USER root
RUN sed -i -E 's#^([[:space:]]*)access_log[[:space:]]+[^;]+;#\1access_log off;#' /etc/nginx/nginx.conf
USER 101
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s --retries=5 CMD wget -qO /dev/null http://127.0.0.1:8080/ || exit 1
