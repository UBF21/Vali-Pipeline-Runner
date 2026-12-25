# Imagen base de los stages sin imagen propia. Cambiar este archivo cambia su etiqueta y la reconstruye.
FROM docker:29-cli AS docker

FROM ubuntu:24.04
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates curl git jq libatomic1 libicu74 openssh-client tzdata unzip xz-utils zip \
    && rm -rf /var/lib/apt/lists/*
COPY --from=docker /usr/local/bin/docker /usr/local/bin/docker
COPY --from=docker /usr/local/libexec/docker/cli-plugins /usr/local/libexec/docker/cli-plugins
# Sin tubería: con `curl | sh` una descarga fallida dejaba una imagen sin mise dada por buena
RUN curl -fsSL https://mise.run -o /tmp/mise.sh \
    && MISE_VERSION=v2026.12.16 MISE_INSTALL_PATH=/usr/local/bin/mise sh /tmp/mise.sh \
    && rm /tmp/mise.sh && mise --version
# /cache es un volumen por repo. La configuración de mise que traiga el repo se ignora: manda el spec.
ENV PATH=/cache/mise/shims:$PATH \
    MISE_DATA_DIR=/cache/mise \
    MISE_IGNORED_CONFIG_PATHS=/workspace \
    MISE_YES=1 \
    BUN_INSTALL_CACHE_DIR=/cache/bun \
    npm_config_cache=/cache/npm \
    npm_config_store_dir=/cache/pnpm \
    NUGET_PACKAGES=/cache/nuget \
    TF_PLUGIN_CACHE_DIR=/cache/terraform \
    DOTNET_CLI_TELEMETRY_OPTOUT=1
WORKDIR /workspace
