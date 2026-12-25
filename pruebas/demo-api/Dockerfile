FROM node:24-alpine
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --omit=dev
# La app no usa npm al correr y trae dependencias con fallos conocidos; se actualiza además el sistema base
RUN apk upgrade --no-cache && rm -rf /usr/local/lib/node_modules/npm
COPY src ./src
USER node
CMD ["node", "src/server.js"]
