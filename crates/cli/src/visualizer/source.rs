// SPDX-FileCopyrightText: Copyright (c) 2026, NVIDIA CORPORATION & AFFILIATES. All rights reserved.
// SPDX-License-Identifier: Apache-2.0

//! Bounded read adapters over the same inspection routes as the JSON CLI.
use nemo_relay_types::diagnostics::{
    DiagnosticHttpError, DiagnosticHttpReason, DiagnosticMemoryPage, DiagnosticNumber,
    DiagnosticSnapshot,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    diagnostic_activity::Activity,
    diagnostics_http::{ACTIVITY_PATH, PREFIX},
    gateway::client::{VerifiedHttpResponse, get_diagnostics},
};

#[derive(Clone)]
pub(super) struct Target {
    pub url: String,
    pub daemon: bool,
    pub worker: Option<Uuid>,
    pub max_bytes: usize,
}

pub(super) struct SnapshotPage {
    pub snapshot: DiagnosticSnapshot,
    pub cache: Option<WorkerCache>,
}

#[derive(Deserialize)]
pub(super) struct WorkerCache {
    pub availability: String,
    pub age_millis: Option<DiagnosticNumber>,
}

impl Target {
    pub(super) fn activity(&self) -> Result<Activity, String> {
        if self.daemon {
            return Err("Gateway activity is unavailable through daemon inspection".into());
        }
        let response = self.get(ACTIVITY_PATH)?;
        serde_json::from_slice(&response.body)
            .map_err(|_| "Unsupported or malformed activity page".into())
    }

    pub(super) fn snapshot(&self) -> Result<SnapshotPage, String> {
        let path = self.worker.map_or_else(
            || PREFIX.to_owned(),
            |id| format!("/_nemo_relay/v1/workers/{id}/diagnostics"),
        );
        let response = self.get(&path)?;
        decode_snapshot(&response.body, self.worker)
    }

    pub(super) fn memory(&self) -> Result<DiagnosticMemoryPage, String> {
        if self.worker.is_some() {
            return Err("The daemon's cached worker route does not expose resource memory".into());
        }
        let response = self.get(&format!("{PREFIX}/memory"))?;
        serde_json::from_slice(&response.body)
            .map_err(|_| "Unsupported or malformed memory page".into())
    }

    fn get(&self, path: &str) -> Result<VerifiedHttpResponse, String> {
        let response = get_diagnostics(&self.url, path, self.max_bytes, self.daemon).map_err(
            |_| "Diagnostic connection unavailable · check pinned TLS and operator access",
        )?;
        if response.status == 200 {
            return Ok(response);
        }
        let reason = DiagnosticHttpError::from_response(response.status, &response.body)
            .map(|error| error.error.reason);
        Err(match reason {
            Some(DiagnosticHttpReason::Missing) if self.worker.is_some() => {
                "Worker not found".into()
            }
            Some(reason) => format!(
                "Diagnostics unavailable · {}",
                serde_json::to_string(&reason)
                    .unwrap_or_else(|_| "unknown".into())
                    .trim_matches('"')
                    .replace('_', " ")
            ),
            None => format!("Diagnostics unavailable · HTTP {}", response.status),
        })
    }
}

fn decode_snapshot(bytes: &[u8], worker: Option<Uuid>) -> Result<SnapshotPage, String> {
    if let Some(requested) = worker {
        #[derive(Deserialize)]
        struct Assignment {
            source: Uuid,
            worker_id: Uuid,
        }
        #[derive(Deserialize)]
        struct Envelope {
            assignment: Assignment,
            collection: WorkerCache,
            snapshot: Option<DiagnosticSnapshot>,
        }
        let page: Envelope =
            serde_json::from_slice(bytes).map_err(|_| "Unsupported or malformed worker page")?;
        let snapshot = page.snapshot.ok_or("Worker cache is awaiting a snapshot")?;
        if page.assignment.worker_id != requested
            || snapshot.source.instance_id != page.assignment.source
        {
            return Err("Worker assignment and snapshot identity differ".into());
        }
        Ok(SnapshotPage {
            snapshot,
            cache: Some(page.collection),
        })
    } else {
        let snapshot = serde_json::from_slice(bytes)
            .map_err(|_| "Unsupported or malformed diagnostic page")?;
        Ok(SnapshotPage {
            snapshot,
            cache: None,
        })
    }
}
