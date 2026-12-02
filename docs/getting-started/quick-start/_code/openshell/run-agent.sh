#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
# SPDX-License-Identifier: Apache-2.0

set -euo pipefail
cd /sandbox

agent="${1:?Pass codex or claude}"
model="${2:?Pass a model your provider account can access}"
prompt='Reply with exactly RELAY_OPENSHELL_RESPONSE_OK. Do not use tools.'

case "$agent" in
    codex)
        exec codex \
            -c 'model_provider="nemo-relay-openai"' \
            -c 'model_providers.nemo-relay-openai.name="NeMo Relay"' \
            -c 'model_providers.nemo-relay-openai.base_url="http://127.0.0.1:4040/v1"' \
            -c 'model_providers.nemo-relay-openai.wire_api="responses"' \
            -c 'model_providers.nemo-relay-openai.env_key="OPENAI_API_KEY"' \
            -c 'model_providers.nemo-relay-openai.supports_websockets=false' \
            -c 'web_search="disabled"' \
            exec --skip-git-repo-check --sandbox read-only --model "$model" "$prompt"
        ;;
    claude)
        export ANTHROPIC_BASE_URL=http://127.0.0.1:4040
        export DISABLE_AUTOUPDATER=1
        exec claude --print --model "$model" --max-turns 1 "$prompt"
        ;;
    *)
        printf 'Expected codex or claude; got %s\n' "$agent" >&2
        exit 2
        ;;
esac
