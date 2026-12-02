# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

FROM node:24-bookworm-slim

ARG RELAY_VERSION=1.0.0
ARG CODEX_VERSION=0.172.0
ARG CLAUDE_VERSION=2.1.273

RUN apt-get update && apt-get install -y --no-install-recommends \
        bash ca-certificates curl git python3 \
    && rm -rf /var/lib/apt/lists/* \
    && npm install -g "@openai/codex@${CODEX_VERSION}" \
        "@anthropic-ai/claude-code@${CLAUDE_VERSION}" \
    && npm cache clean --force \
    && curl -fsSL "https://raw.githubusercontent.com/NVIDIA/NeMo-Relay/${RELAY_VERSION}/install.sh" -o /tmp/install-relay.sh \
    && NEMO_RELAY_VERSION="${RELAY_VERSION}" sh /tmp/install-relay.sh --install-dir /usr/local/bin \
    && rm /tmp/install-relay.sh \
    && useradd --create-home --home-dir /sandbox --uid 1001 sandbox

WORKDIR /sandbox
COPY config.toml plugins.toml run-agent.sh ./
RUN chmod 755 /sandbox/run-agent.sh
USER sandbox

CMD ["nemo-relay", "--config", "/sandbox/config.toml", "--bind", "127.0.0.1:4040"]
