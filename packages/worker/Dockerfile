FROM node:22-slim

WORKDIR /app
COPY package.json tsconfig.json wrangler.jsonc ./
COPY src ./src

RUN npm install --no-audit --no-fund

EXPOSE 8787

# Runs local workerd with SQLite-backed Durable Objects persisted in /data
VOLUME ["/data"]
CMD ["npx", "wrangler", "dev", "--local", "--persist-to", "/data", "--ip", "0.0.0.0", "--port", "8787"]
