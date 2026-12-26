# Una VPS de mentira para `probar-vps.sh`: SSH y su propio Docker con Compose.
FROM docker:29-dind
RUN apk add --no-cache openssh iptables \
    && ssh-keygen -A \
    && echo 'root:*' | chpasswd -e
